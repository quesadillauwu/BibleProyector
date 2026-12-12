//! Intérprete de citas bíblicas escritas a mano: "Jn 3:16", "1 cor 13 4-7",
//! "salmo 23", "1ra de Juan 4.8", "Apocalipsis 21"...

use serde::{Deserialize, Serialize};

use crate::{bible::BookInfo, books::CANON, text::fold};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedRef {
    pub book: u16,
    pub chapter: Option<u16>,
    pub verse: Option<u16>,
    pub verse_end: Option<u16>,
}

/// Referencia guardable (historial, lista del servicio). Usa el código USFM para
/// funcionar aunque se cambie de versión de la Biblia.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Passage {
    pub usfm: String,
    pub chapter: u16,
    pub verse: u16,
    pub verse_end: u16,
}

pub fn format_ref(book_name: &str, chapter: u16, verse: u16, verse_end: u16) -> String {
    if verse == 0 {
        format!("{book_name} {chapter}")
    } else if verse_end > verse {
        format!("{book_name} {chapter}:{verse}-{verse_end}")
    } else {
        format!("{book_name} {chapter}:{verse}")
    }
}

fn strip_ordinal(s: &str) -> (Option<u8>, &str) {
    let s = s.trim_start();
    for (word, n) in [
        ("primera ", 1),
        ("primero ", 1),
        ("primer ", 1),
        ("segunda ", 2),
        ("segundo ", 2),
        ("tercera ", 3),
        ("tercero ", 3),
        ("iii ", 3),
        ("ii ", 2),
        ("i ", 1),
    ] {
        if let Some(rest) = s.strip_prefix(word) {
            return (Some(n), rest.trim_start_matches(" de ").trim_start());
        }
    }
    let mut chars = s.char_indices();
    if let Some((_, c @ '1'..='3')) = chars.next() {
        let n = c as u8 - b'0';
        let rest = &s[1..];
        // El dígito debe ir seguido (tarde o temprano) por letras, si no es un número suelto.
        let rest_trim = rest.trim_start_matches([' ', '.']);
        if !rest_trim.starts_with(|c: char| c.is_alphabetic()) {
            return (None, s);
        }
        // Sufijos ordinales pegados: 1ra, 1a, 1ro, 2da, 3er, 1º
        for suf in ["ra", "da", "ro", "do", "er", "a", "o", "º", "ª"] {
            if let Some(r) = rest.strip_prefix(suf)
                && r.starts_with([' ', '.'])
            {
                let r = r.trim_start_matches([' ', '.']);
                let r = r.strip_prefix("de ").unwrap_or(r);
                return (Some(n), r);
            }
        }
        return (Some(n), rest_trim);
    }
    (None, s)
}

/// Interpreta `input` usando los libros de la Biblia abierta.
pub fn parse(input: &str, books: &[BookInfo]) -> Option<ParsedRef> {
    let folded = fold(input.trim());
    if folded.is_empty() {
        return None;
    }
    let (ordinal, rest) = strip_ordinal(&folded);

    // Nombre del libro: letras (y espacios/puntos) hasta el primer dígito.
    let split = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
    let (name_part, nums_part) = rest.split_at(split);
    let name: String = name_part.chars().filter(|c| c.is_alphabetic()).collect();
    if name.is_empty() {
        return None;
    }
    // Solo letras, espacios y puntos antes de los números.
    if name_part.chars().any(|c| !(c.is_alphabetic() || c == ' ' || c == '.')) {
        return None;
    }
    let key = match ordinal {
        Some(n) => format!("{n}{name}"),
        None => name.clone(),
    };
    let book = match_book(&key, ordinal, books)?;

    let (chapter, verse, verse_end) = parse_numbers(nums_part)?;
    Some(ParsedRef { book, chapter, verse, verse_end })
}

fn match_book(key: &str, ordinal: Option<u8>, books: &[BookInfo]) -> Option<u16> {
    let compact = |s: &str| -> String { fold(s).chars().filter(|c| c.is_alphanumeric()).collect() };
    let aliases_of = |usfm: &str| -> Vec<&'static str> {
        CANON
            .iter()
            .find(|(u, _, _)| u.eq_ignore_ascii_case(usfm))
            .map(|(_, _, a)| a.split('|').collect())
            .unwrap_or_default()
    };
    // 1) Coincidencia exacta con alias, nombre o código USFM.
    for b in books {
        if compact(&b.name) == key || b.usfm.eq_ignore_ascii_case(key) || aliases_of(&b.usfm).contains(&key) {
            return Some(b.number);
        }
    }
    // 2) Prefijo del nombre o de un alias (el primero en orden canónico gana).
    if key.chars().filter(|c| c.is_alphabetic()).count() < 2 {
        return None;
    }
    for b in books {
        let starts_num = b.name.trim_start().starts_with(|c: char| c.is_ascii_digit());
        if ordinal.is_some() != starts_num {
            continue;
        }
        if compact(&b.name).starts_with(key) || aliases_of(&b.usfm).iter().any(|a| a.starts_with(key)) {
            return Some(b.number);
        }
    }
    None
}

