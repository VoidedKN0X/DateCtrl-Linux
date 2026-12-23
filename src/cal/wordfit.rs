// SPDX-License-Identifier: GPL-3.0-only
//! Lines for an event's name in a narrow column of the week: whole words where they fit, a long word
//! broken with a hyphen and never just before its last letter. Plain text work; the caller measures.

/// A mark or joiner that belongs to the character before it.
fn sticks(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{200D}' | '\u{FE00}'..='\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}')
}

/// Letters of the scripts that break words with a hyphen.
fn hyphenates(c: char) -> bool {
    c.is_alphabetic() && c < '\u{0530}'
}

fn vowel(c: char) -> bool {
    "aeiouyàáâãäåæèéêëìíîïòóôõöøœùúûüýÿ".contains(c.to_lowercase().next().unwrap_or(c))
}

/// Whether a syllable likely starts at `i`: a consonant and then a vowel, with a vowel somewhere
/// before it. Rough, but the same rule reads well in Dutch, French, German and English.
fn syllable(at: &[(usize, char)], i: usize) -> bool {
    let c = |n: usize| at.get(n).map(|x| x.1.to_ascii_lowercase());
    // Written as two letters, said as one.
    let pair = |n: usize| matches!((c(n), c(n + 1)), (Some('c' | 's' | 'p'), Some('h')) | (Some('q'), Some('u')) | (Some('c'), Some('k')));
    let next = if pair(i) { i + 2 } else { i + 1 };
    !vowel(at[i].1) && at.get(next).is_some_and(|x| vowel(x.1)) && !pair(i - 1) && at[..i].iter().any(|x| vowel(x.1))
}

/// The words of `text`, and whether each goes right after the one before it ("Kerst-" "markt").
fn words(text: &str) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = vec![];
    for w in text.split_whitespace() {
        let mut joined = false;
        let mut cur = String::new();
        let mut chars = w.chars().peekable();
        while let Some(c) = chars.next() {
            let mid = cur.chars().next_back().is_some_and(char::is_alphanumeric) && chars.peek().is_some();
            cur.push(c);
            if mid && matches!(c, '-' | '/' | '–') {
                out.push((std::mem::take(&mut cur), joined));
                joined = true;
            }
        }
        if !cur.is_empty() {
            out.push((cur, joined));
        }
    }
    out
}

/// As much of the start of `s` as fits in `width`, at least one character: (bytes, with a hyphen).
/// Broken inside a word, at least two letters stay on both sides of the hyphen.
fn split(s: &str, width: i32, measure: &dyn Fn(&str) -> i32) -> (usize, bool) {
    let at: Vec<(usize, char)> = s.char_indices().collect();
    let inside = |i: usize| sticks(at[i].1) || at[i - 1].1 == '\u{200D}';
    // One whole character, whatever its width.
    let mut plain = (1..at.len()).find(|i| !inside(*i)).map_or(s.len(), |i| at[i].0);
    let (mut hyphen, mut between) = (None, None);
    for i in 1..at.len() {
        if inside(i) {
            continue;
        }
        let cut = at[i].0;
        if measure(&s[..cut]) > width {
            break;
        }
        plain = cut;
        if i >= 2 && at.len() - i >= 2 && hyphenates(at[i - 1].1) && hyphenates(at[i].1) && measure(&format!("{}-", &s[..cut])) <= width {
            hyphen = Some(cut);
            if syllable(&at, i) {
                between = Some(cut);
            }
        }
    }
    // Between two syllables when that keeps at least half of what fits.
    let letters = |to: usize| s[..to].chars().count();
    if let Some(b) = between.filter(|b| letters(*b) * 2 >= letters(plain)) {
        return (b, true);
    }
    match hyphen {
        // Only when the hyphen costs no more than two letters.
        Some(h) if letters(plain) <= letters(h) + 2 => (h, true),
        _ => (plain, false),
    }
}

