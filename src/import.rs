//! Importador: convierte Biblias en JSON al formato SQLite de BibleProyector.
//!
//! Formatos de entrada aceptados:
//! * **mrk214 / YouVersion** (`{"books":[{"book_usfm","name","chapters":[{"items":[...]}]}]}`),
//!   el formato del archivo `RVA2015_vid_1782.json` del proyecto original.
//! * **Simple** (`[{"name","abbrev","chapters":[["v1","v2"],...]}]`), muy común en GitHub.
//!
//! La escritura se hace en un archivo temporal que se renombra al final: si algo
//! falla nunca queda una Biblia a medio escribir.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde_json::Value;

use crate::{books, text::clean_spaces};

pub const SCHEMA_VERSION: i64 = 1;
/// "BPRY" en ASCII, para reconocer nuestros archivos.
pub const APPLICATION_ID: i64 = 0x4250_5259;

pub struct BookRow {
    pub usfm: String,
    pub name: String,
    pub abbrev: String,
    pub chapters: u16,
}

pub struct VerseRow {
    pub book: u16,
    pub chapter: u16,
    pub verse: u16,
    pub verse_end: u16,
    pub text: String,
}

pub struct HeadingRow {
    pub book: u16,
    pub chapter: u16,
    pub before_verse: u16,
    pub kind: u8,
    pub text: String,
}

#[derive(Default)]
pub struct Imported {
    pub meta: Vec<(String, String)>,
    pub books: Vec<BookRow>,
    pub verses: Vec<VerseRow>,
    pub headings: Vec<HeadingRow>,
}

pub fn import_json_file(path: &Path) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer {}: {e}", path.display()))?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let root: Value = serde_json::from_slice(bytes).map_err(|e| format!("JSON inválido: {e}"))?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Biblia".into());
    import_json_value(&root, &stem)
}

fn str_at<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str))
}

pub fn import_json_value(root: &Value, fallback_name: &str) -> Result<Imported, String> {
    let mut out = Imported::default();

    let books_v = match root {
        Value::Array(a) => a,
        Value::Object(_) => root
            .get("books")
            .and_then(Value::as_array)
            .ok_or("El JSON no tiene una lista \"books\"")?,
        _ => return Err("Estructura JSON no reconocida".into()),
    };
    if books_v.is_empty() {
        return Err("La Biblia no contiene libros".into());
    }

    // Metadatos
    let abbrev = str_at(root, &["local_abbreviation", "abbreviation", "abbrev", "version"])
        .map(str::to_string)
        .unwrap_or_else(|| fallback_name.split(['_', ' ', '.']).next().unwrap_or(fallback_name).to_uppercase());
    let title = str_at(root, &["local_title", "title", "name"]).unwrap_or(fallback_name).to_string();
    let copyright = root
        .get("copyright")
        .and_then(|c| c.get("text").and_then(Value::as_str).or(c.as_str()))
        .unwrap_or("")
        .to_string();
    let language = root
        .get("language")
        .and_then(|l| l.get("iso_639_1").and_then(Value::as_str).or(l.as_str()))
        .unwrap_or("es")
        .to_string();
    out.meta.push(("abbreviation".into(), abbrev));
    out.meta.push(("title".into(), title));
    out.meta.push(("copyright".into(), copyright));
    out.meta.push(("language".into(), language));
    if let Some(src) = str_at(root, &["repository", "source"]) {
        out.meta.push(("source".into(), src.into()));
    }

    let count = books_v.len();
    for (i, b) in books_v.iter().enumerate() {
        let book_no = (i + 1) as u16;
        let name = str_at(b, &["name", "book", "title"]).map(str::to_string);
        let usfm = str_at(b, &["book_usfm", "usfm", "id"])
            .map(|s| s.to_uppercase())
            .filter(|s| books::canon_index(s).is_some())
            .or_else(|| name.as_deref().and_then(books::usfm_from_name).map(str::to_string))
            .or_else(|| str_at(b, &["abbrev"]).and_then(books::usfm_from_name).map(str::to_string))
            .or_else(|| (count == 66).then(|| books::CANON[i].0.to_string()))
            .unwrap_or_else(|| format!("B{book_no:02}"));
        let name = name.unwrap_or_else(|| usfm.clone());
        let abbrev = books::pretty_abbrev(&usfm).map(str::to_string).unwrap_or_else(|| name.chars().take(3).collect());

        let chapters = b.get("chapters").and_then(Value::as_array).ok_or(format!("El libro {name} no tiene capítulos"))?;
        for (ci, ch) in chapters.iter().enumerate() {
            let chapter_no = (ci + 1) as u16;
            match ch {
                // Formato simple: lista de textos
                Value::Array(verses) => {
                    for (vi, v) in verses.iter().enumerate() {
                        if let Some(t) = v.as_str() {
                            push_verse(&mut out, book_no, chapter_no, (vi + 1) as u16, (vi + 1) as u16, t.into());
                        }
                    }
                }
                // Formato mrk214
                Value::Object(_) => import_mrk_chapter(&mut out, book_no, chapter_no, ch),
                _ => {}
            }
        }
        out.books.push(BookRow { usfm, name, abbrev, chapters: chapters.len() as u16 });
    }

    if out.verses.is_empty() {
        return Err("No se encontró ningún versículo en el archivo".into());
    }
    Ok(out)
}

