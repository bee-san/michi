//! Which field of a note has the word on it. Every note type has its own names
//! and its own order, so Michi guesses, and they can say it better in Settings.

use std::sync::LazyLock;

use regex::Regex;

/// A kind of note, with the names of its fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteType {
    pub id: i64,
    pub name: String,
    pub fields: Vec<String>,
    /// The place of the field with the word. `None` if there is none.
    pub word: Option<usize>,
}

/// What the field with the word is called in note types that many people use,
/// without spaces and in small letters. The first ones are the surest.
const NAMES: [&str; 14] = [
    "expression",
    "word",
    "vocab",
    "vocabulary",
    "targetword",
    "vocabularykanji",
    "kanji",
    "単語",
    "語彙",
    "表現",
    "見出し語",
    "漢字",
    "japanese",
    "front",
];

/// The longest word is a phrase of a few words. More is a question.
const LONGEST_WORD: usize = 20;

/// Most words are no longer than this, and most sentences are.
const USUAL_WORD: usize = 8;

fn is_japanese(sign: char) -> bool {
    matches!(sign, 'ぁ'..='ゖ' | 'ァ'..='ヺ' | 'ー' | '々' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

/// A field without its HTML, and without readings such as 食[た]べる. `None`
/// if it is too long for a word, has the marks of a sentence, or no Japanese.
pub fn word_in(field: &str) -> Option<String> {
    static LEFT_OUT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<[^>]*>|\[[^\]]*\]|&nbsp;|\s").expect("the pattern is valid"));
    // Most fields are short, and nothing is taken out of a whole page.
    let end = field.char_indices().nth(2000).map_or(field.len(), |(place, _)| place);
    let word = LEFT_OUT.replace_all(&field[..end], "");
    let is_sentence = word.contains(['。', '、', '？', '！', '?', '!', '「']);
    let is_word = word.chars().count() <= LONGEST_WORD && word.chars().any(is_japanese) && !is_sentence;
    is_word.then(|| word.into_owned())
}

/// Finds the field with the word from its name and from what is in it.
/// `notes` has the fields of some notes, each as Anki keeps them.
///
/// Most of a field has to look like words, whatever it is called. Of those, one
/// with a usual name wins, and then the one with the most kanji, since a reading
/// has none. If two have as many, it is the first.
pub fn guess(fields: &[String], notes: &[String]) -> Option<usize> {
    let notes: Vec<Vec<&str>> = notes.iter().map(|note| note.split('\u{1f}').collect()).collect();
    let looks_right = |word: &str| {
        let (all, japanese) = (word.chars().count(), word.chars().filter(|sign| is_japanese(*sign)).count());
        all <= USUAL_WORD && japanese * 2 >= all
    };
    // How many of the notes have a word there, and how many one with a kanji.
    let tally = |place: usize| {
        let words =
            notes.iter().filter_map(|note| word_in(note.get(place)?)).filter(|word| looks_right(word));
        words.fold((0, 0), |(words, kanji), word| {
            (words + 1, kanji + usize::from(crate::kanji::kanji_in(&word).next().is_some()))
        })
    };
    let found: Vec<(usize, usize)> = (0..fields.len())
        .map(|place| (place, tally(place)))
        .filter(|(_, (words, _))| *words > 0 && words * 2 >= notes.len())
        .map(|(place, (_, kanji))| (place, kanji))
        .collect();
    let plain = |name: &str| name.to_lowercase().replace([' ', '_', '-'], "");
    let named = NAMES
        .iter()
        .find_map(|name| found.iter().map(|(place, _)| *place).find(|place| plain(&fields[*place]) == *name));
    named.or_else(|| {
        let most = found.iter().map(|(_, kanji)| *kanji).max()?;
        found.iter().find(|(_, kanji)| *kanji == most).map(|(place, _)| *place)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guessed(fields: &[&str], notes: &[&[&str]]) -> Option<usize> {
        let fields: Vec<_> = fields.iter().map(|name| (*name).to_owned()).collect();
        let notes: Vec<_> = notes.iter().map(|note| note.join("\u{1f}")).collect();
        guess(&fields, &notes)
    }

    #[test]
    fn the_field_with_the_word_is_found_by_its_name_and_by_what_is_in_it() {
        // Named as usual, wherever it is.
        let grammar: [&[&str]; 2] = [&["te-iru", "ている", "ている", "N5"], &["zuni", "ずに", "ずに", "N3"]];
        assert_eq!(guessed(&["Key", "Title", "Expression", "JLPT"], &grammar), Some(2));
        // Other names: the one with the kanji, and not its reading or sentence.
        let own: [&[&str]; 2] = [
            &["部屋の前で、やたら図体のでかい男がいた。", "ずうたい", "図体", "body"],
            &["まさか10分ももたないなんて、信じられない。", "しんじる", "信じる", "to believe"],
        ];
        assert_eq!(guessed(&["Satz", "Lesung", "Wort", "Bedeutung"], &own), Some(2));
        // A usual name for something else says nothing.
        let turned: [&[&str]; 2] = [&["a body", "図体"], &["to believe", "信じる"]];
        assert_eq!(guessed(&["Front", "Back"], &turned), Some(1));
    }

    #[test]
    fn a_note_type_can_have_no_word() {
        let english: [&[&str]; 2] = [&["What is a tonus?", "A state"], &["Who made Zstandard?", "Facebook"]];
        assert_eq!(guessed(&["Front", "Back"], &english), None);
        let pair: [&[&str]; 1] = [&["a-vs-b", "そうだ (looks) or そうだ (I hear)"]];
        assert_eq!(guessed(&["Key", "Title"], &pair), None);
        let sentences: [&[&str]; 1] = [&["別の部屋の前で、やたら図体のでかい男", "x"]];
        assert_eq!(guessed(&["Expression", "Meaning"], &sentences), None);
        assert_eq!(guessed(&["Expression"], &[]), None);
    }

    #[test]
    fn a_word_is_taken_out_of_its_html_and_readings() {
        assert_eq!(word_in("<b>食[た]べ</b>る&nbsp;").as_deref(), Some("食べる"));
        assert_eq!(word_in("夏の海は、とても青いね。今日もきっと、暑くなるよ。"), None);
        assert_eq!((word_in("PC"), word_in(""), word_in("海は青い？")), (None, None, None));
        assert_eq!(word_in(&format!("<i>{}</i>", "あ".repeat(3000))), None);
    }
}
