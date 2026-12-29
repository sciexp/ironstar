//! The third dataset that comes with ironstar: bacteria and the single-celled animal that eats them,
//! undisturbed and under two kinds of disturbance. `datasets/disturbances/README.md` names the
//! authors and the license.
//!
//! It is the example for a published file that is accepted with a correction. As published it is
//! refused, because one label stands for two flasks. [`CORRECTION`] says what is read otherwise, and with it the file is
//! accepted. The file itself stays as it was published.

use ironstar_analytics_infra::{Stored, Take};
use ironstar_run::{
    DataSet, Day, Description, Download, Kind, Layout, License, Refused, Shape, SourceFile,
    Unreadable, accept,
};

use super::data::column;
use super::ingestion::{Source, accepted};

/// The name of the dataset, and of its table in SQL.
pub const DISTURBANCES: &str = "disturbances";

const FILE: &str = include_str!("../../datasets/disturbances/disturbance_treatments.csv");
const CHECKSUM: &str = "5f229e905d53f3e25337ddb137466bf059948de4e108d78298de530382368f43";

const HEADER: &str =
    "sample_id;day;daily_treatment;group ;trophic_level;replicates;count[cells/mL]";

/// A label that is read otherwise than it stands in the file.
struct Correction {
    /// The samples of one flask, of the bacteria and of the predator.
    samples: [&'static str; 2],
    through_day: u32,
    says: u32,
    is: u32,
}

/// In the group pulse the samples P3B and P3P are `r2` on every day. P5B and P5P are `r2` on the
/// days 0 to 8 too, and `r3` from day 9 on, and no other sample is `r3` before that.
const CORRECTION: Correction = Correction {
    samples: ["P5B", "P5P"],
    through_day: 8,
    says: 2,
    is: 3,
};

impl Correction {
    fn of(&self, row: &Counted) -> bool {
        self.samples.contains(&row.sample.as_str())
            && row.day <= self.through_day
            && row.replicate == self.says
    }
}

/// What was counted of one of the two in one flask on one day.
#[derive(Debug)]
pub struct Counted {
    treatment: String,
    level: String,
    replicate: u32,
    sample: String,
    day: u32,
    dilution: Option<f64>,
    cells: Option<f64>,
}

struct Disturbances {
    correction: Option<&'static Correction>,
}

impl Shape for Disturbances {
    type Row = Counted;
    type Key = String;

    fn layout(&self) -> Layout {
        Layout {
            version: 1,
            columns: vec![
                column(
                    "treatment",
                    Kind::Text,
                    None,
                    "control: diluted tenfold each day. press: like it, but more strongly for some \
                     days. pulse: like it, but once very strongly",
                ),
                column(
                    "level",
                    Kind::Text,
                    None,
                    "prey: the bacterium Escherichia coli JM109. predator: the single-celled \
                     animal Tetrahymena pyriformis",
                ),
                column(
                    "replicate",
                    Kind::WholeNumber,
                    None,
                    "1, 2 or 3 of the three flasks of a treatment, in the file r1 to r3. One label \
                     is corrected: in the group pulse the samples P5B and P5P are r2 in the file on \
                     the days 0 to 8, as P3B and P3P are, and r3 afterwards. Here they are 3 on all \
                     days",
                ),
                column(
                    "sample",
                    Kind::Text,
                    None,
                    "the name of the sample in the file. On the days 0 to 22 the press has the \
                     samples of the control, because its flasks were filled from them only then",
                ),
                column(
                    "day",
                    Kind::WholeNumber,
                    Some("days"),
                    "the day of the experiment",
                ),
                column(
                    "dilution",
                    Kind::Decimal,
                    None,
                    "how many times the culture was diluted with fresh medium on this day: 10, 40 \
                     or 2500. Missing where the file has the community that a flask began with",
                ),
                column(
                    "cells",
                    Kind::Decimal,
                    Some("cells/ml"),
                    "density. Missing where the file has NA, for which it gives no reason",
                ),
            ],
            key: ["treatment", "level", "replicate", "day"]
                .map(str::to_owned)
                .into(),
        }
    }

