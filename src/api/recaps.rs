//! `/recaps`: each week that is over, in a few words.

use axum::Json;
use axum::extract::State;
use chrono::{Days, NaiveDate};
use serde_json::{Value, json};

use super::reads::by_activity;
use super::titles::Shelf;
use super::{App, Params};
use crate::days::week_start;
use crate::error::Result;
use crate::fields::refuse;
use crate::recap::{self, Cards};
use crate::{db, milestones, speed};

/// How many weeks an answer has if nothing was sent, and at most.
const FEW: i64 = 12;
const MOST: i64 = 60;

/// The most titles of one week.
const TITLES: usize = 5;

pub async fn recaps(State(app): State<App>, Params(mut params): Params) -> Result<Json<Value>> {
    let (most, before) = (params.text("most", 10)?, params.day("before")?);
    params.finish()?;
    let most =
        match most {
            None => FEW,
            Some(text) => text.parse().ok().filter(|most| (1..=MOST).contains(most)).ok_or_else(|| {
                refuse("most", &text.into(), &format!("Send a whole number from 1 to {MOST}."))
            })?,
        };
    app.look(move |conn, now| {
        let log = conn.log(now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        let kinds = speed::kinds(&log, &activities);
        let cards = Cards::read(conn)?;
        milestones::update(conn, &log)?;
        let milestones: Vec<_> = milestones::all(conn)?
            .into_iter()
            .map(|milestone| (log.calendar.day_of(milestone.reached_at), milestone))
            .collect();

        let this_week = week_start(log.today);
        let newest = before.map_or(this_week, week_start).min(this_week) - Days::new(7);
        let oldest = log.first_day().map(week_start);
        let weeks: Vec<NaiveDate> =
            std::iter::successors(Some(newest), |monday| Some(*monday - Days::new(7)))
                .take_while(|monday| oldest.is_some_and(|oldest| *monday >= oldest))
                .take(most as usize + 1)
                .collect();
        let more = weeks.len() > most as usize;
        let recap = |monday: &NaiveDate| {
            let (from, to) = (*monday, *monday + Days::new(6));
            let week = log.sum(from, to);
            let so_far = log.first_day().map_or(0, |first| log.seconds(first, to));
            let better = recap::better(&log, &cards, &kinds, &activities, from);
            let (mut titles, in_all) = shelf.most(from, to, TITLES);
            // Only a page of a title and Wrapped wear them.
            titles
                .iter_mut()
                .filter_map(Value::as_object_mut)
                .for_each(|title| drop(title.remove("colours")));
            let reached: Vec<_> = milestones
                .iter()
                .filter(|(day, _)| (from..=to).contains(day))
                // “Your best week so far” says that already.
                .filter(|(_, milestone)| !milestone.key.starts_with("best_week:"))
                .map(|(_, milestone)| milestone.json(&log.calendar))
                .collect();
            // With one day there is no other to be better than.
            let best = week.best.filter(|_| week.days_with_time > 1);
            json!({
                "from": from,
                "to": to,
                "quiet": recap::is_quiet(&week),
                "text": recap::text(&week, log.rest_days(from, to), so_far),
                "seconds": week.seconds,
                "days_with_time": week.days_with_time,
                "best_day": best.map(|(day, seconds)| json!({ "day": day, "seconds": seconds })),
                "activities": by_activity(&week.activities, &activities),
                "titles": titles,
                "titles_in_all": in_all,
                "characters": week.characters,
                "cards": week.cards,
                "cards_mined": week.cards_mined,
                "milestones": reached,
                "better": better,
            })
        };
        let recaps: Vec<_> = weeks.iter().take(most as usize).map(recap).collect();
        Ok(Json(json!({ "recaps": recaps, "more": more })))
    })
    .await
}
