//! The rules in docs/GOALS.md, on made-up logs and without a database.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use michi::days::Calendar;
use michi::goals::Goal;
use michi::heading::next_numbers;
use michi::milestones;
use michi::model::{Entry, GoalKind, Hidden, PlanKind, Source, new_id};
use michi::plans::{Plan, Standing, State, Today, standing};
use michi::progress::{Pace, pace, progress};
use michi::totals::{Facts, Log};

use GoalKind::{DailyCards, DailyCharacters, DailyMinutes, WeeklyDays, WeeklyMinutes};

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

struct Made(Facts);

impl Made {
    fn new() -> Self {
        let london = vec![(DateTime::UNIX_EPOCH, chrono_tz::Tz::Europe__London)];
        Self(Facts {
            calendar: Calendar::new(4, london).unwrap(),
            goals: vec![],
            entries: vec![],
            day_chars: vec![],
            cards: vec![],
            rest: Default::default(),
        })
    }

    fn goal(self, kind: GoalKind, target: i64, from: &str) -> Self {
        self.goal_until(kind, target, from, None)
    }

    fn goal_until(mut self, kind: GoalKind, target: i64, from: &str, to: Option<&str>) -> Self {
        self.0.goals.push(Goal {
            id: new_id(),
            kind,
            activity_id: None,
            target,
            effective_from: day(from),
            effective_to: to.map(day),
        });
        self
    }

    fn time(mut self, start: &str, minutes: i64) -> Self {
        let start = at(start);
        self.0.entries.push(Entry {
            id: new_id(),
            activity_id: "reading".into(),
            title: String::new(),
            start_at: start,
            end_at: Some(start + Duration::minutes(minutes)),
            utc_offset_min: self.0.calendar.offset_at(start),
            seconds: Some(minutes as f64 * 60.0),
            chars: 0,
            lines: 0,
            cards_mined: 0,
            source: Source::Added,
            via: None,
            device_id: None,
            detail: None,
            edited: false,
            hidden: Hidden::No,
            source_key: None,
            updated_at: start,
        });
        self
    }

    /// The same time at 10:00 UTC on each day, both ends included.
    fn every_day(mut self, from: &str, to: &str, minutes: i64) -> Self {
        for date in day(from).iter_days().take_while(|date| *date <= day(to)) {
            self = self.time(&format!("{date}T10:00:00Z"), minutes);
        }
        self
    }

    fn rest(mut self, dates: &[&str]) -> Self {
        self.0.rest.extend(dates.iter().map(|date| day(date)));
        self
    }

    fn cards(mut self, date: &str, cards: i64) -> Self {
        self.0.cards.push((day(date), cards));
        self
    }

    fn characters(mut self, date: &str, characters: i64) -> Self {
        self.0.day_chars.push((day(date), "tidepool".into(), characters));
        self
    }

    fn log(&self, now: &str) -> Log {
        Log::new(self.0.clone(), at(now))
    }
}

/// Days, whether today is one of them, and the longest.
fn streak(log: &Log) -> (i64, bool, i64) {
    let streak = log.streak();
    (streak.days, streak.includes_today, streak.longest)
}

