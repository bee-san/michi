//! Splits Japanese text into words, with Sudachi and its dictionary, and
//! decides which of them count. No database here.
//!
//! The dictionary is a file of 200 MB that stays on the disk: the system maps
//! it into memory and takes that back whenever it likes. It is opened when
//! there is text, and closed after it.

use std::path::Path;
use std::sync::LazyLock;

use anyhow::Context;
use regex::Regex;
use sudachi::analysis::Mode;
use sudachi::analysis::stateful_tokenizer::StatefulTokenizer;
use sudachi::config::ConfigBuilder;
use sudachi::dic::dictionary::JapaneseDictionary;
use sudachi::prelude::MorphemeList;

/// The most characters Sudachi gets at once. It takes 49,149 bytes.
const LONGEST: usize = 4000;

pub struct Splitter(JapaneseDictionary);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Word {
    /// The same for every spelling: 付ける for つける.
    pub key: String,
    /// The dictionary form as it was written.
    pub word: String,
}

/// A piece of text as Sudachi sees it.
struct Piece {
    surface: String,
    word: Word,
    /// “名詞-固有名詞-人名-名”.
    class: String,
    /// It isn't in the dictionary.
    unknown: bool,
    /// Its first character in the text, and how many it has.
    from: usize,
    length: usize,
}

/// What can count: common nouns, verbs, adjectives of both kinds, adverbs.
const WORDS: [&str; 5] = ["名詞-普通名詞", "動詞", "形容詞", "形状詞-一般", "副詞"];

/// After a noun, these make it somebody.
const AFTER_NAMES: [&str; 12] =
    ["さん", "ちゃん", "くん", "君", "さま", "様", "たん", "殿", "先輩", "先生", "氏", "っち"];

/// Short for ている, ておく and てしまう, which only add something to a verb.
const SHORT_HELPERS: [&str; 10] =
    ["てる", "でる", "とく", "どく", "てく", "でく", "ちゃう", "じゃう", "ちまう", "じまう"];

/// They stand in for others more often than for themselves.
const EMPTY: [&str; 9] = ["為る", "事", "こと", "物", "もの", "様", "よう", "の", "ん"];

impl Piece {
    fn is(&self, class: &str) -> bool {
        self.class.starts_with(class)
    }

    fn is_person(&self) -> bool {
        self.is("名詞-固有名詞-人名")
    }

    /// Whether it is a word, whatever stands around it.
    fn counts(&self) -> bool {
        static JAPANESE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("[ぁ-んァ-ヶ一-龥々]").expect("the pattern is valid"));
        static ONE_KANA: LazyLock<Regex> =
            LazyLock::new(|| Regex::new("^[ぁ-んァ-ヶー]$").expect("the pattern is valid"));
        !self.unknown
            && WORDS.iter().any(|class| self.is(class))
            && JAPANESE.is_match(&self.word.word)
            && !ONE_KANA.is_match(&self.word.word)
            && !EMPTY.contains(&self.word.key.as_str())
            && !SHORT_HELPERS.contains(&self.word.word.as_str())
    }
}

impl Splitter {
    pub fn open(dictionary: &Path) -> anyhow::Result<Self> {
        let config = ConfigBuilder::from_embedded()?.push_embedded().system_dict(dictionary).build();
        let dictionary = JapaneseDictionary::from_cfg(&config)
            .with_context(|| format!("Can't open the dictionary {}", dictionary.display()))?;
        Ok(Self(dictionary))
    }

    fn pieces(&self, text: &str) -> anyhow::Result<Vec<Piece>> {
        // The longest units: 日本語 and not 日本 and 語.
        let mut tokenizer = StatefulTokenizer::new(&self.0, Mode::C);
        let mut list = MorphemeList::empty(&self.0);
        let mut pieces = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        for (i, part) in chars.chunks(LONGEST).enumerate() {
            let part: String = part.iter().collect();
            tokenizer.reset().push_str(&part);
            tokenizer.do_tokenize()?;
            list.collect_results(&mut tokenizer)?;
            pieces.extend(list.iter().map(|piece| Piece {
                surface: piece.surface().to_owned(),
                word: Word {
                    key: piece.normalized_form().to_owned(),
                    word: piece.dictionary_form().to_owned(),
                },
                class: piece.part_of_speech()[..4].join("-"),
                unknown: piece.is_oov(),
                from: i * LONGEST + piece.begin_c(),
                length: piece.end_c() - piece.begin_c(),
            }));
        }
        Ok(pieces)
    }