/// "3:16-18" → (Some(3), Some(16), Some(18)). Acepta ":", ".", ",", espacio y "-", "–", " al ".
fn parse_numbers(s: &str) -> Option<(Option<u16>, Option<u16>, Option<u16>)> {
    let s = s.replace(" al ", "-").replace(" a ", "-").replace(['–', '—'], "-");
    let mut nums: Vec<u16> = Vec::new();
    let mut seps: Vec<char> = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                nums.push(cur.parse().ok()?);
                cur.clear();
            }
            match c {
                ':' | '.' | ',' | '-' => seps.push(c),
                ' ' | 'v' => {}
                _ => return None,
            }
        }
    }
    if !cur.is_empty() {
        nums.push(cur.parse().ok()?);
    }
    if nums.contains(&0) {
        return None;
    }
    // "Sal 23-24" (rango de capítulos) → solo el primero.
    let chapter_range = nums.len() == 2 && seps.first() == Some(&'-');
    match nums.as_slice() {
        [] => Some((None, None, None)),
        [c] => Some((Some(*c), None, None)),
        [c, _] if chapter_range => Some((Some(*c), None, None)),
        [c, v] => Some((Some(*c), Some(*v), None)),
        [c, v, e, ..] => Some((Some(*c), Some(*v), Some((*e).max(*v)))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn books() -> Vec<BookInfo> {
        CANON
            .iter()
            .enumerate()
            .map(|(i, (u, _, a))| {
                let name = match *u {
                    "1CO" => "1 Corintios".to_string(),
                    "1JN" => "1 Juan".to_string(),
                    "JHN" => "Juan".to_string(),
                    "PSA" => "Salmos".to_string(),
                    "GEN" => "Génesis".to_string(),
                    "JDG" => "Jueces".to_string(),
                    "PHP" => "Filipenses".to_string(),
                    "PHM" => "Filemón".to_string(),
                    _ => a.split('|').next_back().unwrap().to_string(),
                };
                BookInfo { number: i as u16 + 1, usfm: u.to_string(), name, abbrev: String::new(), chapters: 50, old_testament: i < 39 }
            })
            .collect()
    }

    fn p(s: &str) -> Option<(u16, Option<u16>, Option<u16>, Option<u16>)> {
        parse(s, &books()).map(|r| (r.book, r.chapter, r.verse, r.verse_end))
    }

    #[test]
    fn references() {
        assert_eq!(p("Jn 3:16"), Some((43, Some(3), Some(16), None)));
        assert_eq!(p("juan 3 16"), Some((43, Some(3), Some(16), None)));
        assert_eq!(p("Juan 3.16-18"), Some((43, Some(3), Some(16), Some(18))));
        assert_eq!(p("1 cor 13:4-7"), Some((46, Some(13), Some(4), Some(7))));
        assert_eq!(p("1Co 13"), Some((46, Some(13), None, None)));
        assert_eq!(p("1ra de Juan 4:8"), Some((62, Some(4), Some(8), None)));
        assert_eq!(p("primera corintios 13"), Some((46, Some(13), None, None)));
        assert_eq!(p("Sal 23"), Some((19, Some(23), None, None)));
        assert_eq!(p("salmo 23"), Some((19, Some(23), None, None)));
        assert_eq!(p("Génesis 1:1"), Some((1, Some(1), Some(1), None)));
        assert_eq!(p("gen 1"), Some((1, Some(1), None, None)));
        assert_eq!(p("Fil 4:13"), Some((50, Some(4), Some(13), None)));
        assert_eq!(p("Flm 1"), Some((57, Some(1), None, None)));
        assert_eq!(p("jue 6"), Some((7, Some(6), None, None)));
        assert_eq!(p("apoc 21:4"), Some((66, Some(21), Some(4), None)));
        assert_eq!(p("Ap 21 v 4"), Some((66, Some(21), Some(4), None)));
        assert_eq!(p("Romanos"), Some((45, None, None, None)));
        assert_eq!(p("amor"), None);
        assert_eq!(p("de tal manera"), None);
        assert_eq!(p("juan amor 3"), None);
        assert_eq!(p("3:16"), None);
        assert_eq!(p(""), None);
    }
}
