//! Days, weeks and time zones (docs/GOALS.md).
//!
//! A day starts at the rollover hour, 04:00 local time unless changed, so an
//! hour of reading at 01:30 belongs to the evening before. A week starts on
//! Monday at that same hour. Local time is the time where they were, which
//! [`Calendar`] looks up in the `zones` table.

use chrono::{
    DateTime, Datelike, Days, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone,
    Timelike, Utc,
};
use chrono_tz::Tz;

/// When a day starts, unless `settings.rollover_hour` says otherwise.
pub const DEFAULT_ROLLOVER: u32 = 4;

/// The Monday of the week a day is in.
pub fn week_start(day: NaiveDate) -> NaiveDate {
    day - Days::new(u64::from(day.weekday().num_days_from_monday()))
}

/// The day of an instant for an entry that carries its own offset from UTC.
pub fn day_at_offset(at: DateTime<Utc>, utc_offset_min: i32, rollover: u32) -> NaiveDate {
    local_day(at.naive_utc() + Duration::minutes(i64::from(utc_offset_min)), rollover)
}

/// When a day starts at a fixed offset from UTC. Goes with [`day_at_offset`].
pub fn day_start_at_offset(day: NaiveDate, utc_offset_min: i32, rollover: u32) -> DateTime<Utc> {
    let local = day.and_time(chrono::NaiveTime::MIN) + Duration::hours(i64::from(rollover));
    (local - Duration::minutes(i64::from(utc_offset_min))).and_utc()
}

/// The day a local wall-clock time belongs to.
fn local_day(local: NaiveDateTime, rollover: u32) -> NaiveDate {
    (local - Duration::hours(i64::from(rollover))).date()
}

/// When a local wall-clock time happens in a zone. If the clocks go back and
/// it happens twice, the first one; if they go forward and it never happens,
/// the moment they change.
fn first_instant(tz: Tz, mut local: NaiveDateTime) -> DateTime<Utc> {
    loop {
        match tz.from_local_datetime(&local) {
            LocalResult::Single(at) | LocalResult::Ambiguous(at, _) => return at.to_utc(),
            // Skipped stretches are an hour or less nearly everywhere, and at
            // most a day (Samoa, 2011), so this ends.
            LocalResult::None => local += Duration::minutes(1),
        }
    }
}

/// Which day an instant belongs to, and when each day starts, for sources
/// that don't say where they were (Anki, GSM, Telly, Gromit, LearnFromGames).
///
/// `day_of` and `day_start` always agree: every instant is in exactly one
/// day, also when the clocks change or they fly to another zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    rollover: u32,
    /// Oldest first, never empty.
    zones: Vec<(DateTime<Utc>, Tz)>,
}

impl Calendar {
    /// `zones` are (from when, zone). The first one also covers everything
    /// before it. `None` without a zone or with an hour above 23.
    pub fn new(rollover: u32, mut zones: Vec<(DateTime<Utc>, Tz)>) -> Option<Self> {
        zones.sort_by_key(|(from, _)| *from);
        (rollover < 24 && !zones.is_empty()).then_some(Self { rollover, zones })
    }

    /// The same places, with days that start at midnight.
    pub fn starting_at_midnight(&self) -> Self {
        Self { rollover: 0, zones: self.zones.clone() }
    }

    pub fn rollover(&self) -> u32 {
        self.rollover
    }

    /// From when each time zone applied, the oldest first.
    pub fn zones(&self) -> &[(DateTime<Utc>, Tz)] {
        &self.zones
    }

    /// The time zone that applied at an instant.
    pub fn zone_at(&self, at: DateTime<Utc>) -> Tz {
        let after = self.zones.partition_point(|(from, _)| *from <= at);
        self.zones[after.saturating_sub(1)].1
    }

    /// Minutes ahead of UTC at an instant.
    pub fn offset_at(&self, at: DateTime<Utc>) -> i32 {
        self.zone_at(at).offset_from_utc_datetime(&at.naive_utc()).fix().local_minus_utc() / 60
    }

    /// The hours on the clock that a stretch of time is in, each with its share
    /// of the stretch. `offset_min` is for an entry from another place than the
    /// one the zones say.
    pub fn clock_hours(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        offset_min: Option<i32>,
    ) -> impl Iterator<Item = (u32, f64)> {
        let length = (to - from).num_milliseconds() as f64;
        let mut at = from;
        std::iter::from_fn(move || {
            if at >= to {
                return None;
            }
            let local = at + Duration::minutes(offset_min.unwrap_or_else(|| self.offset_at(at)).into());
            let into_hour = Duration::minutes(local.minute().into())
                + Duration::seconds(local.second().into())
                + Duration::milliseconds(local.timestamp_subsec_millis().into());
            let next = (at + Duration::hours(1) - into_hour).min(to);
            let share = (next - at).num_milliseconds() as f64 / length;
            at = next;
            Some((local.hour(), share))
        })
    }

