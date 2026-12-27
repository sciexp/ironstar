//! A small table of our own, as an application would describe one: how many there were on each
//! of three days. The tests use it, and `examples/first_table.rs`.

use ironstar_run::{
    Column, DataSet, Day, Download, InUnit, Kind, Layout, Licence, Refused, Shape, SourceFile,
    Unreadable, accept,
};

use ironstar_analytics_infra::{Stored, Take};

pub const DAYS: &str = "days";

const FILE: &str = "day,count\n1,100\n2,200\n3,300\n";

pub struct DayCount {
    day: u32,
    count: u32,
}

struct ThreeDays;

impl Shape for ThreeDays {
    type Row = DayCount;
    type Key = u32;

    fn layout(&self) -> Layout {
        let column = |name: &str, unit: &str, meaning: &str| Column {
            name: name.to_owned(),
            kind: Kind::WholeNumber,
            unit: Some(InUnit::Unit(unit.to_owned())),
            meaning: meaning.to_owned(),
        };
        Layout {
            version: 1,
            columns: vec![
                column("day", "day of the month", "the day that was counted on"),
                column("count", "things", "how many there were"),
            ],
            key: vec!["day".to_owned()],
        }
    }

    fn key(&self, row: &DayCount) -> u32 {
        row.day
    }

    fn expected(&self) -> Option<Vec<u32>> {
        Some(vec![1, 2, 3])
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<DayCount>, Unreadable> {
        let no_names = || Unreadable::NoColumn("day,count".to_owned());
        let [text] = texts else {
            return Err(no_names());
        };
        let rows = text.strip_prefix("day,count\n").ok_or_else(no_names)?;
        let read = |(line, text): (usize, &str)| {
            let cells = text.split_once(',');
            let row = cells.and_then(|(day, count)| {
                Some(DayCount {
                    day: day.parse().ok()?,
                    count: count.parse().ok()?,
                })
            });
            row.ok_or_else(|| Unreadable::Cell {
                line,
                text: text.to_owned(),
            })
        };
        (2..).zip(rows.lines()).map(read).collect()
    }
}

/// `whom` is asked when something is wrong with the data.
pub fn days(whom: &str) -> Result<DataSet<DayCount>, Refused<u32>> {
    let source = SourceFile {
        origin: "made up for ironstar".to_owned(),
        checksum: "9eb1eb22c501cee77363e4e285e87106223a3ce0c9cf92c6284a1b2efbe08c2b".to_owned(),
        licence: Some(Licence::Stated("CC0".to_owned())),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 26,
        }),
    };
    let arrived = [Download::new(FILE.to_owned())];
    accept(&ThreeDays, whom.to_owned(), vec![source], &arrived)
}

impl Stored for DayCount {
    fn column(name: &str) -> Option<Take<Self>> {
        match name {
            "day" => Some(Take::Whole(|row| row.day)),
            "count" => Some(Take::Whole(|row| row.count)),
            _ => None,
        }
    }
}