    fn key(&self, row: &Counted) -> String {
        let Counted {
            treatment,
            level,
            day,
            replicate,
            ..
        } = row;
        format!("{treatment} {level} day {day} r{replicate}")
    }

    fn expected(&self) -> Option<Vec<String>> {
        None
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<Counted>, Unreadable> {
        let mut lines = texts.iter().flat_map(|text| text.lines());
        if lines.next() != Some(HEADER) {
            return Err(Unreadable::NoColumn(HEADER.to_owned()));
        }
        let read = |(line, text): (usize, &str)| {
            let mut row = counted(text).ok_or_else(|| Unreadable::Cell {
                line,
                text: text.to_owned(),
            })?;
            if let Some(correction) = self.correction.filter(|correction| correction.of(&row)) {
                row.replicate = correction.is;
            }
            Ok(row)
        };
        (2..).zip(lines).map(read).collect()
    }
}

/// The file writes 3,55E+07, and `NA` where there is no count.
fn counted(line: &str) -> Option<Counted> {
    let cells: Vec<&str> = line.split(';').map(str::trim).collect();
    let [sample, day, dilution, treatment, level, replicate, cells] = cells.as_slice() else {
        return None;
    };
    let dilution = match *dilution {
        "starter_community" => None,
        dilution => Some(dilution.strip_suffix("X_dilution")?.parse().ok()?),
    };
    let cells = match *cells {
        "NA" => None,
        cells => Some(cells.replace(',', ".").parse().ok()?),
    };
    Some(Counted {
        treatment: (*treatment).to_owned(),
        level: (*level).to_owned(),
        replicate: replicate.strip_prefix('r')?.parse().ok()?,
        sample: (*sample).to_owned(),
        day: day.parse().ok()?,
        dilution,
        cells,
    })
}

impl Stored for Counted {
    fn column(name: &str) -> Option<Take<Self>> {
        Some(match name {
            "treatment" => Take::Text(|row| Some(row.treatment.clone())),
            "level" => Take::Text(|row| Some(row.level.clone())),
            "replicate" => Take::Whole(|row| row.replicate),
            "sample" => Take::Text(|row| Some(row.sample.clone())),
            "day" => Take::Whole(|row| row.day),
            "dilution" => Take::Decimal(|row| row.dilution),
            "cells" => Take::Decimal(|row| row.cells),
            _ => return None,
        })
    }
}

fn described() -> Description {
    let source = SourceFile {
        origin:
            "disturbance_treatments.csv of Karakoç, Singer, Johst, Harms and Chatzinotas, Data \
                 from: Transient recovery dynamics of a predator–prey system under press and pulse \
                 disturbances, Dryad, https://doi.org/10.5061/dryad.1gq66, taken from \
                 https://zenodo.org/records/4980239"
                .to_owned(),
        checksum: CHECKSUM.to_owned(),
        license: Some(License::Stated(
            "Creative Commons Zero v1.0 Universal (CC0 1.0)".to_owned(),
        )),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 28,
        }),
    };
    Description {
        owner: "whoever maintains ironstar".to_owned(),
        files: vec![source],
        layout: Disturbances { correction: None }.layout(),
    }
}

fn read_with(correction: Option<&'static Correction>) -> Result<DataSet<Counted>, Refused<String>> {
    let Description { owner, files, .. } = described();
    let arrived = [Download::new(FILE.to_owned())];
    accept(&Disturbances { correction }, owner, files, &arrived)
}

/// The file read as it was published, which is refused.
///
/// # Errors
///
/// Always: with the keys that stand there twice.
pub fn as_published() -> Result<DataSet<Counted>, Refused<String>> {
    read_with(None)
}

