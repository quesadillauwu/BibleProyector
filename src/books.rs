//! Catálogo canónico de libros (USFM), abreviaturas y alias en español
//! usados por el importador y por el intérprete de referencias.

/// (USFM, abreviatura bonita, alias adicionales separados por `|`)
/// Los alias se comparan ya "plegados" (minúsculas, sin acentos, sin espacios).
pub const CANON: &[(&str, &str, &str)] = &[
    ("GEN", "Gn", "gn|gen|gene|genesis"),
    ("EXO", "Éx", "ex|exo|exod|exodo"),
    ("LEV", "Lv", "lv|lev|levi|levitico"),
    ("NUM", "Nm", "nm|nu|num|numeros"),
    ("DEU", "Dt", "dt|deu|deut|deuteronomio"),
    ("JOS", "Jos", "jos|josue"),
    ("JDG", "Jue", "jue|jc|juec|jueces"),
    ("RUT", "Rt", "rt|rut"),
    ("1SA", "1 S", "1s|1sa|1sam|1samuel"),
    ("2SA", "2 S", "2s|2sa|2sam|2samuel"),
    ("1KI", "1 R", "1r|1re|1rey|1reyes"),
    ("2KI", "2 R", "2r|2re|2rey|2reyes"),
    ("1CH", "1 Cr", "1cr|1cro|1cron|1cronicas"),
    ("2CH", "2 Cr", "2cr|2cro|2cron|2cronicas"),
    ("EZR", "Esd", "esd|esdr|esdras"),
    ("NEH", "Neh", "ne|neh|nehemias"),
    ("EST", "Est", "est|ester"),
    ("JOB", "Job", "jb|job"),
    ("PSA", "Sal", "sal|salm|salmo|salmos|sl|slm|ps"),
    ("PRO", "Pr", "pr|pro|prov|proverbios"),
    ("ECC", "Ec", "ec|ecl|ecle|ecles|eclesiastes|qo"),
    ("SNG", "Cnt", "cnt|cant|cantar|cantares|cantardeloscantares"),
    ("ISA", "Is", "is|isa|isaias"),
    ("JER", "Jer", "jr|jer|jere|jeremias"),
    ("LAM", "Lm", "lm|lam|lament|lamentaciones"),
    ("EZK", "Ez", "ez|eze|ezeq|ezequiel"),
    ("DAN", "Dn", "dn|da|dan|daniel"),
    ("HOS", "Os", "os|ose|oseas"),
    ("JOL", "Jl", "jl|joel"),
    ("AMO", "Am", "am|amo|amos"),
    ("OBA", "Abd", "ab|abd|abdias"),
    ("JON", "Jon", "jon|jonas"),
    ("MIC", "Mi", "mi|miq|miqueas"),
    ("NAM", "Nah", "na|nah|nahum"),
    ("HAB", "Hab", "hab|habacuc"),
    ("ZEP", "Sof", "so|sof|sofonias"),
    ("HAG", "Hag", "hag|hageo"),
    ("ZEC", "Zac", "za|zac|zacarias"),
    ("MAL", "Mal", "ml|mal|malaquias"),
    ("MAT", "Mt", "mt|mat|mateo"),
    ("MRK", "Mr", "mr|mc|mar|marc|marcos"),
    ("LUK", "Lc", "lc|lu|luc|lucas"),
    ("JHN", "Jn", "jn|juan"),
    ("ACT", "Hch", "hch|hc|hech|hechos"),
    ("ROM", "Ro", "ro|rm|rom|romanos"),
    ("1CO", "1 Co", "1co|1cor|1corintios"),
    ("2CO", "2 Co", "2co|2cor|2corintios"),
    ("GAL", "Gá", "ga|gal|galatas"),
    ("EPH", "Ef", "ef|efe|efes|efesios"),
    ("PHP", "Fil", "fil|flp|filip|filipenses"),
    ("COL", "Col", "col|colosenses"),
    ("1TH", "1 Ts", "1ts|1tes|1tesalonicenses"),
    ("2TH", "2 Ts", "2ts|2tes|2tesalonicenses"),
    ("1TI", "1 Ti", "1ti|1tm|1tim|1timoteo"),
    ("2TI", "2 Ti", "2ti|2tm|2tim|2timoteo"),
    ("TIT", "Tit", "tit|tito"),
    ("PHM", "Flm", "flm|filem|filemon"),
    ("HEB", "He", "he|heb|hebreos"),
    ("JAS", "Stg", "stg|sant|santiago|sg"),
    ("1PE", "1 P", "1p|1pe|1ped|1pedro"),
    ("2PE", "2 P", "2p|2pe|2ped|2pedro"),
    ("1JN", "1 Jn", "1jn|1juan"),
    ("2JN", "2 Jn", "2jn|2juan"),
    ("3JN", "3 Jn", "3jn|3juan"),
    ("JUD", "Jud", "jud|judas"),
    ("REV", "Ap", "ap|apo|apoc|apocalipsis"),
];

/// Índice canónico (0..66) de un código USFM.
pub fn canon_index(usfm: &str) -> Option<usize> {
    CANON.iter().position(|(u, _, _)| u.eq_ignore_ascii_case(usfm))
}

pub fn pretty_abbrev(usfm: &str) -> Option<&'static str> {
    canon_index(usfm).map(|i| CANON[i].1)
}

/// `true` si el libro pertenece al Antiguo Testamento.
pub fn is_old_testament(usfm: &str) -> bool {
    canon_index(usfm).is_none_or(|i| i < 39)
}

/// Intenta deducir el código USFM a partir de un nombre de libro cualquiera.
pub fn usfm_from_name(name: &str) -> Option<&'static str> {
    let key = crate::text::fold_compact(name);
    CANON
        .iter()
        .find(|(_, _, aliases)| aliases.split('|').any(|a| a == key))
        .map(|(u, _, _)| *u)
}
