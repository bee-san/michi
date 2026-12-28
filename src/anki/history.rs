//! What the review history says about each day: reviews, known cards, and when
//! they sat down with Anki. No database here, only answers in and numbers out.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDate, Utc};

use super::collection::State;
use crate::days::{Calendar, DayFinder};

const HARD: i64 = 2;
const GOOD: i64 = 3;

/// The most time one answer adds to the log. A card that was open for longer
/// was left open: with their settings Anki notes up to two hours for one.
pub const LONGEST_ANSWER: Duration = Duration::minutes(5);

/// A break of this length ends a sitting, as in Tidepool.
pub const BREAK: Duration = Duration::minutes(5);

/// One answer from Anki's review history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    /// Anki's ID, which is when it was given, in Unix milliseconds.
    pub id: i64,
    pub card: i64,
    /// Again 1, Hard 2, Good 3, Easy 4.
    pub rating: i64,
    /// How long the card was open.
    pub milliseconds: i64,
    /// Given in a filtered deck that doesn't reschedule: a look at the card,
    /// and no test of it.
    pub preview: bool,
    /// The card came back after a day or more, so this says whether it was
    /// remembered. Learning steps and second tries of a day don't.
    pub due: bool,
}

impl Answer {
    pub fn at(&self) -> DateTime<Utc> {
        DateTime::from_timestamp_millis(self.id).unwrap_or_default()
    }

    /// The time it adds to the log.
    fn counted(&self) -> Duration {
        Duration::milliseconds(self.milliseconds).min(LONGEST_ANSWER)
    }
}

/// What Anki has for one day.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Day {
    /// Answers given.
    pub reviews: i64,
    /// Different cards answered.
    pub cards: i64,
    /// Time as Anki noted it, with nothing cut off.
    pub seconds: f64,
    /// The same with at most [`LONGEST_ANSWER`] for each answer.
    pub counted_seconds: f64,
    /// Answers that were Good or Easy.
    pub right: i64,
    /// Answers to cards that were due, and those of them that weren't Again.
    pub due: i64,
    pub remembered: i64,
    /// Cards answered for the first time ever.
    pub new_cards: i64,
    /// Cards known at the end of the day.
    pub known_cards: i64,
    /// How many more that is than before the day.
    pub known_net: i64,
}

impl Day {
    /// The share of all answers that were Good or Easy.
    pub fn retention(&self) -> Option<f64> {
        (self.reviews > 0).then_some(self.right as f64 / self.reviews as f64)
    }
}

/// Whether a card is known. `last` is its first rating on the last day it came
/// up, `before` the one on the day it came up before that, if there was one:
/// right on both, or Good or Easy at first sight.
///
/// Only the first try of a day says anything. A card that was missed and then
/// got right on the same day was missed.
pub fn is_known(last: i64, before: Option<i64>) -> bool {
    match before {
        Some(before) => last >= HARD && before >= HARD,
        None => last >= GOOD,
    }
}

/// The first try of a card on the last day it came up.
struct Try {
    day: NaiveDate,
    rating: i64,
}

/// A card became known on a day, or no longer was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub day: NaiveDate,
    pub card: i64,
    pub known: bool,
}

/// What the history comes to.
#[derive(Debug, Default)]
pub struct Worked {
    pub days: BTreeMap<NaiveDate, Day>,
    /// The cards that are known after the last day.
    pub known: HashSet<i64>,
    /// Oldest first, and at most one for each card and day.
    pub changes: Vec<Change>,
}

/// A card was set back to new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reset {
    /// Unix milliseconds.
    pub at: i64,
    pub card: i64,
}

