//! Statistiques de texte (mots, caractères, temps de lecture).
//!
//! Module volontairement sans FFI : il est testable sur n'importe quelle
//! plateforme et sert à alimenter le sous-titre de la fenêtre.

/// Vitesse de lecture moyenne retenue pour le calcul du temps de lecture.
pub const WORDS_PER_MINUTE: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    pub words: usize,
    pub characters: usize,
    pub characters_no_spaces: usize,
    pub sentences: usize,
    pub paragraphs: usize,
    pub minutes: usize,
}

/// Analyse `text` et renvoie les statistiques d'écriture.
pub fn analyze(text: &str) -> Stats {
    let mut words = 0usize;
    let mut sentences = 0usize;
    let mut paragraphs = 0usize;

    for line in text.split('\n') {
        let meaningful = line.chars().any(|c| c.is_alphanumeric());
        if meaningful {
            paragraphs += 1;
        }
        for token in line.split_whitespace() {
            if token.chars().any(|c| c.is_alphanumeric()) {
                words += 1;
            }
        }
        for c in line.chars() {
            if matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？') {
                sentences += 1;
            }
        }
    }

    let characters = text.chars().count();
    let characters_no_spaces = text.chars().filter(|c| !c.is_whitespace()).count();
    let minutes = if words == 0 {
        0
    } else {
        // Arrondi au supérieur, au minimum une minute.
        (words + WORDS_PER_MINUTE - 1) / WORDS_PER_MINUTE
    };

    Stats {
        words,
        characters,
        characters_no_spaces,
        sentences,
        paragraphs,
        minutes,
    }
}

/// Sépare les milliers par une espace fine insécable, à la française.
pub fn format_count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    out
}

fn plural(n: usize, singular: &str, plural: &str) -> String {
    format!(
        "{} {}",
        format_count(n),
        if n > 1 { plural } else { singular }
    )
}

impl Stats {
    pub fn words_label(&self) -> String {
        plural(self.words, "mot", "mots")
    }

    pub fn minutes_label(&self) -> String {
        plural(self.minutes, "min de lecture", "min de lecture")
    }

    /// `1 245 mots · 7 min de lecture`
    pub fn summary(&self) -> String {
        format!("{} · {}", self.words_label(), self.minutes_label())
    }

    /// Version longue utilisée dans l'infobulle / la fenêtre d'aide.
    #[allow(dead_code)]
    pub fn detail(&self) -> String {
        format!(
            "{} · {} caractères ({} hors espaces) · {} paragraphes · {}",
            self.words_label(),
            format_count(self.characters),
            format_count(self.characters_no_spaces),
            format_count(self.paragraphs),
            self.minutes_label()
        )
    }
}

#[allow(dead_code)]
pub fn summary(text: &str) -> String {
    analyze(text).summary()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_text() {
        let s = analyze("");
        assert_eq!(s.words, 0);
        assert_eq!(s.minutes, 0);
        assert_eq!(s.paragraphs, 0);
        assert_eq!(s.summary(), "0 mot · 0 min de lecture");
    }

    #[test]
    fn counts_words_and_sentences() {
        let s = analyze("Bonjour le monde. Une autre phrase !\n\nNouveau paragraphe.");
        assert_eq!(s.words, 8);
        assert_eq!(s.sentences, 3);
        assert_eq!(s.paragraphs, 2);
        assert_eq!(s.minutes, 1);
    }

    #[test]
    fn ignores_punctuation_only_tokens() {
        let s = analyze("--- *** à ---");
        assert_eq!(s.words, 1);
    }

    #[test]
    fn thousand_separator() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1\u{202F}000");
        assert_eq!(format_count(1234567), "1\u{202F}234\u{202F}567");
    }

    #[test]
    fn singular_plural() {
        assert_eq!(analyze("mot").words_label(), "1 mot");
        assert_eq!(analyze("deux mots").words_label(), "2 mots");
    }

    #[test]
    fn reading_time_rounds_up() {
        let text = "mot ".repeat(201);
        let s = analyze(&text);
        assert_eq!(s.minutes, 2);
    }

    #[test]
    fn counts_unicode_characters() {
        let s = analyze("éèç😊");
        assert_eq!(s.characters, 4);
        assert_eq!(s.characters_no_spaces, 4);
    }
}
