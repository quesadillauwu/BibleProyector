//! Utilidades de texto: plegado de acentos/mayúsculas para búsquedas.

use unicode_normalization::UnicodeNormalization;

/// Minúsculas y sin diacríticos: "Génesis" -> "genesis", "SEÑOR" -> "senor".
pub fn fold(s: &str) -> String {
    s.nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Igual que [`fold`] pero eliminando todo lo que no sea letra o dígito.
pub fn fold_compact(s: &str) -> String {
    fold(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Colapsa espacios repetidos y recorta.
pub fn clean_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = true;
    for c in s.chars() {
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folding() {
        assert_eq!(fold("Génesis"), "genesis");
        assert_eq!(fold("SEÑOR"), "senor");
        assert_eq!(fold_compact("1 Crónicas."), "1cronicas");
        assert_eq!(clean_spaces("  a   b \t c "), "a b c");
    }
}
