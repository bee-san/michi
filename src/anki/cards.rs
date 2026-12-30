//! What the collection says about the cards themselves: where each one stood on
//! each day, when they come back, which ones they made, and where they are from.
//! No database here, only the collection in and numbers out.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Days, NaiveDate, Utc};

use super::collection::{Card, Collection, State};
use crate::days::{Calendar, DayFinder};

/// From this interval on, in days, Anki calls a card mature.
pub const MATURE: i64 = 21;

/// Cards made closer together than this came in bulk, with a deck or from a
/// script: nobody makes two in a second.
const ONE_AT_A_TIME: i64 = 1000;

/// How far ahead the days are kept on which cards come back.
const AHEAD: u64 = 366;

/// Above this, Anki means a Unix time in seconds and not a number of days.
const UNIX_TIME: i64 = 1_000_000_000;

/// A card got another interval: from an answer, from Anki's scheduler, or by
/// hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Unix milliseconds.
    pub at: i64,
    pub card: i64,
    /// In days. Below zero it is in seconds, for cards that are being learned.
    /// 0 is a card that was set back to new.
    pub interval: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    New,
    Learning,
    Young,
    Mature,
}

impl Stage {
    fn with(interval: i64) -> Self {
        match interval {
            ..0 => Self::Learning,
            0 => Self::New,
            1..MATURE => Self::Young,
            MATURE.. => Self::Mature,
        }
    }

    /// Where a card stands now. `None` for a suspended one.
    fn of(card: &Card) -> Option<Self> {
        match card.state {
            State::New => Some(Self::New),
            State::Learning => Some(Self::Learning),
            State::Review => Some(Self::with(card.interval.max(1))),
            State::Suspended => None,
        }
    }
}

/// How many cards are in each stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stages {
    pub new: i64,
    pub learning: i64,
    pub young: i64,
    pub mature: i64,
}

impl Stages {
    fn add(&mut self, stage: Stage, cards: i64) {
        *match stage {
            Stage::New => &mut self.new,
            Stage::Learning => &mut self.learning,
            Stage::Young => &mut self.young,
            Stage::Mature => &mut self.mature,
        } += cards;
    }
}

/// Where the cards there are now stood at the end of each day on which
/// that changed. The first row is the day of the first step, and has the cards
/// that were there before it. The last one is today, as the cards are now.
///
/// A suspended card is in the rows up to its last answer, as with the known
/// cards. One that was deleted is in none.
pub fn stages(
    calendar: &Calendar,
    collection: &Collection,
    counts: impl Fn(&Card) -> bool,
    today: NaiveDate,
) -> BTreeMap<NaiveDate, Stages> {
    let mut last_answer: HashMap<i64, i64> = HashMap::new();
    for answer in collection.answers.iter().filter(|answer| !answer.preview) {
        last_answer.insert(answer.card, answer.id);
    }
    let there: HashMap<i64, &Card> = collection
        .cards
        .iter()
        .filter(|(id, card)| counts(card) && (card.state != State::Suspended || last_answer.contains_key(id)))
        .map(|(id, card)| (*id, card))
        .collect();
    let over = |id: i64| last_answer.get(&id).filter(|_| there[&id].state == State::Suspended);
    let mut changes: BTreeMap<NaiveDate, Stages> = BTreeMap::new();
    let mut now: HashMap<i64, Stage> = HashMap::new();
    let mut finder = DayFinder::new(calendar);
    for step in collection.steps.iter().filter(|step| there.contains_key(&step.card)) {
        if over(step.card).is_some_and(|last| step.at > *last) {
            continue;
        }
        let day = finder.day(at(step.at));
        let before = *now.entry(step.card).or_insert_with(|| {
            // Its ID is when it was made, unless it came with a history.
            let made = calendar.day_of(at(step.card)).min(day);
            changes.entry(made).or_default().add(Stage::New, 1);
            Stage::New
        });
        let after = Stage::with(step.interval);
        let change = changes.entry(day).or_default();
        change.add(before, -1);
        change.add(after, 1);
        now.insert(step.card, after);
    }
    let first = collection.steps.first().map_or(today, |step| calendar.day_of(at(step.at)).min(today));
    // There always is a first row, so that a later reading takes all of these away.
    changes.entry(first).or_default();
    for id in there.keys().filter(|id| !now.contains_key(id)) {
        changes.entry(calendar.day_of(at(*id))).or_default().add(Stage::New, 1);
    }
    for (id, stage) in now {
        if let Some(last) = over(id) {
            changes.entry(finder.day(at(*last))).or_default().add(stage, -1);
        }
    }

    let mut rows: BTreeMap<NaiveDate, Stages> = BTreeMap::new();
    let mut sum = Stages::default();
    for (day, change) in changes {
        sum.new += change.new;
        sum.learning += change.learning;
        sum.young += change.young;
        sum.mature += change.mature;
        rows.insert(day.clamp(first, today), sum);
    }
    let mut last = Stages::default();
    there.values().filter_map(|card| Stage::of(card)).for_each(|stage| last.add(stage, 1));
    rows.insert(today, last);
    rows
}

