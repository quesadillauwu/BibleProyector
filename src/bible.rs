//! Acceso de solo lectura a una Biblia en SQLite.
//!
//! Solo se lee de disco lo que se necesita (un capítulo, un rango, una búsqueda),
//! por eso abrir una Biblia es instantáneo y casi no usa memoria.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::{
    books,
    import::{APPLICATION_ID, SCHEMA_VERSION, verse_id},
    text::fold,
};

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct BookInfo {
    pub number: u16,
    pub usfm: String,
    pub name: String,
    pub abbrev: String,
    pub chapters: u16,
    pub old_testament: bool,
}

#[derive(Clone, Debug)]
pub struct Verse {
    pub number: u16,
    pub end: u16,
    pub text: String,
}

impl Verse {
    pub fn label(&self) -> String {
        if self.end > self.number { format!("{}-{}", self.number, self.end) } else { self.number.to_string() }
    }
}

#[derive(Clone, Debug)]
pub struct Heading {
    pub before_verse: u16,
    pub kind: u8,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Chapter {
    pub book: u16,
    pub chapter: u16,
    pub verses: Vec<Verse>,
    pub headings: Vec<Heading>,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub book: u16,
    pub chapter: u16,
    pub verse: u16,
    /// Texto con las coincidencias marcadas entre `\u{1}` y `\u{2}`.
    pub marked: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct BibleMeta {
    pub abbreviation: String,
    pub title: String,
    pub copyright: String,
    pub language: String,
}

pub struct Bible {
    conn: Connection,
    pub path: PathBuf,
    pub meta: BibleMeta,
    pub books: Vec<BookInfo>,
}

pub const HL_START: char = '\u{1}';
pub const HL_END: char = '\u{2}';

impl Bible {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| format!("No se pudo abrir {}: {e}", path.display()))?;
        let _ = conn.execute_batch("PRAGMA query_only=1; PRAGMA mmap_size=67108864; PRAGMA cache_size=-8000;");

        let app_id: i64 = conn.query_row("PRAGMA application_id", [], |r| r.get(0)).unwrap_or(0);
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap_or(0);
        if app_id != APPLICATION_ID {
            return Err(format!("{} no es una Biblia de BibleProyector", path.display()));
        }
        if version > SCHEMA_VERSION {
            return Err("Esta Biblia fue creada con una versión más nueva del programa".into());
        }

        let meta_get = |k: &str| -> String {
            conn.query_row("SELECT value FROM meta WHERE key=?1", [k], |r| r.get::<_, String>(0))
                .optional()
                .ok()
                .flatten()
                .unwrap_or_default()
        };
        let meta = BibleMeta {
            abbreviation: meta_get("abbreviation"),
            title: meta_get("title"),
            copyright: meta_get("copyright"),
            language: meta_get("language"),
        };

        let books = {
            let mut st = conn
                .prepare("SELECT number, usfm, name, abbrev, chapters FROM books ORDER BY number")
                .map_err(|e| format!("Biblia dañada (libros): {e}"))?;
            st.query_map([], |r| {
                let usfm: String = r.get(1)?;
                Ok(BookInfo {
                    number: r.get(0)?,
                    old_testament: books::is_old_testament(&usfm),
                    usfm,
                    name: r.get(2)?,
                    abbrev: r.get(3)?,
                    chapters: r.get(4)?,
                })
            })
            .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
            .map_err(|e| format!("Biblia dañada (libros): {e}"))?
        };
        if books.is_empty() {
            return Err("La Biblia no contiene libros".into());
        }
        Ok(Self { conn, path: path.to_path_buf(), meta, books })
    }

    pub fn book(&self, number: u16) -> Option<&BookInfo> {
        self.books.get(number.checked_sub(1)? as usize).filter(|b| b.number == number).or_else(|| self.books.iter().find(|b| b.number == number))
    }

    pub fn book_by_usfm(&self, usfm: &str) -> Option<&BookInfo> {
        self.books.iter().find(|b| b.usfm.eq_ignore_ascii_case(usfm))
    }