/// Every milestone: its key, and when it was reached.
fn reached(log: &Log) -> Vec<(String, String)> {
    let mut found: Vec<_> = milestones::reached(log)
        .iter()
        .map(|found| (found.key.clone(), found.moment(log).format("%m-%d %H:%M").to_string()))
        .collect();
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

fn when(log: &Log, key: &str) -> Option<String> {
    reached(log).into_iter().find(|found| found.0 == key).map(|found| found.1)
}

fn pace_of(log: &Log) -> Option<(&'static str, String)> {
    pace(log).map(|Pace { kind, text }| (kind, text))
}

#[test]
fn an_empty_log_gives_zeros() {
    let log = Made::new().log("2026-12-18T20:00:00Z");
    assert_eq!(streak(&log), (0, false, 0));
    assert_eq!((log.best_week(), log.best_week_before(day("2026-12-14"))), (None, None));
    assert_eq!((reached(&log), pace(&log)), (vec![], None));
    let cards = progress(&log, DailyCards, None, 60);
    assert_eq!(
        (cards.done, cards.left, cards.reached, cards.text.as_str()),
        (0, 60, false, "60 cards to go.")
    );
}

#[test]
fn a_streak_with_today_reached_not_yet_reached_and_yesterday_missed() {
    let made = Made::new().goal(DailyMinutes, 60, "2026-12-01").every_day("2026-12-10", "2026-12-17", 60);
    // Nothing yet today: the streak goes on.
    assert_eq!(streak(&made.log("2026-12-18T20:00:00Z")), (8, false, 8));
    // A minute short is the same.
    let short = made.time("2026-12-18T12:00:00Z", 59);
    assert_eq!(streak(&short.log("2026-12-18T20:00:00Z")), (8, false, 8));
    let done = short.time("2026-12-18T15:00:00Z", 1);
    assert_eq!(streak(&done.log("2026-12-18T20:00:00Z")), (9, true, 9));
    // The 19th had nothing, so on the 20th it is over. The longest stays.
    assert_eq!(streak(&done.log("2026-12-19T20:00:00Z")), (9, false, 9));
    assert_eq!(streak(&done.log("2026-12-20T20:00:00Z")), (0, false, 9));
    let back = done.time("2026-12-20T10:00:00Z", 60);
    assert_eq!(streak(&back.log("2026-12-20T20:00:00Z")), (1, true, 9));
}

#[test]
fn the_streak_changes_days_at_four() {
    let made = Made::new()
        .goal(DailyMinutes, 60, "2026-12-01")
        .time("2026-12-16T20:00:00Z", 60)
        // Late on the 17th, by the clock already the 18th.
        .time("2026-12-18T02:00:00Z", 60);
    assert_eq!(streak(&made.log("2026-12-18T03:59:59Z")), (2, true, 2));
    assert_eq!(streak(&made.log("2026-12-18T04:00:00Z")), (2, false, 2));
    assert_eq!(streak(&made.log("2026-12-19T03:59:59Z")), (2, false, 2));
    assert_eq!(streak(&made.log("2026-12-19T04:00:00Z")), (0, false, 2));
    // Half before four and half after is an hour on neither day.
    let split = Made::new().goal(DailyMinutes, 60, "2026-12-01").time("2026-12-18T03:30:00Z", 60);
    assert_eq!(streak(&split.log("2026-12-18T20:00:00Z")), (0, false, 0));
}

#[test]
fn the_weeks_the_clocks_change() {
    // Forward on Sunday 29 March at 01:00 UTC: Saturday ends at 03:00 UTC.
    let spring = Made::new()
        .goal(DailyMinutes, 60, "2026-03-01")
        .every_day("2026-03-16", "2026-03-27", 60)
        .time("2026-03-28T20:00:00Z", 30)
        .time("2026-03-29T02:30:00Z", 60)
        .time("2026-03-29T08:00:00Z", 30);
    let log = spring.log("2026-03-29T09:00:00Z");
    assert_eq!(log.day(day("2026-03-28")).seconds, 3600);
    assert_eq!(log.day(day("2026-03-29")).seconds, 3600);
    assert_eq!(streak(&log), (14, true, 14));
    // Two weeks of seven hours. The first one's Sunday started an hour later,
    // so six hours into it, it was 10:00 UTC and its hour hadn't begun.
    assert_eq!(log.sum(day("2026-03-23"), day("2026-03-29")).seconds, 7 * 3600);
    let last = log.seconds_at_same_point(day("2026-03-16"), day("2026-03-22"), day("2026-03-23"));
    assert_eq!(last, 6 * 3600);
    // The next week starts at 03:00 UTC on Monday.
    assert_eq!(spring.log("2026-03-30T02:59:59Z").today, day("2026-03-29"));
    assert_eq!(spring.log("2026-03-30T03:00:00Z").today, day("2026-03-30"));

    // Back on Sunday 25 October at 01:00 UTC: Saturday has 25 hours.
    let autumn = Made::new()
        .goal(DailyMinutes, 60, "2026-10-01")
        .every_day("2026-10-19", "2026-10-23", 60)
        .time("2026-10-25T00:30:00Z", 60)
        .time("2026-10-25T04:00:00Z", 60);
    let log = autumn.log("2026-10-25T20:00:00Z");
    assert_eq!(log.day(day("2026-10-24")).seconds, 3600);
    assert_eq!((streak(&log), log.best_week()), ((7, true, 7), Some((day("2026-10-19"), 7 * 3600))));
}

#[test]
fn a_week_starts_on_monday_at_four() {
    let made = Made::new()
        .goal(WeeklyMinutes, 120, "2026-12-01")
        // Sunday evening, Monday at 03:00, which still is Sunday, and Monday at 04:00.
        .time("2026-12-20T20:00:00Z", 60)
        .time("2026-12-21T03:00:00Z", 60)
        .time("2026-12-21T04:00:00Z", 30);
    let done = |now| progress(&made.log(now), WeeklyMinutes, None, 120).done;
    assert_eq!((done("2026-12-21T03:59:59Z"), done("2026-12-21T05:00:00Z")), (120, 30));
    assert_eq!(made.log("2026-12-21T05:00:00Z").best_week(), Some((day("2026-12-14"), 7200)));
}

#[test]
fn a_goal_changed_in_the_middle_of_a_week() {
    // An hour until Wednesday, two hours from Thursday on.
    let made = Made::new()
        .goal_until(DailyMinutes, 60, "2026-12-01", Some("2026-12-17"))
        .goal(DailyMinutes, 120, "2026-12-17")
        .goal(WeeklyDays, 4, "2026-12-01")
        .every_day("2026-12-14", "2026-12-16", 60)
        .time("2026-12-17T10:00:00Z", 60);
    let log = made.log("2026-12-17T20:00:00Z");
    assert_eq!(streak(&log), (3, false, 3));
    let days = progress(&log, WeeklyDays, None, 4);
    assert_eq!((days.done, days.left, days.text.as_str()), (3, 1, "1 day to go."));
    let more = made.time("2026-12-17T12:00:00Z", 60);
    let log = more.log("2026-12-17T20:00:00Z");
    assert_eq!((streak(&log), progress(&log, WeeklyDays, None, 4).reached), ((4, true, 4), true));
    // The fourth day got there with its second hour.
    assert_eq!(when(&log, "week_at_goal").as_deref(), Some("12-17 13:00"));

    // A higher goal for the week doesn't take back that it was reached before.
    let raised = Made::new()
        .goal_until(WeeklyMinutes, 120, "2026-12-01", Some("2026-12-16"))
        .goal(WeeklyMinutes, 600, "2026-12-16")
        .every_day("2026-12-14", "2026-12-16", 60);
    let log = raised.log("2026-12-16T20:00:00Z");
    assert!(!progress(&log, WeeklyMinutes, None, 600).reached);
    assert_eq!(when(&log, "week_at_goal").as_deref(), Some("12-15 11:00"));
}

#[test]
fn what_is_left_and_a_way_to_get_there() {
    // Friday evening with 12 h 29 min.
    let made = Made::new()
        .goal(DailyMinutes, 120, "2026-12-01")
        .every_day("2026-12-14", "2026-12-17", 155)
        .time("2026-12-18T10:00:00Z", 129);
    let week = |made: &Made, now, target| {
        let found = progress(&made.log(now), WeeklyMinutes, None, target);
        (found.left, found.a_day, found.text)
    };
    assert_eq!(
        week(&made, "2026-12-18T20:00:00Z", 960),
        (211, Some(106), "3 h 31 min to go. 1 h 46 min a day gets there by Sunday.".into())
    );
    // On Saturday morning today is still to come, so there are two days as well.
    assert_eq!(week(&made, "2026-12-19T09:00:00Z", 960).1, Some(106));
    // On the last day there is nothing to divide.
    assert_eq!(week(&made, "2026-12-20T09:00:00Z", 960), (211, None, "3 h 31 min to go.".into()));
    // Once it can't be reached, it says only what there is.
    assert_eq!(week(&made, "2026-12-21T02:00:00Z", 960).2, "12 h 29 min this week.");
    assert_eq!(week(&made, "2026-12-18T20:00:00Z", 749), (0, None, "Goal reached.".into()));

    let log = made.log("2026-12-19T09:00:00Z");
    assert_eq!(progress(&log, DailyMinutes, None, 120).text, "2 h to go.");
    assert_eq!(progress(&log, DailyCharacters, None, 5000).text, "5,000 characters to go.");
    assert_eq!(progress(&log, WeeklyDays, None, 7).text, "2 days to go.");
    let late = made.log("2026-12-20T03:30:00Z");
    assert_eq!(progress(&late, DailyMinutes, None, 120).text, "0 min today.");
    let sunday = made.log("2026-12-20T20:00:00Z");
    assert_eq!(progress(&sunday, WeeklyDays, None, 7).text, "5 days at goal this week.");
    // Seconds are rounded so that “0 min to go” never stands for a goal that
    // isn't reached.
    let mut almost = Made::new().time("2026-12-18T10:00:00Z", 60);
    almost.0.entries[0].seconds = Some(3599.0);
    let found = progress(&almost.log("2026-12-18T20:00:00Z"), DailyMinutes, None, 60);
    assert_eq!((found.done, found.left, found.reached), (59, 1, false));
}

#[test]
fn pace_is_good_news_or_neutral() {
    // Weeks of 14, 7 and 3.5 hours, and then this one.
    let made = Made::new()
        .every_day("2026-11-23", "2026-11-29", 120)
        .every_day("2026-11-30", "2026-12-06", 60)
        .every_day("2026-12-07", "2026-12-13", 30);
    let on_wednesday = |minutes: i64| {
        let made = Made(made.0.clone()).time("2026-12-16T08:00:00Z", minutes);
        pace_of(&made.log("2026-12-16T20:00:00Z")).unwrap()
    };
    assert_eq!(on_wednesday(20), ("last_week", "Last week had 1 h 30 min at this point.".into()));
    assert_eq!(on_wednesday(90), ("level", "Level with this point last week.".into()));
    assert_eq!(on_wednesday(100), ("ahead", "10 min ahead of this point last week.".into()));
    assert_eq!(
        on_wednesday(400),
        ("on_pace", "On pace for your best week: 40 min ahead of it at this point.".into())
    );
    // 14 hours and a minute.
    let best = Made(made.0.clone()).time("2026-12-15T10:00:00Z", 600).time("2026-12-16T08:00:00Z", 241);
    assert_eq!(pace_of(&best.log("2026-12-16T20:00:00Z")).unwrap().0, "best_week");

    // One good Monday isn't a pace yet.
    let monday = Made(made.0.clone()).time("2026-12-14T08:00:00Z", 300);
    assert_eq!(pace_of(&monday.log("2026-12-14T20:00:00Z")).unwrap().0, "ahead");
    // Nothing last week and nothing this week.
    assert_eq!(pace_of(&made.log("2026-12-30T20:00:00Z")), None);
}

#[test]
fn milestones_are_dated_to_when_they_happened() {
    let made = Made::new()
        .goal(DailyMinutes, 60, "2026-12-08")
        .goal(WeeklyMinutes, 600, "2026-12-08")
        // Before there was a goal, a minute was enough.
        .time("2026-12-07T10:00:00Z", 5)
        .every_day("2026-12-08", "2026-12-18", 90);
    let log = made.log("2026-12-18T20:00:00Z");
    assert_eq!(
        reached(&log),
        [
            ("day_at_goal", "12-08 11:00"),
            ("streak:3", "12-09 11:00"),
            ("streak:7", "12-13 11:00"),
            // 5 + 6 × 90 minutes on Sunday are 545, so not that week. On the
            // Monday after it there are 10 hours in all, after 55 minutes.
            ("hours:10", "12-14 10:55"),
        ]
        .map(|(key, at)| (key.to_owned(), at.to_owned()))
    );
}

#[test]
fn a_milestone_at_the_very_end_of_a_day_belongs_to_it() {
    let made = Made::new()
        .goal(DailyMinutes, 60, "2026-12-01")
        .time("2026-12-18T03:00:00Z", 90)
        .cards("2026-12-17", 1000);
    let log = made.log("2026-12-18T20:00:00Z");
    for key in ["day_at_goal", "cards:1000"] {
        assert_eq!(when(&log, key).as_deref(), Some("12-18 03:59"), "{key}");
    }
}

#[test]
fn cards_and_characters_have_milestones_too() {
    let made = Made::new()
        .cards("2026-12-15", 999)
        .cards("2026-12-16", 1)
        .cards("2026-12-18", 9_000)
        .characters("2026-12-17", 600_000)
        .time("2026-12-16T20:00:00Z", 25);
    let log = made.log("2026-12-18T20:00:00Z");
    // Only the day is known: the end of its last entry, or of the day, or now.
    assert_eq!(when(&log, "cards:1000").as_deref(), Some("12-16 20:25"));
    assert_eq!(when(&log, "cards:5000").as_deref(), Some("12-18 20:00"));
    assert_eq!(when(&log, "cards:10000").as_deref(), Some("12-18 20:00"));
    assert_eq!(when(&log, "characters:100000").as_deref(), Some("12-18 03:59"));
    assert_eq!(when(&log, "characters:500000").as_deref(), Some("12-18 03:59"));
    assert_eq!((when(&log, "cards:25000"), when(&log, "characters:1000000")), (None, None));
}

#[test]
fn only_the_best_week_of_a_long_history_is_a_milestone() {
    // Every week is better than the one before, and the last one isn't over.
    let made = Made::new()
        .time("2026-11-22T10:00:00Z", 300)
        .every_day("2026-11-23", "2026-11-29", 10)
        .every_day("2026-11-30", "2026-12-06", 60)
        .every_day("2026-12-07", "2026-12-10", 120);
    let best = |now: &str| {
        let log = made.log(now);
        reached(&log).into_iter().filter(|found| found.0.starts_with("best_week")).collect::<Vec<_>>()
    };
    // 7 hours were passed on Thursday, a second into its second hour.
    assert_eq!(best("2026-12-10T20:00:00Z"), [("best_week:2026-12-07".into(), "12-10 11:00".into())]);

    // The first whole week has nothing to beat but a Sunday.
    let first = Made::new().time("2026-12-06T10:00:00Z", 10).every_day("2026-12-07", "2026-12-08", 60);
    assert_eq!(first.log("2026-12-08T20:00:00Z").best_week_before(day("2026-12-07")), None);
    assert_eq!(reached(&first.log("2026-12-08T20:00:00Z")), [("streak:3".into(), "12-08 10:01".into())]);
}

#[test]
fn a_rest_day_neither_ends_a_streak_nor_adds_to_it() {
    let made = Made::new()
        .goal(DailyMinutes, 60, "2026-12-01")
        .every_day("2026-12-10", "2026-12-14", 60)
        // Ten minutes on the first, nothing on the second.
        .time("2026-12-15T10:00:00Z", 10)
        .every_day("2026-12-17", "2026-12-17", 60);
    assert_eq!(streak(&made.log("2026-12-17T20:00:00Z")), (1, true, 5));
    let rested = made.rest(&["2026-12-15", "2026-12-16"]);
    let log = rested.log("2026-12-17T20:00:00Z");
    assert_eq!(streak(&log), (6, true, 6));
    // Six of six days at goal: a rest day isn't a day below its goal.
    let days = log.goal_days(day("2026-12-10"), day("2026-12-17"));
    assert_eq!((days.reached, days.set), (6, 6));
    // The page and the milestones count the same streak.
    assert_eq!(
        when(&rested.time("2026-12-18T10:00:00Z", 60).log("2026-12-18T20:00:00Z"), "streak:7").as_deref(),
        Some("12-18 11:00")
    );

    // One that reached the goal all the same counts like any other.
    let busy = Made::new().goal(DailyMinutes, 60, "2026-12-01").every_day("2026-12-14", "2026-12-16", 60);
    let busy = busy.rest(&["2026-12-15", "2026-12-17"]);
    assert_eq!(streak(&busy.log("2026-12-16T20:00:00Z")), (3, true, 3));
    // A rest day today doesn't wait for anything, and tomorrow it still holds.
    assert_eq!(streak(&busy.log("2026-12-17T20:00:00Z")), (3, false, 3));
    assert_eq!(streak(&busy.log("2026-12-18T20:00:00Z")), (3, false, 3));
    assert_eq!(streak(&busy.log("2026-12-19T20:00:00Z")), (0, false, 3));
    // Rest days alone make no streak.
    assert_eq!(
        streak(&Made::new().rest(&["2026-12-16", "2026-12-17"]).log("2026-12-18T20:00:00Z")),
        (0, false, 0)
    );
}

#[test]
fn a_week_spreads_what_is_left_over_the_days_that_arent_for_rest() {
    let made = Made::new().goal(WeeklyMinutes, 600, "2026-12-01").time("2026-12-16T10:00:00Z", 60);
    let a_day = |made: &Made| progress(&made.log("2026-12-16T20:00:00Z"), WeeklyMinutes, None, 600).a_day;
    // Wednesday to Sunday.
    assert_eq!(a_day(&made), Some(108));
    let rested = made.rest(&["2026-12-16", "2026-12-19", "2026-12-20"]);
    assert_eq!(a_day(&rested), Some(270));
}

/// From Berlin, where a day starts at 02:00 UTC in summer, to Singapore, where
/// it starts at 20:00 UTC. There it is 06:00 on the 11th when they land.
fn moved() -> Made {
    let mut made = Made::new().goal(DailyMinutes, 60, "2026-06-01").every_day("2026-06-06", "2026-06-09", 60);
    let zones = vec![
        (DateTime::UNIX_EPOCH, chrono_tz::Tz::Europe__Berlin),
        (at("2026-06-10T22:00:00Z"), chrono_tz::Tz::Asia__Singapore),
    ];
    made.0.calendar = Calendar::new(4, zones).unwrap();
    made
}

#[test]
fn a_move_to_the_east_makes_two_days_shorter_and_breaks_nothing() {
    let made = moved();
    let calendar = &made.0.calendar;
    let hours = |text: &str| {
        let start = calendar.day_start(day(text));
        (calendar.day_start(day(text) + chrono::Days::new(1)) - start).num_minutes() as f64 / 60.0
    };
    // The 10th ends with the move, and the 11th at 04:00 in Singapore.
    assert_eq!(["2026-06-09", "2026-06-10", "2026-06-11", "2026-06-12"].map(hours), [24.0, 20.0, 22.0, 24.0]);

    // An hour before the move is enough for the 10th, and one after it for the 11th.
    let studied = moved().time("2026-06-10T14:00:00Z", 60).time("2026-06-11T08:00:00Z", 60);
    assert_eq!(streak(&studied.log("2026-06-11T19:59:00Z")), (6, true, 6));
    // 04:00 in Singapore starts the 12th.
    let log = studied.log("2026-06-11T20:00:00Z");
    assert_eq!((log.today, streak(&log)), (day("2026-06-12"), (6, false, 6)));

    // Without any, two rest days keep it.
    let slept = moved().time("2026-06-12T03:00:00Z", 60);
    assert_eq!(streak(&slept.log("2026-06-12T10:00:00Z")), (1, true, 4));
    let slept = slept.rest(&["2026-06-10", "2026-06-11"]);
    assert_eq!(streak(&slept.log("2026-06-12T10:00:00Z")), (5, true, 5));

    // The way back: a day of 30 hours is still one day.
    let mut back = Made::new().goal(DailyMinutes, 60, "2026-08-01").every_day("2026-08-04", "2026-08-06", 60);
    let zones = vec![
        (DateTime::UNIX_EPOCH, chrono_tz::Tz::Asia__Singapore),
        (at("2026-08-06T15:00:00Z"), chrono_tz::Tz::Europe__Berlin),
    ];
    back.0.calendar = Calendar::new(4, zones).unwrap();
    let start = back.0.calendar.day_start(day("2026-08-06"));
    assert_eq!((back.0.calendar.day_start(day("2026-08-07")) - start).num_hours(), 30);
    assert_eq!(streak(&back.log("2026-08-07T01:59:00Z")), (3, true, 3));
}

#[test]
fn no_day_is_counted_twice_for_a_plan_when_one_is_shorter() {
    let made = moved().time("2026-06-10T14:00:00Z", 60).time("2026-06-11T08:00:00Z", 60);
    let plan = plan(PlanKind::Minutes, 1200, "2026-06-06", "2026-06-14");
    let found = standing(&plan, &made.log("2026-06-11T12:00:00Z"), None, None, 0);
    assert_eq!((found.done, found.days_left, found.a_day), (360, 4, Some(225)));
    assert_eq!(found.today, Some(Today { done: 60, left: 165 }));
}

fn plan(kind: PlanKind, target: i64, from: &str, to: &str) -> Plan {
    Plan {
        id: new_id(),
        kind,
        target: Some(target),
        activity_id: None,
        title: None,
        from: day(from),
        to: day(to),
        unit: None,
        length: None,
        reached_on: None,
    }
}

fn stands(plan: &Plan, made: &Made, now: &str) -> Standing {
    standing(plan, &made.log(now), None, None, 0)
}

#[test]
fn a_plan_says_what_each_day_needs_and_works_it_out_again_after_days_off() {
    let plan = plan(PlanKind::Characters, 100_000, "2026-12-11", "2026-12-20");
    let made = Made::new().characters("2026-12-10", 50_000);
    let start = stands(&plan, &made, "2026-12-11T10:00:00Z");
    // What was read before its first day doesn't count.
    assert_eq!((start.state, start.done, start.a_day, start.days_left), (State::Open, 0, Some(10_000), 10));
    assert_eq!(start.text, "10,000 characters a day gets there by 20 December.");

    // It stays the same all day, and says how far today is.
    let made = made.characters("2026-12-11", 4_000);
    let later = stands(&plan, &made, "2026-12-11T22:00:00Z");
    assert_eq!((later.done, later.left, later.a_day), (4_000, Some(96_000), Some(10_000)));
    assert_eq!(later.today, Some(Today { done: 4_000, left: 6_000 }));

    // Three days off: another number, and not a word about them.
    let after = stands(&plan, &made, "2026-12-15T10:00:00Z");
    assert_eq!((after.a_day, after.days_left), (Some(16_000), 6));
    assert_eq!(after.text, "16,000 characters a day gets there by 20 December.");

    // Rest days that are still to come do no work.
    let rested = made.rest(&["2026-12-16", "2026-12-17"]);
    let found = stands(&plan, &rested, "2026-12-15T10:00:00Z");
    assert_eq!((found.a_day, found.days_left, found.rest_days), (Some(24_000), 4, 2));
    assert_eq!(found.text, "24,000 characters a day gets there by 20 December. That leaves out 2 rest days.");
    let resting = stands(&plan, &rested, "2026-12-16T10:00:00Z");
    assert_eq!((resting.today, resting.a_day), (None, Some(32_000)));

    let last = stands(&plan, &rested, "2026-12-20T10:00:00Z");
    assert_eq!(last.text, "96,000 characters to go. Today is its last day.");
    let over = stands(&plan, &rested, "2026-12-21T10:00:00Z");
    assert_eq!((over.state, over.a_day, over.heading.as_ref()), (State::Ended, None, None));
    assert_eq!(over.text, "4,000 of 100,000 characters by 20 December.");
    // What comes after the last day doesn't count.
    let late = rested.characters("2026-12-21", 200_000);
    assert_eq!(stands(&plan, &late, "2026-12-21T10:00:00Z").done, 4_000);
}

#[test]
fn a_plan_is_reached_on_the_day_it_was_and_can_start_later() {
    let time = plan(PlanKind::Minutes, 300, "2026-12-01", "2026-12-31");
    let made = Made::new().every_day("2026-12-05", "2026-12-12", 60);
    let found = stands(&time, &made, "2026-12-18T10:00:00Z");
    assert_eq!(
        (found.state, found.done, found.left, found.percent),
        (State::Reached, 480, Some(0), Some(100))
    );
    assert_eq!((found.reached_on, found.text.as_str()), (Some(day("2026-12-09")), "Reached on 9 December."));

    let next_year = plan(PlanKind::Characters, 1_000_000, "2027-01-01", "2027-12-31");
    let found = stands(&next_year, &made, "2026-12-18T10:00:00Z");
    assert_eq!((found.state, found.a_day, found.today), (State::Coming, Some(2_740), None));
    assert_eq!(
        found.text,
        "Starts on 1 January 2027. 2,740 characters a day gets there by 31 December 2027."
    );

    // More than a day has: nothing is counted down.
    let much = plan(PlanKind::Minutes, 6000, "2026-12-01", "2026-12-20");
    let found = stands(&much, &made, "2026-12-18T10:00:00Z");
    assert_eq!((found.a_day, found.text.as_str()), (None, "8 h of 100 h so far."));
}

#[test]
fn known_words_are_counted_as_a_whole_and_stay_reached() {
    let mut words = plan(PlanKind::KnownWords, 2_000, "2026-12-01", "2026-12-27");
    let log = Made::new().log("2026-12-18T10:00:00Z");
    let found = standing(&words, &log, None, None, 1_900);
    assert_eq!((found.done, found.left, found.a_day, found.today), (1_900, Some(100), Some(10), None));
    assert_eq!(found.text, "10 more words a day gets there by 27 December.");
    words.reached_on = Some(day("2026-12-17"));
    let found = standing(&words, &log, None, None, 1_999);
    assert_eq!((found.state, found.text.as_str()), (State::Reached, "Reached on 17 December."));
}

#[test]
fn where_it_is_heading_needs_thirty_days() {
    let days = |from: &str| Made::new().every_day(from, "2026-12-17", 60).cards("2026-12-17", 90);
    let said = |made: &Made| -> Vec<String> {
        let found = next_numbers(&made.log("2026-12-18T20:00:00Z"));
        found.iter().map(|next| next["text"].as_str().unwrap().to_owned()).collect()
    };
    assert!(said(&days("2026-11-19")).is_empty(), "29 days");
    // 48 hours, and 2 to the milestone of 50. Cards on one day are no pace.
    assert_eq!(
        said(&days("2026-10-31")),
        ["At the pace of the last 30 days, 50 hours comes in the next two weeks."]
    );
    // 100 hours are 70 days away.
    assert_eq!(
        said(&Made::new().every_day("2026-11-18", "2026-12-17", 60).time("2026-12-18T10:00:00Z", 1200)),
        ["At the pace of the last 30 days, 50 hours comes in the next two weeks."]
    );
    assert_eq!(
        said(&days("2026-10-19")),
        ["At the pace of the last 30 days, 100 hours comes around January or February 2027."]
    );
    // Eight hours in thirty days: 100 hours are too far, 10 aren't.
    let slow = Made::new().every_day("2026-11-01", "2026-12-17", 12);
    assert_eq!(said(&slow), ["At the pace of the last 30 days, 10 hours comes in the next two weeks."]);
}
