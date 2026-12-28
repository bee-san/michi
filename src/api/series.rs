//! `/stats/series`: what the charts are drawn from.

use axum::Json;
use axum::extract::State;
use chrono::{Days, NaiveDate};
use serde_json::{Value, json};

use super::reads::by_activity;
use super::titles::Shelf;
use super::{App, Params};
use crate::anki;
use crate::db;
use crate::error::{Error, Result};
use crate::fields::{Fields, need, refuse};
use crate::model::GoalKind;
use crate::spans::{Span, period};
use crate::totals::Log;

/// The most titles an answer has.
const MOST_TITLES: i64 = 50;

/// The most rows an answer has.
pub const MOST_ROWS: usize = 400;

/// The days, weeks or months a stretch of days is in. The first and last one
/// are cut to the stretch, so that the rows add up to it.
pub fn periods(by: &str, from: NaiveDate, to: NaiveDate) -> Vec<(NaiveDate, NaiveDate)> {
    let mut rows = Vec::new();
    let mut start = from;
    while start <= to {
        let Some((_, end)) = period(by, start) else { break };
        rows.push((start, end.min(to)));
        start = end + Days::new(1);
        // Enough to know that there are too many.
        if rows.len() > MOST_ROWS {
            break;
        }
    }
    rows
}

/// One stretch of days: the day, week, month or year a day is in, everything, or
/// from one day to another.
pub struct Period {
    /// `day`, `week`, `month`, `year`, `all`, or `days` for one of their own.
    pub range: String,
    anchor: Option<NaiveDate>,
    own: Option<Span>,
}

impl Period {
    pub fn take(params: &mut Fields) -> Result<Self> {
        let (range, anchor) = (params.text("range", 20)?, params.day("anchor")?);
        let (first, last) = (params.day("from")?, params.day("to")?);
        let ranges = "Send day, week, month, year or all, or “from” and “to” in its place.";
        if first.is_none() && last.is_none() {
            let range = need(range, "range", ranges)?;
            if !["day", "week", "month", "year", "all"].contains(&range.as_str()) {
                return Err(refuse("range", &range.into(), ranges));
            }
            return Ok(Self { range, anchor, own: None });
        }
        if range.is_some() || anchor.is_some() {
            let message = "“range” and “anchor” don’t go with “from” and “to”. Send one pair.";
            return Err(Error::field("range", message));
        }
        let first = need(first, "from", "Send the first day, such as from=2026-12-01.")?;
        let last = need(last, "to", "Send the last day, such as to=2026-12-18.")?;
        if last < first {
            return Err(Error::field("to", "“to” is before “from”. Swap them."));
        }
        Ok(Self { range: "days".into(), anchor: None, own: Some(Span::between(first, last)) })
    }

    pub fn span(&self, log: &Log) -> Span {
        self.own
            .or_else(|| Span::period(&self.range, self.anchor.unwrap_or(log.today)))
            .unwrap_or_else(|| Span::everything(log))
    }
}

/// The days a chart covers, and how they are put together.
pub struct Stretch {
    pub by: String,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
}

/// The first and last day, and those of each row.
type Rows = (NaiveDate, NaiveDate, Vec<(NaiveDate, NaiveDate)>);

impl Stretch {
    pub fn take(Params(mut params): Params) -> Result<Self> {
        let by = params.text("by", 20)?.unwrap_or_else(|| "day".into());
        let (from, to) = (params.day("from")?, params.day("to")?);
        params.finish()?;
        if !["day", "week", "month"].contains(&by.as_str()) {
            return Err(refuse("by", &by.into(), "Send day, week or month."));
        }
        Ok(Self { by, from, to })
    }

    /// Days that weren't sent are the first one of the log, and today.
    pub fn periods(&self, log: &Log) -> Result<Rows> {
        let to = self.to.unwrap_or(log.today);
        let from = self.from.unwrap_or_else(|| log.first_day().unwrap_or(to).min(to));
        if to < from {
            return Err(Error::field("to", "“to” is before “from”. Swap them."));
        }
        let periods = periods(&self.by, from, to);
        if periods.len() > MOST_ROWS {
            return Err(Error::field(
                "from",
                format!("That is more than {MOST_ROWS} rows. Ask for fewer days, or for weeks or months."),
            ));
        }
        Ok((from, to, periods))
    }
}

pub async fn series(State(app): State<App>, mut params: Params) -> Result<Json<Value>> {
    let most = match params.0.text("titles", 10)? {
        None => None,
        Some(most) => {
            let number = most.parse().ok().filter(|number| (1..=MOST_TITLES).contains(number));
            let what = format!("Send a whole number from 1 to {MOST_TITLES}.");
            Some(number.ok_or_else(|| refuse("titles", &most.into(), &what))? as usize)
        }
    };
    let stretch = Stretch::take(params)?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let (from, to, periods) = stretch.periods(&log)?;
        let by = stretch.by;
        let activities = db::activities(conn)?;
        let known = db::known_cards(conn)?;
        let resets = anki::reset_days(conn)?;
        let titles = match most {
            Some(most) => Some(Shelf::read(conn, &log, &activities)?.over(&periods, most)),
            None => None,
        };
        let mut rows: Vec<_> = periods
            .into_iter()
            .map(|(from, to)| {
                let sum = log.sum(from, to);
                // A period keeps the target it had at its end.
                let last = to.min(log.today).max(from);
                let target = match by.as_str() {
                    "day" => log.target(GoalKind::DailyMinutes, None, last),
                    "week" => log.target(GoalKind::WeeklyMinutes, None, last),
                    _ => None,
                };
                // Days without reviews keep the number of the day before.
                let known = known.range(..=last).next_back().map(|(_, cards)| *cards);
                json!({
                    "from": from,
                    "to": to,
                    "seconds": sum.seconds,
                    "target": target,
                    "days_at_goal": sum.days_at_goal,
                    "rest_days": log.rest_days(from, to),
                    "cards": sum.cards,
                    "characters": sum.characters,
                    "cards_mined": sum.cards_mined,
                    "known_cards": known.filter(|_| from <= log.today),
                    "cards_reset": resets.range(from..=to).next().is_some(),
                    "activities": by_activity(&sum.activities, &activities),
                })
            })
            .collect();
        let mut answer = json!({ "by": by, "from": from, "to": to });
        if let Some((titles, seconds, in_all)) = titles {
            for (row, seconds) in rows.iter_mut().zip(seconds) {
                row["titles"] = json!(seconds);
            }
            answer["titles"] = json!(titles);
            answer["titles_in_all"] = json!(in_all);
        }
        answer["rows"] = json!(rows);
        Ok(Json(answer))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_are_cut_to_the_stretch_and_cover_all_of_it() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let of = |by, from, to| {
            periods(by, day(from), day(to)).iter().map(|(a, b)| format!("{a} {b}")).collect::<Vec<_>>()
        };
        assert_eq!(of("day", "2026-12-31", "2027-01-01"), ["2026-12-31 2026-12-31", "2027-01-01 2027-01-01"]);
        assert_eq!(
            of("week", "2026-12-16", "2026-12-29"),
            ["2026-12-16 2026-12-20", "2026-12-21 2026-12-27", "2026-12-28 2026-12-29"]
        );
        assert_eq!(
            of("month", "2026-01-30", "2026-02-10"),
            ["2026-01-30 2026-01-31", "2026-02-01 2026-02-10"]
        );
        assert_eq!(of("day", "2000-01-01", "2100-01-01").len(), MOST_ROWS + 1);
    }
}