    pub fn chapter(&self, book: u16, chapter: u16) -> Result<Chapter, String> {
        let lo = verse_id(book, chapter, 0);
        let hi = verse_id(book, chapter, 999);
        let verses = self
            .conn
            .prepare_cached("SELECT verse, verse_end, text FROM verses WHERE id BETWEEN ?1 AND ?2 ORDER BY id")
            .and_then(|mut st| {
                st.query_map(params![lo, hi], |r| Ok(Verse { number: r.get(0)?, end: r.get(1)?, text: r.get(2)? }))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|e| format!("Error al leer el capítulo: {e}"))?;
        let headings = self
            .conn
            .prepare_cached("SELECT before_verse, kind, text FROM headings WHERE book=?1 AND chapter=?2 ORDER BY rowid")
            .and_then(|mut st| {
                st.query_map(params![book, chapter], |r| Ok(Heading { before_verse: r.get(0)?, kind: r.get(1)?, text: r.get(2)? }))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .unwrap_or_default();
        Ok(Chapter { book, chapter, verses, headings })
    }

    /// Búsqueda de texto completo (sin importar acentos ni mayúsculas).
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
        let Some(fts) = fts_query(query) else { return Ok(Vec::new()) };
        let mut st = self
            .conn
            .prepare_cached(
                "SELECT v.book, v.chapter, v.verse, highlight(verses_fts, 0, char(1), char(2))
                 FROM verses_fts JOIN verses v ON v.id = verses_fts.rowid
                 WHERE verses_fts MATCH ?1 ORDER BY rank LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        st.query_map(params![fts, limit as i64], |r| {
            Ok(SearchHit { book: r.get(0)?, chapter: r.get(1)?, verse: r.get(2)?, marked: r.get(3)? })
        })
        .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("Error de búsqueda: {e}"))
    }
}

/// Convierte lo que escribe el usuario en una consulta FTS5 segura.
/// Todas las palabras deben aparecer; la última admite prefijo ("aman" → "amaneció").
/// Entre comillas se busca la frase exacta.
fn fts_query(input: &str) -> Option<String> {
    let input = input.trim();
    if let Some(phrase) = input.strip_prefix('"') {
        let phrase = phrase.trim_end_matches('"');
        let words: Vec<String> = fold(phrase).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
        return (!words.is_empty()).then(|| format!("\"{}\"", words.join(" ")));
    }
    let words: Vec<String> = fold(input)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\""))
        .collect();
    if words.is_empty() {
        return None;
    }
    let mut q = words.join(" ");
    if words.last().is_some_and(|w| w.chars().count() >= 6) {
        q.push('*');
    }
    Some(q)
}

/// Busca archivos de Biblia (`*.sqlite`, `*.bible`) en las carpetas indicadas.
pub fn discover(dirs: &[PathBuf]) -> Vec<(PathBuf, BibleMeta)> {
    let mut out: Vec<(PathBuf, BibleMeta)> = Vec::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        let mut paths: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sqlite") || e.eq_ignore_ascii_case("bible")))
            .collect();
        paths.sort();
        for p in paths {
            if out.iter().any(|(q, _)| same_file(q, &p)) {
                continue;
            }
            if let Ok(b) = Bible::open(&p) {
                out.push((p, b.meta));
            }
        }
    }
    out
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fts_queries() {
        assert_eq!(fts_query("De tal manera").unwrap(), "\"de\" \"tal\" \"manera\"*");
        assert_eq!(fts_query("\"el señor es mi pastor\"").unwrap(), "\"el senor es mi pastor\"");
        assert!(fts_query("  ;; ").is_none());
        assert_eq!(fts_query("OR AND").unwrap(), "\"or\" \"and\"");
    }
}

#[cfg(test)]
mod db_tests {
    use super::*;

    /// Prueba con la Biblia real incluida (si existe).
    #[test]
    fn real_bible() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("biblias/RVA2015.sqlite");
        if !path.is_file() {
            return;
        }
        let t = std::time::Instant::now();
        let b = Bible::open(&path).unwrap();
        assert_eq!(b.books.len(), 66);
        let jn = b.book_by_usfm("JHN").unwrap();
        let ch = b.chapter(jn.number, 3).unwrap();
        assert!(ch.verses.iter().any(|v| v.number == 16 && v.text.contains("tal manera")));
        let r = crate::reference::parse("Jn 3:16", &b.books).unwrap();
        assert_eq!((r.book, r.chapter, r.verse), (jn.number, Some(3), Some(16)));
        let hits = b.search("senor es mi pastor", 10).unwrap();
        assert!(hits.iter().any(|h| h.book == 19 && h.chapter == 23 && h.verse == 1));
        // Debe ser prácticamente instantáneo.
        assert!(t.elapsed().as_millis() < 500, "{:?}", t.elapsed());
        for bk in &b.books {
            for c in 1..=bk.chapters {
                assert!(!b.chapter(bk.number, c).unwrap().verses.is_empty(), "{} {c}", bk.name);
            }
        }
    }
}
