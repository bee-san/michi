//! The words on their cards and the kanji in them: how well they know each, and
//! since when. No database here, only the collection in and rows out.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::NaiveDate;

use super::cards::MATURE;
use super::collection::{Card, Collection, State};
use super::history::Change;

/// How well they know a card. The best card of a word says it for the word, and
/// the best word of a kanji for the kanji.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Never studied, or set back to new.
    New = 1,
    /// Studied, and not known at the moment.
    Studied = 2,
    /// Known, by the rule of [`super::is_known`].
    Known = 3,
    /// Known, and it comes back after three weeks or more.
    WellKnown = 4,
}

impl Level {
    /// From the best to the least.
    pub const ALL: [Self; 4] = [Self::WellKnown, Self::Known, Self::Studied, Self::New];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WellKnown => "well_known",
            Self::Known => "known",
            Self::Studied => "studied",
            Self::New => "new",
        }
    }

    pub fn from_number(number: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|level| *level as i64 == number)
    }

    fn of(card: &Card, is_known: bool) -> Self {
        match card.state {
            State::Review if is_known && card.interval >= MATURE => Self::WellKnown,
            _ if is_known => Self::Known,
            State::New => Self::New,
            // Anki doesn't say whether a suspended card was set back to new, but
            // then it has no interval.
            State::Suspended if card.interval == 0 => Self::New,
            _ => Self::Studied,
        }
    }
}

/// Every word on a card that counts.
pub fn levels(
    collection: &Collection,
    counts: impl Fn(&Card) -> bool,
    known: &HashSet<i64>,
) -> BTreeMap<String, Level> {
    let mut found: BTreeMap<String, Level> = BTreeMap::new();
    for (id, card) in collection.cards.iter().filter(|(_, card)| counts(card)) {
        let Some(word) = collection.words.get(&card.note) else { continue };
        let level = Level::of(card, known.contains(id));
        match found.get_mut(word) {
            Some(there) => *there = level.max(*there),
            None => drop(found.insert(word.clone(), level)),
        }
    }
    found
}

/// The days on which a kanji became known, or no longer was. It is known as long
/// as one card is whose word has it. `changes` are those of the cards that
/// count, oldest first.
pub fn known_kanji(collection: &Collection, changes: &[Change]) -> Vec<(NaiveDate, char, bool)> {
    let mut kanji_of: HashMap<i64, Vec<char>> = HashMap::new();
    let mut cards: HashMap<char, i64> = HashMap::new();
    let mut rows = Vec::new();
    for day in changes.chunk_by(|a, b| a.day == b.day) {
        let mut before: BTreeMap<char, i64> = BTreeMap::new();
        for change in day {
            let kanji = kanji_of.entry(change.card).or_insert_with(|| {
                let word =
                    collection.cards.get(&change.card).and_then(|card| collection.words.get(&card.note));
                let kanji: BTreeSet<char> =
                    word.iter().flat_map(|word| crate::kanji::kanji_in(word)).collect();
                kanji.into_iter().collect()
            });
            for kanji in kanji {
                let cards = cards.entry(*kanji).or_default();
                before.entry(*kanji).or_insert(*cards);
                *cards += if change.known { 1 } else { -1 };
            }
        }
        for (kanji, before) in before {
            let now = cards[&kanji] > 0;
            if now != (before > 0) {
                rows.push((day[0].day, kanji, now));
            }
        }
    }
    rows
}

/// A note type as Settings shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub id: i64,
    pub name: String,
    pub notes: i64,
    pub fields: Vec<String>,
    pub field: Option<String>,
    pub examples: Vec<String>,
}

/// How many words show what is in a field.
const EXAMPLES: usize = 3;

/// The note types of the cards that count, the one with the most notes first.
pub fn note_types(collection: &Collection, counts: impl Fn(&Card) -> bool) -> Vec<Shown> {
    let notes: BTreeSet<i64> =
        collection.cards.values().filter(|card| counts(card)).map(|card| card.note).collect();
    let mut found: HashMap<i64, (i64, Vec<String>)> = HashMap::new();
    // The ID of a note is when it was made, so the newest are first.
    for note in notes.iter().rev() {
        let Some(kind) = collection.kinds.get(note) else { continue };
        let (notes, examples) = found.entry(*kind).or_default();
        *notes += 1;
        if let Some(word) = collection.words.get(note).filter(|_| examples.len() < EXAMPLES)
            && !examples.contains(word)
        {
            examples.push(word.clone());
        }
    }
    let mut shown: Vec<_> = collection
        .note_types
        .iter()
        .filter_map(|kind| {
            let (notes, examples) = found.remove(&kind.id)?;
            Some(Shown {
                id: kind.id,
                name: kind.name.clone(),
                notes,
                fields: kind.fields.clone(),
                field: kind.word.map(|place| kind.fields[place].clone()),
                examples,
            })
        })
        .collect();
    shown.sort_by_key(|kind| (std::cmp::Reverse(kind.notes), kind.id));
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// Cards 1 to 4, each with a note of the same number.
    fn collection(cards: [(State, i64); 4]) -> Collection {
        let card = |(id, (state, interval)): (i64, (State, i64))| {
            (id, Card { note: id, deck: 1, state, interval, due: 0, buried: false })
        };
        Collection {
            cards: (1..).zip(cards).map(card).collect(),
            words: [(1, "青い海"), (2, "海"), (3, "青空"), (4, "ケチ")]
                .map(|(id, word)| (id, word.into()))
                .into(),
            ..Collection::default()
        }
    }

    #[test]
    fn a_kanji_is_known_as_long_as_one_of_its_cards_is() {
        let collection = collection([(State::Review, 5); 4]);
        let change = |on: &str, card, known| Change { day: day(on), card, known };
        let changes = [
            change("2026-12-01", 1, true),
            change("2026-12-02", 2, true),
            change("2026-12-02", 4, true),
            // 青 goes with it, and 海 is still on card 2.
            change("2026-12-05", 1, false),
            // One comes and one goes on the same day: 海 stays.
            change("2026-12-06", 2, false),
            change("2026-12-06", 1, true),
            change("2026-12-07", 3, true),
        ];
        assert_eq!(
            known_kanji(&collection, &changes),
            [
                (day("2026-12-01"), '海', true),
                (day("2026-12-01"), '青', true),
                (day("2026-12-05"), '青', false),
                (day("2026-12-06"), '青', true),
                (day("2026-12-07"), '空', true),
            ]
        );
    }

    #[test]
    fn the_best_card_says_how_well_a_word_is_known() {
        let mut collection = collection([
            (State::Review, 21),
            (State::Review, 20),
            (State::Suspended, 9),
            (State::Suspended, 0),
        ]);
        // A second card with the word of the first.
        let again = Card { state: State::New, ..collection.cards[&1] };
        collection.cards.insert(5, again);
        let found = levels(&collection, |_| true, &HashSet::from([1, 2]));
        let expected = [
            ("ケチ", Level::New),
            ("海", Level::Known),
            ("青い海", Level::WellKnown),
            ("青空", Level::Studied),
        ];
        assert_eq!(found, expected.map(|(word, level)| (word.to_owned(), level)).into());
    }
}