fn lines_of(item: &Value) -> Vec<String> {
    let mut lines: Vec<String> = item
        .get("lines")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(clean_spaces).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if lines.is_empty() {
        // "rlw_lines" (palabras de Jesús en rojo): lista de líneas, cada una lista de segmentos
        if let Some(rlw) = item.get("rlw_lines").and_then(Value::as_array) {
            for line in rlw {
                let joined = match line {
                    Value::Array(segs) => segs
                        .iter()
                        .filter_map(|s| s.get("text").and_then(Value::as_str).or(s.as_str()))
                        .collect::<Vec<_>>()
                        .join(" "),
                    Value::String(s) => s.clone(),
                    _ => String::new(),
                };
                let joined = clean_spaces(&joined);
                if !joined.is_empty() {
                    lines.push(joined);
                }
            }
        }
    }
    lines
}

fn import_mrk_chapter(out: &mut Imported, book: u16, chapter: u16, ch: &Value) {
    let Some(items) = ch.get("items").and_then(Value::as_array) else { return };
    let mut pending: Vec<(u8, String)> = Vec::new();
    for it in items {
        let kind = it.get("type").and_then(Value::as_str).unwrap_or("");
        let lines = lines_of(it);
        match kind {
            "verse" => {
                let nums: Vec<u16> = it
                    .get("verse_numbers")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_u64).map(|n| n as u16).collect())
                    .unwrap_or_default();
                let (Some(&first), Some(&last)) = (nums.first(), nums.last()) else { continue };
                for (k, t) in pending.drain(..) {
                    out.headings.push(HeadingRow { book, chapter, before_verse: first, kind: k, text: t });
                }
                push_verse(out, book, chapter, first, last.max(first), lines.join("\n"));
            }
            "heading1" | "heading2" | "label" | "heading" | "title" => {
                let k = match kind {
                    "heading2" => 2,
                    "label" => 3,
                    _ => 1,
                };
                let t = lines.join(" ");
                if !t.is_empty() {
                    pending.push((k, t));
                }
            }
            _ => {}
        }
    }
    for (k, t) in pending {
        out.headings.push(HeadingRow { book, chapter, before_verse: 999, kind: k, text: t });
    }
}

fn push_verse(out: &mut Imported, book: u16, chapter: u16, verse: u16, verse_end: u16, text: String) {
    if text.trim().is_empty() {
        return;
    }
    // Datos duplicados: se concatena en lugar de fallar.
    if let Some(last) = out.verses.last_mut()
        && last.book == book
        && last.chapter == chapter
        && last.verse == verse
    {
        last.text.push('\n');
        last.text.push_str(&text);
        last.verse_end = last.verse_end.max(verse_end);
        return;
    }
    out.verses.push(VerseRow { book, chapter, verse, verse_end, text });
}

pub fn verse_id(book: u16, chapter: u16, verse: u16) -> i64 {
    book as i64 * 1_000_000 + chapter as i64 * 1_000 + verse as i64
}

