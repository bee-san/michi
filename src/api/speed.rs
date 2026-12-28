//! `/stats/speed`: how fast they read, and the speeds of a day.

use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde_json::{Value, json};

use super::series::Stretch;
use super::titles::Shelf;
use super::{App, Params};
use crate::db;
use crate::error::Result;
use crate::model::Activity;
use crate::speed::{Amount, Faster, Kind, LEAST, LEAST_LONGER, kinds};
use crate::totals::Log;

/// The most titles of each kind.
const MOST_TITLES: usize = 50;

/// How many days the trend looks back from each row. The longer the rows, the
/// more, or it would only follow them.
pub fn trend_days(by: &str) -> u64 {
    match by {
        "day" => 28,
        "week" => 91,
        _ => 182,
    }
}

fn put(answer: &mut Value, amount: Amount, least: f64) {
    answer["seconds"] = json!(amount.seconds.round() as i64);
    answer["characters"] = json!(amount.characters.round() as i64);
    answer["speed"] = json!(amount.speed(least));
}

fn named(kind: &Kind, activities: &[Activity]) -> Value {
    let activity = activities.iter().find(|activity| activity.id == kind.activity_id);
    json!({
        "activity": activity.map(|activity| &activity.name),
        "activity_id": kind.activity_id,
        "colour": activity.map(|activity| activity.colour),
    })
}

/// The speed of each kind of reading on one day, if there was enough of it.
pub fn of_day(log: &Log, activities: &[Activity], day: NaiveDate) -> Vec<Value> {
    let kinds = kinds(log, activities);
    let speeds = kinds.iter().filter_map(|kind| {
        let amount = kind.sum(day, day);
        amount.speed(LEAST)?;
        let mut answer = named(kind, activities);
        put(&mut answer, amount, LEAST);
        Some(answer)
    });
    speeds.collect()
}

fn faster_json(faster: &Faster) -> Value {
    let weeks = |(from, to, amount): (NaiveDate, NaiveDate, Amount)| {
        let mut weeks = json!({ "from": from, "to": to });
        put(&mut weeks, amount, 0.0);
        weeks
    };
    json!({
        "percent": faster.percent,
        "text": faster.text(),
        "now": weeks(faster.now),
        "before": weeks(faster.before),
    })
}

pub async fn speed(State(app): State<App>, params: Params) -> Result<Json<Value>> {
    let stretch = Stretch::take(params)?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let (from, to, periods) = stretch.periods(&log)?;
        let least = if stretch.by == "day" { LEAST } else { LEAST_LONGER };
        let days = trend_days(&stretch.by);
        let kinds = kinds(&log, &activities);
        let shelf = Shelf::read(conn, &log, &activities)?;
        let mut read: Vec<_> = kinds
            .iter()
            .map(|kind| (kind, kind.sum(from, to)))
            .filter(|(_, amount)| amount.seconds > 0.0)
            .collect();
        read.sort_by(|a, b| b.1.seconds.total_cmp(&a.1.seconds));
        let read: Vec<_> = read
            .into_iter()
            .map(|(kind, amount)| {
                let mut answer = named(kind, &activities);
                put(&mut answer, amount, least);
                answer["faster"] = json!(kind.faster(log.today).as_ref().map(faster_json));
                let rows = periods.iter().map(|&(from, to)| {
                    let mut row = json!({ "from": from, "to": to });
                    put(&mut row, kind.sum(from, to), least);
                    let come = from <= log.today;
                    row["trend"] = json!(come.then(|| kind.trend(to.min(log.today), days)).flatten());
                    row
                });
                answer["rows"] = rows.collect();
                let titles = kind.titles(from, to);
                answer["titles_in_all"] = json!(titles.len());
                let titles = titles.into_iter().take(MOST_TITLES).map(|title| {
                    let mut answer = json!({ "title": title.title });
                    shelf.mark_named(&mut answer, kind.activity_id, &title.title);
                    put(&mut answer, title.amount, LEAST_LONGER);
                    answer["last_day"] = json!(title.last_day);
                    answer
                });
                answer["titles"] = titles.collect();
                let hours = kind.hours(&log, from, to).into_iter().map(|(hour, amount)| {
                    let mut answer = json!({ "hour": hour });
                    put(&mut answer, amount, 0.0);
                    answer
                });
                answer["hours"] = hours.collect();
                answer
            })
            .collect();
        Ok(Json(json!({ "by": stretch.by, "from": from, "to": to, "trend_days": days, "kinds": read })))
    })
    .await
}
