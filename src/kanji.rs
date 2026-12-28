//! Kanji: which ones are in a text, and the lists they are on. `kanji/lists.txt`
//! says where the lists are from; `scripts/kanji-lists.py` makes it.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use chrono::NaiveDate;
use rusqlite::Connection;

/// The form nearly everybody writes, for the four jōyō kanji whose official one
/// is another. The lists have the same.
fn usual(kanji: char) -> char {
    match kanji {
        '𠮟' => '叱',
        '塡' => '填',
        '剝' => '剥',
        '頰' => '頬',
        other => other,
    }
}

fn is_kanji(sign: char) -> bool {
    // Without 々 and 〆, which stand for others.
    matches!(sign, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}')
}

/// The kanji of a text, each as often as it is there.
pub fn kanji_in(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|sign| is_kanji(*sign)).map(usual)
}

/// The kanji, if a text is one and nothing else.
pub fn only_kanji(text: &str) -> Option<char> {
    let mut signs = text.chars();
    let first = signs.next().filter(|sign| is_kanji(*sign))?;
    signs.next().is_none().then(|| usual(first))
}

/// What the kanji can be grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Grade,
    Jlpt,
    Common,
}

impl By {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "grade" => Some(Self::Grade),
            "jlpt" => Some(Self::Jlpt),
            "common" => Some(Self::Common),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grade => "grade",
            Self::Jlpt => "jlpt",
            Self::Common => "common",
        }
    }

    /// What the kanji are called that are in none of the groups.
    pub fn rest(self) -> &'static str {
        match self {
            Self::Grade => "Not Jōyō",
            Self::Jlpt => "On No JLPT List",
            Self::Common => "Rarer",
        }
    }

    pub fn groups(self) -> &'static [Group] {
        match self {
            Self::Grade => &LISTS.grade,
            Self::Jlpt => &LISTS.jlpt,
            Self::Common => &LISTS.common,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub key: String,
    pub name: String,
    pub kanji: Vec<char>,
}

/// Where one kanji stands on the lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Place {
    pub grade: Option<&'static str>,
    pub jlpt: Option<&'static str>,
    /// 1 for the most common one.
    pub common: Option<usize>,
}

struct Lists {
    grade: Vec<Group>,
    jlpt: Vec<Group>,
    common: Vec<Group>,
    places: HashMap<char, Place>,
}

/// So many of the most common ones are in a group.
const STEP: usize = 500;

static LISTS: LazyLock<Lists> = LazyLock::new(|| {
    let lines = include_str!("kanji/lists.txt").lines().filter(|line| !line.starts_with('#'));
    let lists: HashMap<&str, Vec<char>> = lines
        .filter_map(|line| line.split_once(' '))
        .map(|(name, kanji)| (name, kanji.chars().collect()))
        .collect();
    let group = |key: &str, name: String| Group {
        key: key.to_owned(),
        name,
        kanji: lists.get(key).cloned().unwrap_or_default(),
    };
    let mut grade: Vec<_> = (1..=6).map(|n| group(&format!("grade{n}"), format!("Grade {n}"))).collect();
    grade.push(group("secondary", "Secondary School".into()));
    let jlpt = (1..=5).rev().map(|n| group(&format!("n{n}"), format!("N{n}"))).collect();
    let all = &lists["common"];
    // The last one takes what is left over: 2,501 kanji are on the list.
    let steps = all.len() / STEP;
    let common = (0..steps)
        .map(|step| {
            let end = if step + 1 == steps { all.len() } else { (step + 1) * STEP };
            let from = step * STEP + 1;
            Group {
                key: format!("common{from}"),
                name: if step == 0 {
                    format!("The {end} Most Common")
                } else {
                    format!("{} to {}", thousands(from), thousands(end))
                },
                kanji: all[step * STEP..end].to_vec(),
            }
        })
        .collect();
    Lists { grade, jlpt, common, places: HashMap::new() }.with_places(all)
});