/// The days at the end of which a card is no longer known, whatever its answers
/// say: one that is suspended now on the day of its last answer, since a
/// suspended card can't be answered, and one that was set back to new on that
/// day, until its next answer. For a few the reset isn't in the history, so they
/// end with their last answer too.
///
/// Known cards are only noted on days with an answer. A reset on another day
/// goes to the next one that has, or to the last there is.
fn ends(
    calendar: &Calendar,
    answers: &[Answer],
    resets: &[Reset],
    state: &impl Fn(i64) -> Option<State>,
) -> BTreeMap<NaiveDate, Vec<i64>> {
    let mut finder = DayFinder::new(calendar);
    let mut answered: BTreeSet<NaiveDate> = BTreeSet::new();
    let mut of_card: HashMap<i64, Vec<(i64, NaiveDate)>> = HashMap::new();
    for answer in answers {
        let day = finder.day(answer.at());
        answered.insert(day);
        if !answer.preview {
            of_card.entry(answer.card).or_default().push((answer.id, day));
        }
    }
    let mut ends: BTreeMap<NaiveDate, Vec<i64>> = BTreeMap::new();
    let mut set_back: HashSet<i64> = HashSet::new();
    for reset in resets {
        let Some(given) = of_card.get(&reset.card) else { continue };
        let day = calendar.day_of(DateTime::from_timestamp_millis(reset.at).unwrap_or_default());
        let Some(day) = answered.range(day..).next().or(answered.last()).copied() else { continue };
        let ended = match given.get(given.partition_point(|(at, _)| *at <= reset.at)) {
            Some((_, next)) => *next > day,
            // Without an answer since then, it only is one if it still is new.
            None => state(reset.card) == Some(State::New) && set_back.insert(reset.card),
        };
        if ended {
            ends.entry(day).or_default().push(reset.card);
        }
    }
    for (card, given) in &of_card {
        let over = match state(*card) {
            Some(State::Suspended) => true,
            Some(State::New) => !set_back.contains(card),
            _ => false,
        };
        if let Some((_, day)) = given.last().filter(|_| over) {
            ends.entry(*day).or_default().push(*card);
        }
    }
    ends
}

/// Adds up each day that has an answer. `answers` and `resets` have to be oldest
/// first. `state` is what a card is now, and `None` for one that was deleted:
/// nothing is left of its word, so it is in the known cards of no day.
pub fn days(
    calendar: &Calendar,
    answers: &[Answer],
    resets: &[Reset],
    state: impl Fn(i64) -> Option<State>,
) -> Worked {
    let ends = ends(calendar, answers, resets, &state);
    let mut days: BTreeMap<NaiveDate, Day> = BTreeMap::new();
    let mut finder = DayFinder::new(calendar);
    let mut today = None;
    let mut answered_today: HashSet<i64> = HashSet::new();
    let mut answered_ever: HashSet<i64> = HashSet::new();
    let mut tries: HashMap<i64, Try> = HashMap::new();
    let mut known: HashSet<i64> = HashSet::new();
    let mut changes = Vec::new();
    // The cards of a day that may have changed, and whether they were known before it.
    let mut before_today: BTreeMap<i64, bool> = BTreeMap::new();
    let mut close =
        |date: NaiveDate, day: &mut Day, before: &mut BTreeMap<i64, bool>, known: &mut HashSet<i64>| {
            for card in ends.get(&date).into_iter().flatten() {
                before.entry(*card).or_insert(known.contains(card));
                known.remove(card);
            }
            for (card, was_known) in std::mem::take(before) {
                let is_known = known.contains(&card);
                day.known_net += i64::from(is_known) - i64::from(was_known);
                if is_known != was_known {
                    changes.push(Change { day: date, card, known: is_known });
                }
            }
            day.known_cards = known.len() as i64;
        };
    for answer in answers {
        let date = finder.day(answer.at());
        if let Some(over) = today.replace(date).filter(|over| *over != date) {
            answered_today.clear();
            close(over, days.entry(over).or_default(), &mut before_today, &mut known);
        }
        let day = days.entry(date).or_default();
        day.reviews += 1;
        day.cards += i64::from(answered_today.insert(answer.card));
        day.seconds += answer.milliseconds as f64 / 1000.0;
        day.counted_seconds += answer.counted().as_seconds_f64();
        day.right += i64::from(answer.rating >= GOOD);
        day.due += i64::from(answer.due);
        day.remembered += i64::from(answer.due && answer.rating >= HARD);
        if answer.preview {
            continue;
        }
        day.new_cards += i64::from(answered_ever.insert(answer.card));
        if state(answer.card).is_none() {
            continue;
        }
        let old = tries.get(&answer.card);
        if old.is_some_and(|old| old.day == date) {
            continue;
        }
        let before = old.map(|old| old.rating);
        before_today.entry(answer.card).or_insert(known.contains(&answer.card));
        if is_known(answer.rating, before) {
            known.insert(answer.card);
        } else {
            known.remove(&answer.card);
        }
        tries.insert(answer.card, Try { day: date, rating: answer.rating });
    }
    if let Some(over) = today {
        close(over, days.entry(over).or_default(), &mut before_today, &mut known);
    }
    Worked { days, known, changes }
}