fn at(milliseconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(milliseconds).unwrap_or_default()
}

/// How many cards come back on which day. Days before today have the cards that
/// are still waiting. New cards have no day.
pub fn due(
    calendar: &Calendar,
    collection: &Collection,
    counts: impl Fn(&Card) -> bool,
    today: NaiveDate,
) -> BTreeMap<NaiveDate, i64> {
    let mut days = BTreeMap::new();
    // Anki counts days from the one the collection was made on.
    let start = collection.made_on.or_else(|| Some(calendar.day_of(collection.made_at?)));
    let last = today + Days::new(AHEAD);
    for card in collection.cards.values().filter(|card| counts(card)) {
        if matches!(card.state, State::New | State::Suspended) {
            continue;
        }
        let day = if card.due > UNIX_TIME {
            DateTime::from_timestamp_secs(card.due).map(|at| calendar.day_of(at))
        } else {
            start.and_then(|start| start.checked_add_signed(chrono::Duration::try_days(card.due)?))
        };
        let Some(mut day) = day else { continue };
        // One that was buried stays away until tomorrow.
        if card.buried {
            day = day.max(today + Days::new(1));
        }
        if day <= last {
            *days.entry(day).or_default() += 1;
        }
    }
    days
}

/// Cards made on one day, and what has become of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mined {
    pub cards: i64,
    pub known: i64,
    /// Never studied so far.
    pub new: i64,
    pub suspended: i64,
}

/// The cards of notes that were made one at a time, or by an app that mines in
/// batches, by the day of the note. Notes from before the first review came with
/// a deck that somebody else made.
pub fn mined(
    calendar: &Calendar,
    collection: &Collection,
    counts: impl Fn(&Card) -> bool,
    known: &HashSet<i64>,
) -> BTreeMap<NaiveDate, Mined> {
    let first = collection.answers.first().map(|answer| calendar.day_of(answer.at()));
    // The ID of a note is when it was made.
    let (batches, mut made): (Vec<i64>, Vec<i64>) =
        collection.notes.keys().copied().partition(|note| collection.in_batches.contains(note));
    made.sort_unstable();
    let mut finder = DayFinder::new(calendar);
    let mut alone: HashMap<i64, NaiveDate> = HashMap::new();
    let mut add = |note: i64| {
        let day = finder.day(at(note));
        if first.is_none_or(|first| day >= first) {
            alone.insert(note, day);
        }
    };
    batches.into_iter().for_each(&mut add);
    for (i, &note) in made.iter().enumerate() {
        let near =
            |other: Option<&i64>| other.is_some_and(|other| note.abs_diff(*other) < ONE_AT_A_TIME as u64);
        if near(i.checked_sub(1).and_then(|i| made.get(i))) || near(made.get(i + 1)) {
            continue;
        }
        add(note);
    }
    let mut days: BTreeMap<NaiveDate, Mined> = BTreeMap::new();
    for (id, card) in collection.cards.iter().filter(|(_, card)| counts(card)) {
        let Some(day) = alone.get(&card.note) else { continue };
        let day = days.entry(*day).or_default();
        day.cards += 1;
        day.known += i64::from(known.contains(id));
        day.new += i64::from(card.state == State::New);
        day.suspended += i64::from(card.state == State::Suspended);
    }
    days
}

/// What a tag says about where a note is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Deck,
    Game,
    Show,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deck => "deck",
            Self::Game => "game",
            Self::Show => "show",
        }
    }
}