    /// When a day starts. The day ends where the next one starts, which is
    /// 23 or 25 hours later when the clocks change.
    pub fn day_start(&self, day: NaiveDate) -> DateTime<Utc> {
        let local = day.and_time(chrono::NaiveTime::MIN) + Duration::hours(i64::from(self.rollover));
        let mut start = first_instant(self.zones[0].1, local);
        for pair in self.zones.windows(2) {
            let (moved, tz) = pair[1];
            if start < moved {
                break;
            }
            // The day hadn't started by the time they moved: it starts by the
            // new zone's clock, or on arrival if that hour has passed there.
            start = first_instant(tz, local).max(moved);
        }
        start
    }

    /// When a clock shows a time during a day. The hours before the day starts
    /// are those at its end: 01:30 on the 18th is in the night to the 19th.
    pub fn moment(&self, day: NaiveDate, time: NaiveTime) -> DateTime<Utc> {
        let date = if time.hour() < self.rollover { day + Days::new(1) } else { day };
        first_instant(self.zone_at(self.day_start(day)), date.and_time(time))
    }

    /// The day an instant belongs to.
    pub fn day_of(&self, at: DateTime<Utc>) -> NaiveDate {
        let mut day = local_day(at.with_timezone(&self.zone_at(at)).naive_local(), self.rollover);
        // After a flight west the clock can show yesterday again. A day that
        // has started stays the day until the next one starts.
        while self.day_start(day + Days::new(1)) <= at {
            day = day + Days::new(1);
        }
        day
    }
}

/// Finds the days of moments that come in order. It asks the calendar only
/// when the day changes, which matters with 300,000 reviews or lines.
pub struct DayFinder<'a> {
    calendar: &'a Calendar,
    /// The day found last, its start and its end.
    last: Option<(NaiveDate, DateTime<Utc>, DateTime<Utc>)>,
}

impl<'a> DayFinder<'a> {
    pub fn new(calendar: &'a Calendar) -> Self {
        Self { calendar, last: None }
    }

