//! The hare and lynx pelts, the first two data sets.
//!
//! Follows `spec/Ironstar/Pelts.lean`. The numbers stay where they are published,
//! because neither file states terms for them.

mod fit;

pub use fit::{CHAINS, DRAWS, Draw, PARAMETERS, is_a_fit};

use ironstar_run::{
    Cell, Column, Day, InUnit, Kind, Layout, Licence, Shape, SourceFile, Unreadable, filled_in,
};
use serde::{Deserialize, Serialize};

/// Never negative, and never "not a number".
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize)]
pub struct ThousandPelts(f64);

impl ThousandPelts {
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }

    /// No sign, at most three places.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let plain = match text.split_once('.') {
            None => digits(text),
            Some((whole, part)) => digits(whole) && digits(part) && part.len() <= 3,
        };
        if plain {
            text.parse().ok().map(Self)
        } else {
            None
        }
    }
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    NotRecorded,
    Illegible,
}

pub type Pelts = Cell<Why, ThousandPelts>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PeltYear {
    pub year: u32,
    pub hare: Pelts,
    pub lynx: Pelts,
}

#[must_use]
pub fn pelt_layout() -> Layout {
    let column = |name: &str, kind, unit: &str, meaning: &str| Column {
        name: name.to_owned(),
        kind,
        unit: Some(InUnit::Unit(unit.to_owned())),
        meaning: meaning.to_owned(),
    };
    Layout {
        version: 1,
        columns: vec![
            column(
                "year",
                Kind::WholeNumber,
                "calendar year",
                "the year the pelts are counted for",
            ),
            column(
                "hare",
                Kind::Decimal,
                "thousand pelts",
                "pelts of snowshoe hares, Hudson's Bay Company",
            ),
            column(
                "lynx",
                Kind::Decimal,
                "thousand pelts",
                "pelts of lynxes, Hudson's Bay Company",
            ),
        ],
        key: vec!["year".to_owned()],
    }
}

/// What a text without a number means, such as "?" for illegible.
pub type Marks = &'static [(&'static str, Why)];

/// An empty place without a mark for it is refused: nobody has said why it is empty.
#[must_use]
pub fn read_cell(marks: Marks, text: &str) -> Option<Pelts> {
    match marks.iter().find(|(mark, _)| *mark == text) {
        Some((_, why)) => Some(Cell::Missing(*why)),
        None => ThousandPelts::read(text).map(Cell::Value),
    }
}

fn row(marks: Marks, line: usize, [year, hare, lynx]: [&str; 3]) -> Result<PeltYear, Unreadable> {
    let bad = |text: &str| Unreadable::Cell {
        line,
        text: text.to_owned(),
    };
    Ok(PeltYear {
        year: Some(year)
            .filter(|y| digits(y))
            .and_then(|y| y.parse().ok())
            .ok_or_else(|| bad(year))?,
        hare: read_cell(marks, hare).ok_or_else(|| bad(hare))?,
        lynx: read_cell(marks, lynx).ok_or_else(|| bad(lynx))?,
    })
}

/// The lines that hold something, with their numbers in the file.
fn lines_of(text: &str) -> impl Iterator<Item = (usize, &str)> {
    (1..)
        .zip(text.split('\n'))
        .filter(|(_, line)| filled_in(line) && !line.starts_with('#'))
}

fn trimmed(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\r', '\n'])
}

/// Commas, and a line with the names of the columns, in any order.
pub fn read_named(marks: Marks, text: &str) -> Result<Vec<PeltYear>, Unreadable> {
    let mut lines = lines_of(text);
    let head = lines.next().map_or("", |(_, head)| head);
    let names: Vec<&str> = head.split(',').map(trimmed).collect();
    let place = |name: &str| {
        names
            .iter()
            .position(|n| *n == name)
            .ok_or_else(|| Unreadable::NoColumn(name.to_owned()))
    };
    let (year, hare, lynx) = (place("Year")?, place("Hare")?, place("Lynx")?);
    lines
        .map(|(n, line)| {
            let cells: Vec<&str> = line.split(',').map(trimmed).collect();
            match (cells.get(year), cells.get(hare), cells.get(lynx)) {
                (Some(y), Some(h), Some(l)) if cells.len() == names.len() => {
                    row(marks, n, [y, h, l])
                }
                _ => Err(Unreadable::Cell {
                    line: n,
                    text: line.to_owned(),
                }),
            }
        })
        .collect()
}

/// Spaces, no names: year, hare, lynx.
pub fn read_spaced(marks: Marks, text: &str) -> Result<Vec<PeltYear>, Unreadable> {
    lines_of(text)
        .map(|(n, line)| {
            let cells: Vec<&str> = line
                .split(' ')
                .map(trimmed)
                .filter(|c| !c.is_empty())
                .collect();
            match cells.as_slice() {
                [y, h, l] => row(marks, n, [y, h, l]),
                _ => Err(Unreadable::Cell {
                    line: n,
                    text: line.to_owned(),
                }),
            }
        })
        .collect()
}

pub type Reader = fn(Marks, &str) -> Result<Vec<PeltYear>, Unreadable>;

/// One row for every year from `first` to `last`, from one file.
#[derive(Clone, Copy, Debug)]
pub struct PeltShape {
    pub first: u32,
    pub last: u32,
    pub marks: Marks,
    pub read: Reader,
}

impl Shape for PeltShape {
    type Row = PeltYear;
    type Key = u32;

    fn layout(&self) -> Layout {
        pelt_layout()
    }

    fn key(&self, row: &PeltYear) -> u32 {
        row.year
    }

    fn expected(&self) -> Option<Vec<u32>> {
        Some((self.first..=self.last).collect())
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<PeltYear>, Unreadable> {
        match texts {
            [text] => (self.read)(self.marks, text),
            _ => Err(Unreadable::NoColumn("Year".to_owned())),
        }
    }
}

/// No value is missing in either file, so no mark is explained.
#[must_use]
pub fn years_21() -> PeltShape {
    PeltShape {
        first: 1900,
        last: 1920,
        marks: &[],
        read: read_named,
    }
}

#[must_use]
pub fn years_91() -> PeltShape {
    PeltShape {
        first: 1845,
        last: 1935,
        marks: &[],
        read: read_spaced,
    }
}

pub const YEARS_21: &str = "pelts-1900-1920";
pub const YEARS_91: &str = "pelts-1845-1935";

fn source(origin: &str, checksum: &str) -> SourceFile {
    SourceFile {
        origin: origin.to_owned(),
        checksum: checksum.to_owned(),
        licence: Some(Licence::NoneStated),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 24,
        }),
    }
}

#[must_use]
pub fn years_21_file() -> SourceFile {
    source(
        "https://github.com/stan-dev/example-models, commit e5b7d9e2e9ecc375805c7e49e4a4d4c1882b5e3b, knitr/lotka-volterra/hudson-bay-lynx-hare.csv",
        "66d3b24d30221a5654ab48cc461ea1d3f725f8f5719016f702cfb56610b4ee63",
    )
}

#[must_use]
pub fn years_91_file() -> SourceFile {
    source(
        "https://github.com/pyro-ppl/datasets, commit 40fb5134e7febf7c9ba82efd9df5b9b4503e9397, LynxHare.txt",
        "47d957b8eb72d772d87a514e9afc8be03586eb314c49a8ae0a4adcbe58b2164f",
    )
}