/// Escribe la Biblia en `out_path` (atómico: archivo temporal + renombrar).
pub fn write_sqlite(bible: &Imported, out_path: &Path) -> Result<(), String> {
    let tmp: PathBuf = out_path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    if let Some(dir) = out_path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    }
    let res = (|| -> rusqlite::Result<()> {
        let mut conn = Connection::open(&tmp)?;
        conn.execute_batch(&format!(
            "PRAGMA page_size=4096; PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF;
             PRAGMA application_id={APPLICATION_ID}; PRAGMA user_version={SCHEMA_VERSION};
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
             CREATE TABLE books(
                number INTEGER PRIMARY KEY, usfm TEXT NOT NULL, name TEXT NOT NULL,
                abbrev TEXT NOT NULL, chapters INTEGER NOT NULL);
             CREATE TABLE verses(
                id INTEGER PRIMARY KEY,          -- libro*1000000 + capítulo*1000 + versículo
                book INTEGER NOT NULL, chapter INTEGER NOT NULL, verse INTEGER NOT NULL,
                verse_end INTEGER NOT NULL, text TEXT NOT NULL);
             CREATE TABLE headings(
                book INTEGER NOT NULL, chapter INTEGER NOT NULL, before_verse INTEGER NOT NULL,
                kind INTEGER NOT NULL, text TEXT NOT NULL);
             CREATE INDEX headings_bc ON headings(book, chapter);
             CREATE VIRTUAL TABLE verses_fts USING fts5(
                text, content='verses', content_rowid='id',
                tokenize='unicode61 remove_diacritics 2');"
        ))?;
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare("INSERT INTO meta(key, value) VALUES (?1, ?2)")?;
            for (k, v) in &bible.meta {
                st.execute(params![k, v])?;
            }
            let mut st = tx.prepare("INSERT INTO books VALUES (?1, ?2, ?3, ?4, ?5)")?;
            for (i, b) in bible.books.iter().enumerate() {
                st.execute(params![i as i64 + 1, b.usfm, b.name, b.abbrev, b.chapters])?;
            }
            let mut st = tx.prepare("INSERT OR REPLACE INTO verses VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
            for v in &bible.verses {
                st.execute(params![verse_id(v.book, v.chapter, v.verse), v.book, v.chapter, v.verse, v.verse_end, v.text])?;
            }
            let mut st = tx.prepare("INSERT INTO headings VALUES (?1, ?2, ?3, ?4, ?5)")?;
            for h in &bible.headings {
                st.execute(params![h.book, h.chapter, h.before_verse, h.kind, h.text])?;
            }
            tx.execute("INSERT INTO verses_fts(verses_fts) VALUES('rebuild')", [])?;
            tx.execute("INSERT INTO verses_fts(verses_fts) VALUES('optimize')", [])?;
        }
        tx.commit()?;
        conn.execute_batch("VACUUM;")?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Error al escribir la base de datos: {e}"));
    }
    let _ = std::fs::remove_file(out_path);
    std::fs::rename(&tmp, out_path).map_err(|e| format!("No se pudo guardar {}: {e}", out_path.display()))
}

/// Nombre de archivo sugerido para una Biblia importada.
pub fn suggested_file_name(bible: &Imported) -> String {
    let abbr = bible
        .meta
        .iter()
        .find(|(k, _)| k == "abbreviation")
        .map(|(_, v)| v.as_str())
        .unwrap_or("Biblia");
    let safe: String = abbr.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
    format!("{}.sqlite", if safe.is_empty() { "Biblia" } else { &safe })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_format() {
        let v: Value = serde_json::json!([
            {"name": "Génesis", "abbrev": "gn", "chapters": [["En el principio", "Y la tierra"]]},
            {"name": "Juan", "chapters": [["En el principio era el Verbo"]]}
        ]);
        let b = import_json_value(&v, "Prueba").unwrap();
        assert_eq!(b.books[0].usfm, "GEN");
        assert_eq!(b.books[1].usfm, "JHN");
        assert_eq!(b.verses.len(), 3);
    }
}