    pub fn calendar(&self) -> &'a Calendar {
        self.calendar
    }

    pub fn day(&mut self, at: DateTime<Utc>) -> NaiveDate {
        self.day_and_end(at).0
    }

    /// The same with the moment that day ends, which is when the next one starts.
    pub fn day_and_end(&mut self, at: DateTime<Utc>) -> (NaiveDate, DateTime<Utc>) {
        if let Some((day, from, to)) = self.last
            && (from..to).contains(&at)
        {
            return (day, to);
        }
        let day = self.calendar.day_of(at);
        let end = self.calendar.day_start(day + Days::new(1));
        self.last = Some((day, self.calendar.day_start(day), end));
        (day, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Weekday;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn london(rollover: u32) -> Calendar {
        Calendar::new(rollover, vec![(DateTime::UNIX_EPOCH, Tz::Europe__London)]).unwrap()
    }

    #[test]
    fn a_day_starts_at_four_in_winter_and_in_summer() {
        let cal = london(4);
        // Winter: London is on UTC.
        assert_eq!(cal.day_of(at("2026-12-18T03:59:59.999Z")), day("2026-12-17"));
        assert_eq!(cal.day_of(at("2026-12-18T04:00:00Z")), day("2026-12-18"));
        // Summer: 04:00 in London is 03:00 UTC.
        assert_eq!(cal.day_of(at("2026-07-10T02:59:59.999Z")), day("2026-07-09"));
        assert_eq!(cal.day_of(at("2026-07-10T03:00:00Z")), day("2026-07-10"));
        // Midnight doesn't start a day.
        assert_eq!(cal.day_of(at("2027-01-01T00:30:00Z")), day("2026-12-31"));
    }

    #[test]
    fn the_nights_the_clocks_change_are_23_and_25_hours_long() {
        let cal = london(4);
        let hours = |text: &str| {
            let first = day(text);
            (cal.day_start(first + Days::new(1)) - cal.day_start(first)).num_hours()
        };
        // Forward at 01:00 UTC on Sunday 29 March 2026: Saturday is short.
        assert_eq!(hours("2026-03-28"), 23);
        assert_eq!(cal.day_of(at("2026-03-29T02:59:59Z")), day("2026-03-28"));
        assert_eq!(cal.day_of(at("2026-03-29T03:00:00Z")), day("2026-03-29"));
        // Back at 01:00 UTC on Sunday 25 October 2026: Saturday is long.
        assert_eq!(hours("2026-10-24"), 25);
        assert_eq!(cal.day_of(at("2026-10-25T03:59:59Z")), day("2026-10-24"));
        assert_eq!(cal.day_of(at("2026-10-25T04:00:00Z")), day("2026-10-25"));
        assert_eq!(hours("2026-10-25"), 24);
    }

    #[test]
    fn a_clock_time_in_the_night_is_at_the_end_of_its_day() {
        let cal = london(4);
        let time = |hour, minute| NaiveTime::from_hms_opt(hour, minute, 0).unwrap();
        assert_eq!(cal.moment(day("2026-12-18"), time(21, 30)), at("2026-12-18T21:30:00Z"));
        assert_eq!(cal.moment(day("2026-12-18"), time(4, 0)), at("2026-12-18T04:00:00Z"));
        assert_eq!(cal.moment(day("2026-12-18"), time(1, 30)), at("2026-12-19T01:30:00Z"));
        assert_eq!(cal.moment(day("2026-07-10"), time(21, 30)), at("2026-07-10T20:30:00Z"));
        for hour in 0..24 {
            let moment = cal.moment(day("2026-07-10"), time(hour, 0));
            assert_eq!(cal.day_of(moment), day("2026-07-10"), "{hour}");
        }
    }

    #[test]
    fn weeks_start_on_monday() {
        assert_eq!(week_start(day("2026-12-18")), day("2026-12-14"));
        assert_eq!(week_start(day("2026-12-14")), day("2026-12-14"));
        assert_eq!(week_start(day("2026-12-20")), day("2026-12-14"));
        assert_eq!(week_start(day("2027-01-01")), day("2026-12-28"));
        assert_eq!(week_start(day("2026-12-18")).weekday(), Weekday::Mon);
        // Early on Monday it is still Sunday, and so still last week.
        let cal = london(4);
        assert_eq!(week_start(cal.day_of(at("2026-12-21T03:30:00Z"))), day("2026-12-14"));
        assert_eq!(week_start(cal.day_of(at("2026-12-21T04:00:00Z"))), day("2026-12-21"));
    }

    #[test]
    fn an_entry_with_its_own_offset_uses_it() {
        // 03:30 and 04:30 in Tokyo.
        assert_eq!(day_at_offset(at("2026-12-17T18:30:00Z"), 540, 4), day("2026-12-17"));
        assert_eq!(day_at_offset(at("2026-12-17T19:30:00Z"), 540, 4), day("2026-12-18"));
        // 22:30 in New York.
        assert_eq!(day_at_offset(at("2026-12-18T03:30:00Z"), -300, 4), day("2026-12-17"));
    }

    #[test]
    fn a_stay_abroad_leaves_earlier_days_alone() {
        let cal = Calendar::new(
            4,
            vec![
                (at("2026-05-10T12:00:00Z"), Tz::Asia__Tokyo),
                (DateTime::UNIX_EPOCH, Tz::Europe__London),
                (at("2026-05-20T21:00:00Z"), Tz::Europe__London),
            ],
        )
        .unwrap();
        // 22:00 UTC is 23:00 in London, and 07:00 the next morning in Tokyo.
        assert_eq!(cal.day_of(at("2026-05-09T22:00:00Z")), day("2026-05-09"));
        assert_eq!(cal.day_of(at("2026-05-11T22:00:00Z")), day("2026-05-12"));
        // Back in London at 22:00 on the 20th. In Tokyo the 21st had begun,
        // so it goes on until the 22nd starts in London.
        assert_eq!(cal.day_of(at("2026-05-20T22:00:00Z")), day("2026-05-21"));
        assert_eq!(cal.day_start(day("2026-05-22")), at("2026-05-22T03:00:00Z"));
    }

    #[test]
    fn every_instant_is_in_the_day_that_started_last() {
        // Rollover hours that the clock change skips or repeats, and moves in
        // both directions, checked every 10 minutes for a year.
        let mut calendars: Vec<_> = [0, 1, 2, 4, 23].map(london).to_vec();
        calendars.push(
            Calendar::new(
                4,
                vec![
                    (DateTime::UNIX_EPOCH, Tz::Europe__London),
                    (at("2026-04-03T01:20:00Z"), Tz::Asia__Tokyo),
                    (at("2026-06-01T19:40:00Z"), Tz::America__Los_Angeles),
                    (at("2026-08-08T08:00:00Z"), Tz::Europe__London),
                ],
            )
            .unwrap(),
        );
        for cal in calendars {
            let mut now = at("2026-01-01T00:00:00Z");
            let mut before = cal.day_of(now);
            while now < at("2027-01-01T00:00:00Z") {
                let day = cal.day_of(now);
                assert!(day >= before, "{cal:?}: {now} went back to {day}");
                assert!(cal.day_start(day) <= now, "{cal:?}: {now} is before {day}");
                assert!(now < cal.day_start(day + Days::new(1)), "{cal:?}: {now} is after {day}");
                before = day;
                now += Duration::minutes(10);
            }
        }
    }

    #[test]
    fn a_calendar_needs_a_zone_and_a_real_hour() {
        assert!(Calendar::new(4, vec![]).is_none());
        assert!(Calendar::new(24, vec![(DateTime::UNIX_EPOCH, Tz::Europe__London)]).is_none());
    }
}
