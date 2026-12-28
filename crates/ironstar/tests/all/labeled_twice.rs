//! A published file with a mistake in its labels, and what `accept` says to it.
//!
//! Bacteria and a predator, counted daily while some bottles were diluted: Karakoç and others,
//! 2017, <https://doi.org/10.5061/dryad.1gq66>, under CC0 1.0, unchanged. In the group "pulse" two
//! bottles have the label `r2` on the days 0 to 8.

use ironstar_run::{
    Column, Day, Download, InUnit, Kind, Layout, License, Refused, Shape, SourceFile, Unreadable,
    accept,
};

const FILE: &str = include_str!("disturbance_treatments.csv");
const HEADER: &str =
    "sample_id;day;daily_treatment;group ;trophic_level;replicates;count[cells/mL]";

#[expect(dead_code, reason = "no row comes out")]
struct Counted {
    group: String,
    level: String,
    day: u32,
    replicate: String,
    count: Option<f64>,
}

struct Disturbed;

impl Shape for Disturbed {
    type Row = Counted;
    type Key = String;

    fn layout(&self) -> Layout {
        let column = |name: &str, kind: Kind, unit: InUnit, meaning: &str| Column {
            name: name.to_owned(),
            kind,
            unit: Some(unit),
            meaning: meaning.to_owned(),
        };
        let unit = |unit: &str| InUnit::Unit(unit.to_owned());
        let columns = vec![
            column("group", Kind::Text, InUnit::None, "how it was disturbed"),
            column("level", Kind::Text, InUnit::None, "prey or predator"),
            column("day", Kind::WholeNumber, unit("days"), "since the start"),
            column("replicate", Kind::Text, InUnit::None, "which bottle"),
            column("count", Kind::Decimal, unit("cells/ml"), "density"),
        ];
        let key = ["group", "level", "day", "replicate"];
        Layout {
            version: 1,
            columns,
            key: key.map(str::to_owned).into(),
        }
    }

    fn key(&self, row: &Counted) -> String {
        let Counted {
            group,
            level,
            day,
            replicate,
            ..
        } = row;
        format!("{group} {level} day {day} {replicate}")
    }

    fn expected(&self) -> Option<Vec<String>> {
        None
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<Counted>, Unreadable> {
        let mut lines = texts.iter().flat_map(|text| text.lines());
        if lines.next().map(|line| line.trim_start_matches('\u{feff}')) != Some(HEADER) {
            return Err(Unreadable::NoColumn(HEADER.to_owned()));
        }
        let read = |(line, text): (usize, &str)| {
            counted(text).ok_or_else(|| Unreadable::Cell {
                line,
                text: text.to_owned(),
            })
        };
        (2..).zip(lines).map(read).collect()
    }
}

/// The file writes 3,55E+07, and `NA` where nothing was counted.
fn counted(line: &str) -> Option<Counted> {
    let cells: Vec<&str> = line.split(';').map(str::trim).collect();
    let [_, day, _, group, level, replicate, count] = cells.as_slice() else {
        return None;
    };
    let count = match *count {
        "NA" => None,
        count => Some(count.replace(',', ".").parse().ok()?),
    };
    Some(Counted {
        group: (*group).to_owned(),
        level: (*level).to_owned(),
        day: day.parse().ok()?,
        replicate: (*replicate).to_owned(),
        count,
    })
}

#[test]
fn a_file_that_labels_two_bottles_alike_is_refused_with_their_names() {
    let source = SourceFile {
        origin: "https://doi.org/10.5061/dryad.1gq66, disturbance_treatments.csv".to_owned(),
        checksum: "5f229e905d53f3e25337ddb137466bf059948de4e108d78298de530382368f43".to_owned(),
        license: Some(License::Stated("CC0 1.0".to_owned())),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 28,
        }),
    };
    let arrived = [Download::new(FILE.to_owned())];
    let refused = accept(&Disturbed, "somebody".to_owned(), vec![source], &arrived);
    let refused = refused.err();
    let Some(Refused::Twice(keys)) = &refused else {
        assert!(refused.is_some(), "it was accepted");
        return assert_eq!(refused, Some(Refused::Twice(Vec::new())));
    };
    let mut named: Vec<String> = (0..9)
        .flat_map(|day| ["prey", "predator"].map(|level| format!("pulse {level} day {day} r2")))
        .collect();
    let mut said = keys.clone();
    named.sort();
    said.sort();
    assert_eq!(said, named);
    let words = Refused::Twice(keys.clone()).to_string();
    assert!(
        words.starts_with("there twice: pulse predator day 0 r2, pulse prey day 0 r2, "),
        "{words}"
    );
}