    /// The words of a line, each as often as it is in there. Left out are
    /// names, numbers, single kana, particles and what isn't in the dictionary.
    pub fn words(&self, line: &str) -> anyhow::Result<Vec<Word>> {
        Ok(self.places(line)?.into_iter().map(|(word, _, _)| word).collect())
    }

    /// The same with where each one stands: its first character, and how many
    /// it has there.
    pub fn places(&self, line: &str) -> anyhow::Result<Vec<(Word, usize, usize)>> {
        let pieces = self.pieces(line)?;
        let from = after_speaker(&pieces);
        let counts = |i: usize| pieces[i].counts() && !is_name(&pieces, i) && !is_helper(&pieces, i);
        let found: Vec<usize> = (from..pieces.len()).filter(|&i| counts(i)).collect();
        Ok(pieces
            .into_iter()
            .enumerate()
            .filter(|(i, _)| found.binary_search(i).is_ok())
            .map(|(_, piece)| (piece.word, piece.from, piece.length))
            .collect())
    }

    /// The word a card is about, from its first field: 順番 for 順番に, and
    /// nothing for a sentence.
    pub fn on_card(&self, text: &str) -> anyhow::Result<Option<Word>> {
        let mut found = None;
        for piece in self.pieces(text)? {
            if piece.counts() && found.is_none() {
                found = Some(piece.word);
            } else if !(piece.is("助詞") || piece.is("助動詞") || piece.word.key == "為る") {
                return Ok(None);
            }
        }
        Ok(found)
    }
}

/// Where a line begins after the name of who says it: 【雪】 or 雪「.
fn after_speaker(pieces: &[Piece]) -> usize {
    if pieces.first().is_some_and(|first| ["【", "［"].contains(&first.surface.as_str())) {
        let end = pieces.iter().take(8).position(|piece| ["】", "］"].contains(&piece.surface.as_str()));
        return end.map_or(0, |end| end + 1);
    }
    for (i, piece) in pieces.iter().enumerate().take(6) {
        if ["「", "『"].contains(&piece.surface.as_str()) {
            return i;
        }
        let could_be = ["名詞", "代名詞", "接尾辞-名詞的", "接頭辞"].iter().any(|class| piece.is(class));
        if !could_be && !piece.unknown {
            break;
        }
    }
    0
}

/// A common noun that is somebody here: 雪 in 雪ちゃん, and the half of a full
/// name that the dictionary doesn't have as one.
fn is_name(pieces: &[Piece], i: usize) -> bool {
    let piece = &pieces[i];
    if !piece.is("名詞") {
        return false;
    }
    let before = i.checked_sub(1).map(|i| &pieces[i]);
    let after = pieces.get(i + 1);
    let polite = before.is_some_and(|before| ["お", "ご", "御"].contains(&before.surface.as_str()));
    let addressed = after.is_some_and(|after| {
        AFTER_NAMES.contains(&after.word.word.as_str()) && (after.is("接尾辞") || after.is("名詞"))
    });
    let one_kanji = piece.surface.chars().count() == 1;
    (addressed && !polite)
        || before.is_some_and(Piece::is_person)
        || (one_kanji && after.is_some_and(Piece::is_person))
}

/// The second verb of 食べてみる or 泣いてしまう.
fn is_helper(pieces: &[Piece], i: usize) -> bool {
    pieces[i].is("動詞-非自立可能")
        && i.checked_sub(1).is_some_and(|before| {
            pieces[before].is("助詞-接続助詞") && ["て", "で"].contains(&pieces[before].surface.as_str())
        })
}
