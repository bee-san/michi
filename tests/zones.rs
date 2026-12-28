//! The list of time zones on the Settings page, against those the server knows.

use std::collections::{HashMap, HashSet};

use chrono_tz::{TZ_VARIANTS, Tz};

const LIST: &str = include_str!("../src/web/zones.js");

/// The rows of one of the two lists: what stands before the colon, and the
/// names after it.
fn rows(list: &str) -> Vec<(&'static str, Vec<&'static str>)> {
    let (_, rest) = LIST.split_once(&format!("export const {list} = {{\n")).unwrap();
    let (rows, _) = rest.split_once("\n};").unwrap();
    let row = |line: &'static str| {
        let (key, names) = line.trim().trim_end_matches(',').split_once(": ").unwrap();
        (key.trim_matches('"'), names.trim_matches('"').split(' ').collect())
    };
    rows.lines().map(row).collect()
}

#[test]
fn every_time_zone_on_the_page_can_be_chosen() {
    let zones: Vec<_> = rows("COUNTRIES").into_iter().flat_map(|(_, zones)| zones).collect();
    assert!(zones.len() > 400, "{}", zones.len());
    assert_eq!(zones.iter().collect::<HashSet<_>>().len(), zones.len(), "one is there twice");
    for zone in zones.iter().chain(&["UTC"]) {
        assert!(zone.parse::<Tz>().is_ok(), "the server doesn't know {zone}");
    }
}

#[test]
fn every_place_the_server_knows_is_on_the_page() {
    let mut names: HashMap<&str, &str> = HashMap::new();
    for (_, zones) in rows("COUNTRIES") {
        names.extend(zones.into_iter().map(|zone| (zone, zone)));
    }
    for (zone, old) in rows("OLD_NAMES") {
        assert!(names.contains_key(zone), "{zone}");
        names.extend(old.into_iter().map(|name| (name, zone)));
    }
    let is_place = |name: &&str| name.contains('/') && !name.starts_with("Etc/");
    let missing: Vec<_> = TZ_VARIANTS
        .iter()
        .map(|zone| zone.name())
        .filter(is_place)
        .filter(|name| !names.contains_key(name))
        .collect();
    assert!(missing.is_empty(), "run scripts/zones.py: {missing:?}");
}
