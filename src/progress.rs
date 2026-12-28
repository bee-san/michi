//! How far they are, in numbers and in plain words (docs/GOALS.md). The words
//! say what is there and what is left. They never say “missed”, “behind” or
//! “failed”.

use chrono::{Days, NaiveDate};
use serde::Serialize;

use crate::days::week_start;
use crate::ingest::amount;
use crate::model::GoalKind;
use crate::totals::{Log, Streak};

/// How far a goal is, today or this week.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Progress {
    /// In the unit of the goal. Minutes are rounded down.
    pub done: i64,
    /// In the unit of the goal, rounded up.
    pub left: i64,
    pub reached: bool,
    /// Minutes on each day that is left, to reach a goal for the week.
    pub a_day: Option<i64>,
    pub text: String,
}

/// “3 h 31 min”, “2 h”, “25 min”.
pub fn length(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{} h", grouped(hours)),
        (hours, minutes) => format!("{} h {minutes} min", grouped(hours)),
    }
}

/// “1,000”.
pub fn grouped(number: i64) -> String {
    amount(number, "", "").trim_end().to_owned()
}

/// `number` parts of which `unit` make a whole, rounded up to wholes.
fn round_up(number: i64, unit: i64) -> i64 {
    (number + unit - 1) / unit
}

fn sunday(monday: NaiveDate) -> NaiveDate {
    monday + Days::new(6)
}

/// How far today or this week is towards a target. No activity means all
/// Japanese.
pub fn progress(log: &Log, kind: GoalKind, activity_id: Option<&str>, target: i64) -> Progress {
    let monday = week_start(log.today);
    let weekly = matches!(kind, GoalKind::WeeklyMinutes | GoalKind::WeeklyDays);
    let sum = log.sum(if weekly { monday } else { log.today }, log.today);
    let (have, unit) = match kind {
        GoalKind::DailyMinutes | GoalKind::WeeklyMinutes => match activity_id {
            Some(id) => (sum.activities.get(id).copied().unwrap_or(0), 60),
            None => (sum.seconds, 60),
        },
        GoalKind::WeeklyDays => (sum.days_at_goal, 1),
        GoalKind::DailyCards => (sum.cards, 1),
        GoalKind::DailyCharacters => (sum.characters, 1),
    };
    let (done, left) = (have / unit, round_up((target * unit - have).max(0), unit));

    // The days that can still add to the week. Once today has reached its goal
    // it has done its part.
    let after_today = (sunday(monday) - log.today).num_days();
    let to_rest = log.rest_days(log.today + Days::new(1), sunday(monday));
    let today_is_done = log.reached(log.today);
    let has_goal = log.target(GoalKind::DailyMinutes, None, log.today).is_some();
    let next = log.calendar.day_start(if weekly { sunday(monday) } else { log.today } + Days::new(1));
    let possible = match kind {
        GoalKind::DailyMinutes | GoalKind::WeeklyMinutes => left <= (next - log.now).num_minutes(),
        GoalKind::WeeklyDays => left <= after_today + i64::from(!today_is_done),
        GoalKind::DailyCards | GoalKind::DailyCharacters => true,
    };
    let days = after_today - to_rest + i64::from(!(has_goal && today_is_done || log.is_rest(log.today)));
    let a_day = (kind == GoalKind::WeeklyMinutes && left > 0 && possible && days > 1)
        .then(|| round_up(left, days))
        .filter(|minutes| *minutes <= 24 * 60);

    let text = match kind {
        _ if left == 0 => "Goal reached.".to_owned(),
        // There is no point in counting down to something that can't happen.
        GoalKind::DailyMinutes if !possible => format!("{} today.", length(done)),
        GoalKind::WeeklyMinutes if !possible => format!("{} this week.", length(done)),
        GoalKind::WeeklyDays if !possible => {
            format!("{} at goal this week.", amount(done, "day", "days"))
        }
        GoalKind::DailyMinutes => format!("{} to go.", length(left)),
        GoalKind::WeeklyMinutes => match a_day {
            Some(minutes) => {
                format!("{} to go. {} a day gets there by Sunday.", length(left), length(minutes))
            }
            None => format!("{} to go.", length(left)),
        },
        GoalKind::WeeklyDays => format!("{} to go.", amount(left, "day", "days")),
        GoalKind::DailyCards => format!("{} to go.", amount(left, "card", "cards")),
        GoalKind::DailyCharacters => format!("{} to go.", amount(left, "character", "characters")),
    };
    Progress { done, left, reached: left == 0, a_day, text }
}