pub const SOURCE: Source = Source {
    name: DISTURBANCES,
    description: described,
    read: || accepted(read_with(Some(&CORRECTION))),
};

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;

    /// The count, by the key that the row has in the table.
    fn cells(rows: &[Counted], key: &str) -> Vec<Option<f64>> {
        let shape = Disturbances { correction: None };
        let found = rows.iter().filter(|row| shape.key(row) == key);
        found.map(|row| row.cells).collect()
    }

    /// The expected values are typed from the file.
    #[test]
    fn the_correction_moves_eighteen_rows_and_changes_no_count() {
        let set = read_with(Some(&CORRECTION)).expect("accepted");
        let rows = set.rows();
        assert_eq!(rows.len(), 660);
        let published = Disturbances { correction: None }.read(&[FILE]);
        let published = published.expect("it can be read");
        let mut moved = 0;
        for (row, before) in rows.iter().zip(&published) {
            assert_eq!((&row.sample, row.day), (&before.sample, before.day));
            assert_eq!(row.cells, before.cells);
            moved += u32::from(row.replicate != before.replicate);
        }
        assert_eq!(moved, 18);
        // Each sample of the group pulse has one label now.
        for (sample, replicate) in [("P2P", 1), ("P3P", 2), ("P5P", 3), ("P3B", 2), ("P5B", 3)] {
            let mut of = rows.iter().filter(|row| row.sample == sample);
            assert!(of.all(|row| row.replicate == replicate), "{sample}");
        }

        assert_eq!(cells(rows, "control prey day 0 r1"), [Some(35_500_000.0)]);
        assert_eq!(cells(rows, "pulse prey day 1 r2"), [Some(949_000.0)]);
        assert_eq!(cells(rows, "pulse prey day 1 r3"), [Some(2_270_000.0)]);
        assert_eq!(cells(rows, "pulse predator day 16 r3"), [Some(1146.0)]);
        assert_eq!(cells(rows, "press prey day 27 r1"), [Some(423_000_000.0)]);
        assert_eq!(cells(rows, "pulse prey day 30 r1"), [None]);
        assert_eq!(rows.iter().filter(|row| row.cells.is_none()).count(), 9);

        let days = |treatment: &str, dilution: f64| {
            let of = rows.iter().filter(|row| row.treatment == treatment);
            let of = of.filter(|row| row.dilution == Some(dilution));
            let mut days: Vec<u32> = of.map(|row| row.day).collect();
            days.sort_unstable();
            days.dedup();
            days
        };
        assert_eq!(days("press", 40.0), (23..=31).collect::<Vec<_>>());
        assert_eq!(days("pulse", 2500.0), [15]);
        assert!(days("control", 40.0).is_empty());
    }

    /// The README beside the file lists these numbers, and the table keeps them.
    #[test]
    fn numbers_that_occur_twice_are_kept() {
        let set = read_with(Some(&CORRECTION)).expect("accepted");
        let of = |treatment: &str, level: &str, day: u32| {
            [1, 2, 3].map(|replicate| {
                let key = format!("{treatment} {level} day {day} r{replicate}");
                cells(set.rows(), &key).first().copied().flatten()
            })
        };
        assert_eq!(of("pulse", "prey", 25), of("pulse", "prey", 26));
        assert_eq!(of("pulse", "predator", 23), of("pulse", "predator", 26));
        let fifth = of("pulse", "predator", 29)[2];
        assert_eq!(fifth, Some(51_739.130_43));
        assert_eq!(fifth, of("pulse", "predator", 30)[2]);
        assert_eq!(of("press", "prey", 26)[..2], of("control", "prey", 26)[..2]);
        for day in 0..=22 {
            for level in ["prey", "predator"] {
                assert_eq!(of("press", level, day), of("control", level, day));
            }
        }
        // The first two flasks of the pulse differ by less than 1 in 500 from day 22 on.
        let apart = |day| match of("pulse", "prey", day) {
            [Some(one), Some(other), _] => Some((one / other - 1.0).abs()),
            _ => None,
        };
        assert!((22..=31).filter_map(apart).all(|apart| apart < 0.002));
        assert_eq!((22..=31).filter_map(apart).count(), 9);
        let equal = (22..=31).filter_map(apart).filter(|apart| *apart == 0.0);
        assert_eq!(equal.count(), 5);
        assert!((1..=21).filter_map(apart).all(|apart| apart > 0.06));
    }
}