fn thousands(number: usize) -> String {
    if number < 1000 { number.to_string() } else { format!("{},{:03}", number / 1000, number % 1000) }
}

impl Lists {
    fn with_places(mut self, common: &[char]) -> Self {
        // The names are short and there are a dozen, for as long as Michi runs.
        let name = |group: &Group| -> &'static str { Box::leak(group.name.clone().into_boxed_str()) };
        for group in &self.grade {
            let name = name(group);
            group.kanji.iter().for_each(|kanji| self.places.entry(*kanji).or_default().grade = Some(name));
        }
        for group in &self.jlpt {
            let name = name(group);
            group.kanji.iter().for_each(|kanji| self.places.entry(*kanji).or_default().jlpt = Some(name));
        }
        for (rank, kanji) in (1..).zip(common) {
            self.places.entry(*kanji).or_default().common = Some(rank);
        }
        self
    }
}

pub fn place(kanji: char) -> Place {
    LISTS.places.get(&kanji).copied().unwrap_or_default()
}

pub fn is_joyo(kanji: char) -> bool {
    place(kanji).grade.is_some()
}

/// How many jōyō kanji there are.
pub fn joyo() -> usize {
    LISTS.grade.iter().map(|group| group.kanji.len()).sum()
}

/// How many were known at the end of each day on which that changed: all of
/// them, and the jōyō kanji.
pub fn known_on(conn: &Connection) -> rusqlite::Result<BTreeMap<NaiveDate, (i64, i64)>> {
    let mut days = BTreeMap::new();
    let (mut all, mut joyo) = (0, 0);
    let mut statement = conn.prepare_cached("SELECT day, kanji, known FROM anki_kanji_known ORDER BY day")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let step = if row.get(2)? { 1 } else { -1 };
        all += step;
        if row.get_ref(1)?.as_str()?.chars().next().is_some_and(is_joyo) {
            joyo += step;
        }
        days.insert(row.get(0)?, (all, joyo));
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_lists_are_whole() {
        assert_eq!(joyo(), 2136);
        let sizes = |by: By| by.groups().iter().map(|group| group.kanji.len()).collect::<Vec<_>>();
        // The school grades as they are since 2020.
        assert_eq!(sizes(By::Grade), [80, 160, 200, 202, 193, 191, 1110]);
        assert_eq!(sizes(By::Jlpt), [79, 166, 367, 367, 1232]);
        assert_eq!(sizes(By::Common), [500, 500, 500, 500, 501]);
        for by in [By::Grade, By::Jlpt, By::Common] {
            let all: Vec<char> = by.groups().iter().flat_map(|group| group.kanji.clone()).collect();
            assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len(), "{by:?} has one twice");
            assert!(all.iter().all(|kanji| is_kanji(*kanji) && usual(*kanji) == *kanji));
        }
        let names: Vec<_> = By::Common.groups().iter().map(|group| group.name.as_str()).collect();
        assert_eq!(
            names,
            ["The 500 Most Common", "501 to 1,000", "1,001 to 1,500", "1,501 to 2,000", "2,001 to 2,501"]
        );
    }

    #[test]
    fn a_kanji_has_its_place_on_each_list() {
        assert_eq!(place('一'), Place { grade: Some("Grade 1"), jlpt: Some("N5"), common: Some(2) });
        assert_eq!(place('叱').grade, Some("Secondary School"));
        assert_eq!(place('嘘'), Place { grade: None, jlpt: None, common: Some(2235) });
        assert_eq!(place('鴉'), Place::default());
        assert!(is_joyo('海') && !is_joyo('嘘'));
    }

    #[test]
    fn only_kanji_are_taken_out_of_a_text() {
        assert_eq!(kanji_in("人々は、ケチな𠮟り方をした。人ABC１").collect::<String>(), "人叱方人");
        assert_eq!(only_kanji("海"), Some('海'));
        assert_eq!(only_kanji("頰"), Some('頬'));
        assert_eq!([only_kanji(""), only_kanji("海に"), only_kanji("う"), only_kanji("海海")], [None; 4]);
    }
}