/// This week next to earlier ones: only what is good news, or neutral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pace {
    /// `best_week`, `on_pace`, `ahead`, `level` or `last_week`.
    pub kind: &'static str,
    pub text: String,
}

/// `None` if there is nothing to compare.
pub fn pace(log: &Log) -> Option<Pace> {
    let monday = week_start(log.today);
    let this = log.sum(monday, log.today).seconds;
    let at_this_point = |week: NaiveDate| log.seconds_at_same_point(week, sunday(week), monday);
    let pace = |kind, text| Some(Pace { kind, text });

    if let Some((best, most)) = log.best_week_before(monday) {
        if this > most {
            return pace("best_week", "Your best week so far.".into());
        }
        // One good Monday says little about a week.
        let then = at_this_point(best);
        let ahead = (this - then) / 60;
        if log.today > monday && then > 0 && ahead > 0 {
            let text = format!("On pace for your best week: {} ahead of it at this point.", length(ahead));
            return pace("on_pace", text);
        }
    }
    let then = at_this_point(monday - Days::new(7));
    match (this - then) / 60 {
        ahead if ahead > 0 => pace("ahead", format!("{} ahead of this point last week.", length(ahead))),
        _ if then < 60 => None,
        0 => pace("level", "Level with this point last week.".into()),
        _ => pace("last_week", format!("Last week had {} at this point.", length(then / 60))),
    }
}

pub fn streak_text(streak: &Streak) -> String {
    if streak.rest_today && !streak.includes_today {
        return match streak.days {
            0 => "Today is a rest day.".into(),
            1 => "1 day. Today is a rest day, so it stays.".into(),
            days => format!("{} days in a row. Today is a rest day, so they stay.", grouped(days)),
        };
    }
    match (streak.days, streak.longest) {
        (0, 0) => "Today can start a streak.".into(),
        (0, longest) => {
            format!("Your longest is {}. Today can start the next one.", amount(longest, "day", "days"))
        }
        (1, _) if streak.includes_today => "1 day.".into(),
        (days, _) if streak.includes_today => format!("{} days in a row.", grouped(days)),
        (1, _) => "1 day. Today can make it 2.".into(),
        (days, _) => format!("{} days in a row. Today can make it {}.", grouped(days), grouped(days + 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_like_text() {
        for (minutes, text) in
            [(0, "0 min"), (25, "25 min"), (60, "1 h"), (211, "3 h 31 min"), (60_005, "1,000 h 5 min")]
        {
            assert_eq!(length(minutes), text);
        }
    }

    #[test]
    fn a_streak_says_what_today_can_do_and_never_what_was_lost() {
        let text = |days, includes_today, longest| {
            streak_text(&Streak { days, includes_today, longest, ..Streak::default() })
        };
        assert_eq!(text(0, false, 0), "Today can start a streak.");
        assert_eq!(text(0, false, 23), "Your longest is 23 days. Today can start the next one.");
        assert_eq!(text(0, false, 1), "Your longest is 1 day. Today can start the next one.");
        assert_eq!(text(1, true, 23), "1 day.");
        assert_eq!(text(1, false, 23), "1 day. Today can make it 2.");
        assert_eq!(text(12, true, 23), "12 days in a row.");
        assert_eq!(text(12, false, 23), "12 days in a row. Today can make it 13.");
        let rest = |days, includes_today| {
            streak_text(&Streak { days, includes_today, longest: 23, rest_today: true, ..Streak::default() })
        };
        assert_eq!(rest(0, false), "Today is a rest day.");
        assert_eq!(rest(1, false), "1 day. Today is a rest day, so it stays.");
        assert_eq!(rest(12, false), "12 days in a row. Today is a rest day, so they stay.");
        assert_eq!(rest(13, true), "13 days in a row.");
    }
}