/// `text` in at most `most` lines of `width`.
pub fn lines(text: &str, width: i32, most: usize, measure: &dyn Fn(&str) -> i32) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut cur = String::new();
    for (word, joined) in words(text) {
        let space = if cur.is_empty() || joined { "" } else { " " };
        if !cur.is_empty() && measure(&format!("{cur}{space}{word}")) <= width {
            cur = format!("{cur}{space}{word}");
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        let mut rest = word.as_str();
        while out.len() < most && measure(rest) > width && rest.chars().count() > 1 {
            let (n, h) = split(rest, width, measure);
            if n >= rest.len() {
                break;
            }
            out.push(format!("{}{}", &rest[..n], if h { "-" } else { "" }));
            rest = &rest[n..];
        }
        cur = rest.to_string();
        if out.len() >= most {
            break;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.truncate(most);
    out
}

/// One line: what fits of `text`, whole characters only.
pub fn cut(text: &str, width: i32, measure: &dyn Fn(&str) -> i32) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if measure(&text) <= width {
        return text;
    }
    let mut end = text.len();
    for (i, c) in text.char_indices().rev() {
        end = i;
        if !sticks(c) && measure(text[..end].trim_end()) <= width {
            break;
        }
    }
    text[..end].trim_end().trim_end_matches('\u{200D}').to_string()
}

/// How far to shrink the letters (1 down to `least`) so that the longest word that can fit whole does.
pub fn shrink(text: &str, width: i32, one_line: bool, least: f64, measure: &dyn Fn(&str) -> i32) -> f64 {
    let whole = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut widths: Vec<i32> = words(text).iter().map(|(w, _)| measure(w)).collect();
    if one_line {
        // The whole name when it can be had, otherwise its first word.
        widths = vec![measure(&whole), widths.first().copied().unwrap_or(0)];
    }
    let need = widths.into_iter().map(|w| width as f64 / w.max(1) as f64).filter(|r| *r >= least);
    need.fold(1.0, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character ten wide.
    fn m(s: &str) -> i32 {
        s.chars().filter(|c| !sticks(*c)).count() as i32 * 10
    }
    fn l(s: &str, w: i32) -> Vec<String> {
        lines(s, w, 20, &m)
    }

    #[test]
    fn whole_words_stay_whole() {
        assert_eq!(l("Lunch with Bob", 60), ["Lunch", "with", "Bob"]);
        assert_eq!(l("Call the bank", 80), ["Call the", "bank"]);
        assert_eq!(l("  ", 60), Vec::<String>::new());
    }

    #[test]
    fn long_words_get_a_hyphen_and_no_lone_letter() {
        assert_eq!(l("Christmas dinner", 70), ["Christ-", "mas", "dinner"]);
        // "Dentis" + "t" would fit: one letter alone is worse.
        assert_eq!(l("Dentist", 60), ["Den-", "tist"]);
        assert_eq!(l("Zahnarzttermin", 60), ["Zah-", "narzt-", "termin"]);
        assert_eq!(l("Boodschappen", 70), ["Boods-", "chappen"]);
        assert_eq!(l("Verjaardagsfeestje", 80), ["Verjaar-", "dags-", "feestje"]);
        // Its own hyphen is a place to break.
        assert_eq!(l("Kerst-markt", 70), ["Kerst-", "markt"]);
        // What is left of a word shares its line with the next one.
        assert_eq!(l("Christmas at home", 70), ["Christ-", "mas at", "home"]);
    }

    #[test]
    fn very_narrow_or_not_letters() {
        assert_eq!(l("Work", 20), ["Wo", "rk"]);
        assert_eq!(l("Work", 5), ["W", "o", "r", "k"]);
        assert_eq!(l("0123456789", 40), ["0123", "4567", "89"]);
        assert_eq!(l("会议会议会议", 30), ["会议会", "议会议"]);
        // A letter keeps its accent.
        assert_eq!(l("e\u{0301}e\u{0301}e\u{0301}", 10), ["e\u{0301}", "e\u{0301}", "e\u{0301}"]);
        // Nor does an emoji of several parts come apart.
        assert_eq!(l("👨\u{200D}👩\u{200D}👧ab", 10), ["👨\u{200D}👩\u{200D}👧", "a", "b"]);
        assert_eq!(lines("one two three", 50, 2, &m), ["one", "two"]);
        assert_eq!(lines("Donaudampfschifffahrt", 50, 2, &m), ["Dona-", "udam-"]);
    }

    #[test]
    fn one_line_ends_with_a_whole_character() {
        assert_eq!(cut("Medicine", 65, &m), "Medici");
        assert_eq!(cut("Bin day", 45, &m), "Bin");
        assert_eq!(cut("Swim", 45, &m), "Swim");
        assert_eq!(cut("Swim", 5, &m), "");
    }

    #[test]
    fn shrinks_only_when_it_helps() {
        assert_eq!(shrink("Lunch with", 60, false, 0.85, &m), 1.0);
        assert!((shrink("Dentist", 63, false, 0.85, &m) - 0.9).abs() < 1e-9);
        // "Christmas" can't fit: it's broken, at full size.
        assert_eq!(shrink("Christmas Eve", 60, false, 0.85, &m), 1.0);
        assert!((shrink("Christmas project", 63, false, 0.85, &m) - 0.9).abs() < 1e-9);
        assert!((shrink("Medicine", 72, true, 0.85, &m) - 0.9).abs() < 1e-9);
    }
}