/// A stretch of reviews without a long break.
#[derive(Debug, Clone, PartialEq)]
pub struct Sitting {
    /// When the first card was shown.
    pub start: DateTime<Utc>,
    /// When the last one was answered.
    pub end: DateTime<Utc>,
    /// Time spent answering, without the breaks.
    pub seconds: f64,
    /// Anki's IDs, oldest first. Never empty.
    pub reviews: Vec<i64>,
    /// Different cards.
    pub cards: usize,
}

/// Groups answers into sittings. `answers` have to be oldest first.
pub fn sittings(answers: &[Answer]) -> Vec<Sitting> {
    answers
        .chunk_by(|before, after| after.at() - after.counted() - before.at() < BREAK)
        .map(|group| {
            let start = group[0].at() - group[0].counted();
            let end = group[group.len() - 1].at();
            let counted = group.iter().map(|answer| answer.counted()).sum::<Duration>();
            Sitting {
                start,
                end,
                // Two devices at once don't make more time than there was.
                seconds: counted.min(end - start).num_milliseconds() as f64 / 1000.0,
                reviews: group.iter().map(|answer| answer.id).collect(),
                cards: group.iter().map(|answer| answer.card).collect::<HashSet<_>>().len(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono_tz::Tz;

    use super::*;

    fn at(text: &str) -> i64 {
        text.parse::<DateTime<Utc>>().unwrap().timestamp_millis()
    }

    fn answer(time: &str, card: i64, rating: i64, seconds: i64) -> Answer {
        Answer { id: at(time), card, rating, milliseconds: seconds * 1000, preview: false, due: false }
    }

    fn london() -> Calendar {
        Calendar::new(4, vec![(DateTime::UNIX_EPOCH, Tz::Europe__London)]).unwrap()
    }

    /// Whether a card is known at the end of each day it came up, from its
    /// first ratings on those days.
    fn known_after(ratings: &[i64]) -> Vec<bool> {
        let answers: Vec<_> = (10..)
            .zip(ratings)
            .map(|(day, rating)| answer(&format!("2026-11-{day}T12:00:00Z"), 1, *rating, 5))
            .collect();
        days(&london(), &answers, &[], |_| Some(State::Review))
            .days
            .values()
            .map(|day| day.known_cards == 1)
            .collect()
    }

    #[test]
    fn a_card_is_known_when_the_first_tries_of_its_last_two_days_were_right() {
        assert!(is_known(2, Some(2)) && is_known(4, Some(3)));
        assert!(!is_known(1, Some(4)) && !is_known(4, Some(1)));
        // On one day only, Hard isn't enough.
        assert!(is_known(3, None) && is_known(4, None));
        assert!(!is_known(2, None) && !is_known(1, None));

        assert_eq!(known_after(&[3, 3, 1, 3, 3]), [true, true, false, false, true]);
        assert_eq!(known_after(&[2, 2, 2]), [false, true, true]);
        assert_eq!(known_after(&[1, 3, 2]), [false, false, true]);
    }

    #[test]
    fn a_card_missed_and_then_got_right_the_same_day_was_missed() {
        let answers = [
            answer("2026-11-10T12:00:00Z", 1, 1, 5),
            answer("2026-11-10T12:05:00Z", 1, 3, 5),
            // The other way round it was right.
            answer("2026-11-10T12:06:00Z", 2, 3, 5),
            answer("2026-11-10T12:07:00Z", 2, 1, 5),
        ];
        let days = days(&london(), &answers, &[], |_| Some(State::Review)).days;
        assert_eq!(days.values().map(|day| day.known_cards).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn suspended_cards_and_previews_make_no_known_cards() {
        let mut answers = [answer("2026-11-10T12:00:00Z", 1, 3, 5), answer("2026-11-10T12:01:00Z", 2, 3, 5)];
        let totals = |answers: &[Answer]| {
            let state = |card| Some(if card == 2 { State::Suspended } else { State::Review });
            let days = days(&london(), answers, &[], state).days;
            let day = days.values().next().unwrap();
            (day.reviews, day.new_cards, day.known_cards)
        };
        assert_eq!(totals(&answers), (2, 2, 1));
        answers[0].preview = true;
        assert_eq!(totals(&answers), (2, 1, 0));
    }

    #[test]
    fn a_card_is_known_until_it_is_suspended_or_set_back() {
        let on = |day: u32, card| answer(&format!("2026-11-{day}T12:00:00Z"), card, 3, 5);
        let reset = |day: u32, card| Reset { at: at(&format!("2026-11-{day}T18:00:00Z")), card };
        // On five days in a row, always right. Card 9 has something on each.
        let mut answers: Vec<_> = (10..15).flat_map(|day| [on(day, 9), on(day, 1)]).collect();
        let known = |answers: &[Answer], resets: &[Reset], now: Option<State>| {
            let state = |card| if card == 1 { now } else { Some(State::Review) };
            let worked = days(&london(), answers, resets, state);
            let last = worked.days.values().last().map_or(0, |day| day.known_cards);
            assert_eq!(last, worked.known.len() as i64);
            let net: i64 = worked.days.values().map(|day| day.known_net).sum();
            assert_eq!(last, net);
            worked.days.values().map(|day| day.known_cards - 1).collect::<Vec<_>>()
        };
        assert_eq!(known(&answers, &[], Some(State::Review)), [1, 1, 1, 1, 1]);
        assert_eq!(known(&answers, &[], None), [0, 0, 0, 0, 0]);
        // Set back on the 12th, and right again on the 13th.
        assert_eq!(known(&answers, &[reset(12, 1)], Some(State::Review)), [1, 1, 0, 1, 1]);
        // Set back on the 14th, after the last answer.
        assert_eq!(known(&answers, &[reset(14, 1)], Some(State::New)), [1, 1, 1, 1, 0]);
        // It is in use, so whatever that was, it is no new card.
        assert_eq!(known(&answers, &[reset(14, 1)], Some(State::Review)), [1, 1, 1, 1, 1]);

        answers.retain(|answer| answer.card == 9 || answer.id < at("2026-11-12T00:00:00Z"));
        // Its last answer was on the 11th.
        assert_eq!(known(&answers, &[], Some(State::Suspended)), [1, 0, 0, 0, 0]);
        assert_eq!(known(&answers, &[], Some(State::New)), [1, 0, 0, 0, 0]);
        assert_eq!(known(&answers, &[reset(13, 1)], Some(State::New)), [1, 1, 1, 0, 0]);
        // Suspended, and set back too: not since the last answer.
        assert_eq!(known(&answers, &[reset(13, 1)], Some(State::Suspended)), [1, 0, 0, 0, 0]);
        // Nothing was answered on the 20th or later, so the last day has it.
        assert_eq!(known(&answers, &[reset(20, 1)], Some(State::New)), [1, 1, 1, 1, 0]);
        // Nor on the 12th, so the next day has it.
        answers.retain(|answer| {
            at("2026-11-12T00:00:00Z") > answer.id || answer.id > at("2026-11-13T00:00:00Z")
        });
        assert_eq!(known(&answers, &[reset(12, 1)], Some(State::New)), [1, 1, 0, 0]);
    }

    #[test]
    fn a_card_changes_once_a_day_at_most() {
        let answers = [answer("2026-11-10T12:00:00Z", 1, 3, 5), answer("2026-11-11T12:00:00Z", 1, 3, 5)];
        let first = &answers[..1];
        // Known in the morning and suspended in the evening is no change.
        let worked = days(&london(), first, &[], |_| Some(State::Suspended));
        assert!(worked.changes.is_empty() && worked.known.is_empty());
        let worked = days(&london(), &answers, &[], |_| Some(State::Suspended));
        let changes: Vec<_> =
            worked.changes.iter().map(|change| (change.day.to_string(), change.known)).collect();
        assert_eq!(changes, [("2026-11-10".to_owned(), true), ("2026-11-11".to_owned(), false)]);
    }

    #[test]
    fn a_break_of_five_minutes_ends_a_sitting() {
        let found = sittings(&[
            answer("2026-11-10T12:00:10Z", 1, 3, 10),
            // Shown 4 min 59 s after the last answer, and the next one 5 min.
            answer("2026-11-10T12:05:15Z", 2, 3, 6),
            answer("2026-11-10T12:10:25Z", 1, 3, 10),
        ]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].start.timestamp_millis(), at("2026-11-10T12:00:00Z"));
        assert_eq!(found[0].end.timestamp_millis(), at("2026-11-10T12:05:15Z"));
        assert_eq!(found[0].reviews, [at("2026-11-10T12:00:10Z"), at("2026-11-10T12:05:15Z")]);
        assert_eq!((found[0].seconds, found[0].cards), (16.0, 2));
        assert_eq!((found[1].seconds, found[1].cards), (10.0, 1));
    }

    #[test]
    fn a_card_left_open_counts_for_five_minutes_and_the_rest_is_a_break() {
        let answers = [answer("2026-11-10T12:00:10Z", 1, 3, 10), answer("2026-11-10T14:00:10Z", 2, 3, 7200)];
        let found = sittings(&answers);
        assert_eq!(found.iter().map(|sitting| sitting.seconds).collect::<Vec<_>>(), [10.0, 300.0]);
        assert_eq!(found[1].start.timestamp_millis(), at("2026-11-10T13:55:10Z"));
        // The day still has what Anki says.
        assert_eq!(
            days(&london(), &answers, &[], |_| Some(State::Review)).days.values().next().unwrap().seconds,
            7210.0
        );
    }

    #[test]
    fn two_devices_at_once_make_no_extra_time() {
        let found =
            sittings(&[answer("2026-11-10T12:01:00Z", 1, 3, 60), answer("2026-11-10T12:01:10Z", 2, 3, 60)]);
        assert_eq!((found.len(), found[0].seconds), (1, 70.0));
    }

    #[test]
    fn no_reviews_make_no_days_and_no_sittings() {
        assert!(days(&london(), &[], &[], |_| Some(State::Review)).days.is_empty());
        assert!(sittings(&[]).is_empty());
    }

    #[test]
    fn only_cards_that_were_due_say_what_was_remembered() {
        let due = |time, rating| Answer { due: true, ..answer(time, 1, rating, 400) };
        let answers = [
            due("2026-11-10T12:00:00Z", 1),
            answer("2026-11-10T13:00:00Z", 1, 3, 5),
            due("2026-11-10T14:00:00Z", 2),
            due("2026-11-10T15:00:00Z", 4),
        ];
        let Worked { days, known, .. } = days(&london(), &answers, &[], |_| Some(State::Review));
        let day = days.values().next().unwrap();
        assert_eq!((day.due, day.remembered), (3, 2));
        assert_eq!((day.seconds, day.counted_seconds), (1205.0, 905.0));
        assert!(known.is_empty());
    }
}
