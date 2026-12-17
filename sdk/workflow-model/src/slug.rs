//! The words part of a page address, as Tawks writes it everywhere: letters
//! and digits in lower case, accents dropped, anything else one dash between.
//! A bot that addresses pages as `<words>-<id>` and a hub page linking to
//! them share this, so both write the same address for the same name.

pub fn words(text: &str) -> String {
    let mut out = String::new();
    for c in unidecode::unidecode(text).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_drop_accents_and_punctuation() {
        assert_eq!(words("David Pastrňák"), "david-pastrnak");
        assert_eq!(words("A. Lafrenière"), "a-lafreniere");
        assert_eq!(words("  J.T. Miller "), "j-t-miller");
        assert_eq!(words("R. O'Reilly"), "r-o-reilly");
        assert_eq!(words("..."), "");
    }
}