/// The game or show in the tags of a note: “Game::Summer_Pockets” from
/// GameSentenceMiner and LearnFromGames, “telly::fairy_tail” from Telly. Only
/// the first one, so that no card is from two titles.
pub fn title_in(tags: &str) -> Option<(Kind, String)> {
    tags.split_whitespace().find_map(|tag| {
        let (app, rest) = tag.split_once("::")?;
        let kind = match app.to_ascii_lowercase().as_str() {
            "game" => Kind::Game,
            "telly" => Kind::Show,
            _ => return None,
        };
        let name = rest.split("::").next().unwrap_or(rest).replace('_', " ");
        let name = name.trim();
        (!name.is_empty()).then(|| (kind, name.to_owned()))
    })
}

/// Whether the tags say that a note is from Yomine, which can make several in a
/// second.
pub fn mined_in_batches(tags: &str) -> bool {
    tags.split_whitespace().any(|tag| tag.eq_ignore_ascii_case("yomine"))
}

/// How many cards each deck and each title has, and how many are known.
pub fn origins(
    collection: &Collection,
    counts: impl Fn(&Card) -> bool,
    known: &HashSet<i64>,
) -> BTreeMap<(Kind, String), (i64, i64)> {
    let decks: HashMap<i64, &str> =
        collection.decks.iter().map(|deck| (deck.id, deck.name.as_str())).collect();
    let mut found: BTreeMap<(Kind, String), (i64, i64)> = BTreeMap::new();
    for (id, card) in collection.cards.iter().filter(|(_, card)| counts(card)) {
        let deck = decks.get(&card.deck).filter(|name| !name.is_empty());
        let title = collection.notes.get(&card.note).cloned().flatten();
        for origin in deck.map(|name| (Kind::Deck, (*name).to_owned())).into_iter().chain(title) {
            let (cards, right) = found.entry(origin).or_default();
            *cards += 1;
            *right += i64::from(known.contains(id));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use chrono_tz::Tz;

    use super::*;

    const DAY: i64 = 86_400_000;

    fn london() -> Calendar {
        Calendar::new(4, vec![(DateTime::UNIX_EPOCH, Tz::Europe__London)]).unwrap()
    }

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn noon(text: &str) -> i64 {
        format!("{text}T12:00:00Z").parse::<DateTime<Utc>>().unwrap().timestamp_millis()
    }

    fn card(state: State, interval: i64) -> Card {
        Card { note: 0, deck: 1, state, interval, due: 0, buried: false }
    }

    #[test]
    fn a_card_goes_from_new_to_mature_and_back() {
        let made = noon("2026-11-01");
        let steps = [
            ("2026-11-03", -600),
            ("2026-11-03", 1),
            ("2026-11-04", 30),
            ("2026-12-04", -600),
            ("2026-12-05", 0),
        ];
        let steps: Vec<_> = steps
            .iter()
            .map(|(on, interval)| Step { at: noon(on), card: made, interval: *interval })
            .collect();
        let first = Step { at: noon("2026-11-01"), card: 5, interval: 1 };
        let collection = Collection {
            cards: HashMap::from([(made, card(State::New, 0))]),
            // A card that is gone by now, reviewed before this one.
            steps: std::iter::once(first).chain(steps).collect(),
            ..Collection::default()
        };
        let rows = stages(&london(), &collection, |_| true, day("2026-12-18"));
        let of = |new, learning, young, mature| Stages { new, learning, young, mature };
        let expected = [
            ("2026-11-01", of(1, 0, 0, 0)),
            ("2026-11-03", of(0, 0, 1, 0)),
            ("2026-11-04", of(0, 0, 0, 1)),
            ("2026-12-04", of(0, 1, 0, 0)),
            ("2026-12-05", of(1, 0, 0, 0)),
            ("2026-12-18", of(1, 0, 0, 0)),
        ];
        assert_eq!(rows, expected.map(|(on, stages)| (day(on), stages)).into());
    }

    #[test]
    fn cards_from_before_the_first_review_are_in_the_first_row() {
        // IDs of 1970, as some decks have, and one made after the first review.
        let later = noon("2026-12-10");
        let collection = Collection {
            cards: HashMap::from([
                (7, card(State::New, 0)),
                (8, card(State::Review, 2)),
                (9, card(State::Suspended, 9)),
                (later, card(State::New, 0)),
            ]),
            steps: vec![
                Step { at: noon("2026-12-01"), card: 8, interval: 2 },
                Step { at: noon("2026-12-02"), card: 9, interval: 9 },
            ],
            ..Collection::default()
        };
        let rows = stages(&london(), &collection, |_| true, day("2026-12-18"));
        let first = Stages { new: 1, learning: 0, young: 1, mature: 0 };
        let then = Stages { new: 2, ..first };
        assert_eq!(
            rows,
            BTreeMap::from([
                (day("2026-12-01"), first),
                (day("2026-12-10"), then),
                (day("2026-12-18"), then)
            ])
        );
    }

    #[test]
    fn cards_come_back_on_the_day_anki_says() {
        let of = |due, state, buried| Card { due, buried, ..card(state, 5) };
        let collection = Collection {
            made_on: Some(day("2026-12-08")),
            cards: HashMap::from([
                (1, of(3, State::Review, false)),
                (2, of(10, State::Review, false)),
                (3, of(10, State::Review, true)),
                (4, of(12, State::Learning, false)),
                (5, of(noon("2026-12-18") / 1000, State::Learning, false)),
                (6, of(11, State::Suspended, false)),
                (7, of(11, State::New, false)),
                (8, of(9000, State::Review, false)),
            ]),
            ..Collection::default()
        };
        let expected = [("2026-12-11", 1), ("2026-12-18", 2), ("2026-12-19", 1), ("2026-12-20", 1)];
        assert_eq!(
            due(&london(), &collection, |_| true, day("2026-12-18")),
            expected.map(|(on, cards)| (day(on), cards)).into()
        );
    }

    #[test]
    fn mined_cards_were_made_one_at_a_time() {
        let made = noon("2026-12-10");
        let notes = [made - 400 * DAY, made, made + 5000, made + DAY, made + DAY + 1, made + DAY + 2];
        let cards = notes.iter().enumerate().map(|(i, note)| {
            let state = if i == 2 { State::New } else { State::Review };
            (i as i64, Card { note: *note, ..card(state, 5) })
        });
        let answer = super::super::Answer {
            id: noon("2026-12-01"),
            card: 1,
            rating: 3,
            milliseconds: 1,
            preview: false,
            due: false,
        };
        let collection = Collection {
            cards: cards.collect(),
            notes: notes.iter().map(|note| (*note, None)).collect(),
            answers: vec![answer],
            ..Collection::default()
        };
        let found = mined(&london(), &collection, |_| true, &HashSet::from([1, 4]));
        assert_eq!(
            found,
            BTreeMap::from([(day("2026-12-10"), Mined { cards: 2, known: 1, new: 1, suspended: 0 })])
        );
    }

    #[test]
    fn cards_from_yomine_count_however_fast_they_were_made() {
        let made = noon("2026-12-10");
        // Three from Yomine, one by hand right after them, and two of a deck.
        let notes = [made, made + 300, made + 600, made + 900, made + DAY, made + DAY + 1];
        let cards = notes.iter().map(|note| (*note, Card { note: *note, ..card(State::New, 0) }));
        let collection = Collection {
            cards: cards.collect(),
            notes: notes.iter().map(|note| (*note, None)).collect(),
            in_batches: notes[..3].iter().copied().collect(),
            ..Collection::default()
        };
        let found = mined(&london(), &collection, |_| true, &HashSet::new());
        assert_eq!(
            found,
            BTreeMap::from([(day("2026-12-10"), Mined { cards: 4, known: 0, new: 4, suspended: 0 })])
        );
        assert!(mined_in_batches(" yomine yomine::auto "));
        assert!(!mined_in_batches("yomine::auto yomitan"));
    }

    #[test]
    fn the_title_is_in_the_tag_of_the_app() {
        let of = |kind, name: &str| Some((kind, name.to_owned()));
        assert_eq!(title_in(" GSM Game::千恋＊万花(FullHD) SFW "), of(Kind::Game, "千恋＊万花(FullHD)"));
        assert_eq!(title_in("game::Persona_5_Royal::chapter_2"), of(Kind::Game, "Persona 5 Royal"));
        assert_eq!(title_in("telly telly::fairy_tail Game::Other"), of(Kind::Show, "fairy tail"));
        assert_eq!(title_in("yomitan level::1 Game Game:: Game::_"), None);
    }
}
