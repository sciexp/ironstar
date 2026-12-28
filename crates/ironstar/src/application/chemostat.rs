//! The dataset that comes with ironstar: algae and the rotifers that eat them, counted about once
//! a day in ten chemostats. `datasets/chemostat/README.md` names the authors and the license.
//!
//! It is brought in as any other dataset is, so it is also the example for one of your own.

use ironstar_analytics_infra::{Stored, Tables, Take};
use ironstar_run::{
    Column, DataRef, DataSet, Day, Download, InUnit, Kind, Layout, License, Refused, Shape,
    SourceFile, Unreadable, accept,
};

use super::data::{DataLog, let_be_used};

/// The name of the dataset, and of its table in SQL.
pub const CHEMOSTAT: &str = "chemostat";

/// The experiments, each with its file as the authors published it and the file's SHA-256.
const FILES: [(&str, &str, &str); 10] = [
    (
        "C1",
        include_str!("../../datasets/chemostat/C1.csv"),
        "93c7a7ad0833e5195b75050baa8f655fb73222008d322488efdcae0f41662a5e",
    ),
    (
        "C2",
        include_str!("../../datasets/chemostat/C2.csv"),
        "c27dcbef59b2033e2d87cc4ee1abc00fbddc6eff22d7d5aaa621f97d16c16494",
    ),
    (
        "C3",
        include_str!("../../datasets/chemostat/C3.csv"),
        "735c9237fcdff40711f85324260ac8f1b2cba3cf6dac7d50c23d968ee709bc59",
    ),
    (
        "C4",
        include_str!("../../datasets/chemostat/C4.csv"),
        "f3b8d8035a9bf8313a85def163cecce7106023b764d90499305cd64ab5673cd5",
    ),
    (
        "C5",
        include_str!("../../datasets/chemostat/C5.csv"),
        "136431bf3ef6081af7232938ebcfd84384f0fadbdb5fc770d3bd6b376665943c",
    ),
    (
        "C6",
        include_str!("../../datasets/chemostat/C6.csv"),
        "222a6961391876d0d07803b88220565ed064fd393e14b395d159aa8f5145aed7",
    ),
    (
        "C7",
        include_str!("../../datasets/chemostat/C7.csv"),
        "07c8ef4f1f075b05d2c8fa28e9b1602ea8302694749a5f14a45118f9c6de3f44",
    ),
    (
        "C8",
        include_str!("../../datasets/chemostat/C8.csv"),
        "3bd7afd6b42791ae20b8f94625d45bbcb38e87294dff6448c6b3ac794755888e",
    ),
    (
        "C9",
        include_str!("../../datasets/chemostat/C9.csv"),
        "d6fedb478990f83a9e433b8a172f0dfc8a97956e3daa5833dca0bc6e27e5b943",
    ),
    (
        "C10",
        include_str!("../../datasets/chemostat/C10.csv"),
        "1a1fe04e70e2fb5367d47cb5e1d0176b3654b84d558adaf2bde734c5c923b4b9",
    ),
];

/// The experiments by name, in the order of the files.
pub fn experiments() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(name, ..)| *name)
}

const HEADER: &str = "time (days), algae (10^6 cells/ml), rotifers (animals/ml), egg-ratio, \
                      eggs (per ml), dead animals (per ml), external medium (mu mol N / l)";

/// What was counted in one sample. A count that is not in the file is `None`.
pub struct Sample {
    experiment: &'static str,
    day: f64,
    algae: Option<f64>,
    rotifers: Option<f64>,
    egg_ratio: Option<f64>,
    eggs: Option<f64>,
    dead: Option<f64>,
    nitrogen: Option<f64>,
}

struct Chemostats;

impl Shape for Chemostats {
    type Row = Sample;
    type Key = String;

    fn layout(&self) -> Layout {
        let column = |name: &str, kind: Kind, unit: Option<&str>, meaning: &str| Column {
            name: name.to_owned(),
            kind,
            unit: Some(unit.map_or(InUnit::None, |unit| InUnit::Unit(unit.to_owned()))),
            meaning: meaning.to_owned(),
        };
        let number = |name, unit, meaning| column(name, Kind::Decimal, Some(unit), meaning);
        Layout {
            version: 1,
            columns: vec![
                column(
                    "experiment",
                    Kind::Text,
                    None,
                    "the chemostat, by the name of its file",
                ),
                number("day", "days", "time since the first sample"),
                number(
                    "algae",
                    "10⁶ cells/ml",
                    "density of the prey, a single-celled alga",
                ),
                number(
                    "rotifers",
                    "animals/ml",
                    "density of the predator, a rotifer",
                ),
                number("egg_ratio", "eggs/animal", "eggs for each rotifer"),
                number("eggs", "eggs/ml", "density of the rotifers' eggs"),
                number("dead", "animals/ml", "density of dead rotifers"),
                number(
                    "nitrogen",
                    "µmol N/l",
                    "nitrogen in the medium that flows in",
                ),
            ],
            key: vec!["experiment".to_owned(), "day".to_owned()],
        }
    }

    fn key(&self, row: &Sample) -> String {
        format!("{} on day {}", row.experiment, row.day)
    }

    fn expected(&self) -> Option<Vec<String>> {
        None
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<Sample>, Unreadable> {
        let mut rows = Vec::new();
        for ((experiment, ..), text) in FILES.iter().zip(texts) {
            let mut lines = text.lines();
            if lines.next() != Some(HEADER) {
                return Err(Unreadable::NoColumn(HEADER.to_owned()));
            }
            for (line, text) in (2..).zip(lines) {
                rows.push(sample(experiment, text).ok_or_else(|| Unreadable::Cell {
                    line,
                    text: text.to_owned(),
                })?);
            }
        }
        Ok(rows)
    }
}

fn sample(experiment: &'static str, line: &str) -> Option<Sample> {
    let cells: Option<Vec<f64>> = line.split(',').map(|cell| cell.parse().ok()).collect();
    let [day, counts @ ..]: [f64; 7] = cells?.try_into().ok()?;
    let [algae, rotifers, egg_ratio, eggs, dead, nitrogen] =
        counts.map(|count| (!count.is_nan()).then_some(count));
    day.is_finite().then_some(Sample {
        experiment,
        day,
        algae,
        rotifers,
        egg_ratio,
        eggs,
        dead,
        nitrogen,
    })
}

impl Stored for Sample {
    fn column(name: &str) -> Option<Take<Self>> {
        Some(match name {
            "experiment" => Take::Text(|row| Some(row.experiment.to_owned())),
            "day" => Take::Decimal(|row| Some(row.day)),
            "algae" => Take::Decimal(|row| row.algae),
            "rotifers" => Take::Decimal(|row| row.rotifers),
            "egg_ratio" => Take::Decimal(|row| row.egg_ratio),
            "eggs" => Take::Decimal(|row| row.eggs),
            "dead" => Take::Decimal(|row| row.dead),
            "nitrogen" => Take::Decimal(|row| row.nitrogen),
            _ => return None,
        })
    }
}

fn chemostats() -> Result<DataSet<Sample>, Refused<String>> {
    let source = |(experiment, _, checksum): &(&str, &str, &str)| SourceFile {
        origin: format!(
            "{experiment}.csv of Blasius, Fussmann, Gaedke and Weithoff, Time series of \
             long-term experimental predator-prey cycles, figshare 2019, \
             https://doi.org/10.6084/m9.figshare.10045976.v1"
        ),
        checksum: (*checksum).to_owned(),
        license: Some(License::Stated("CC BY 4.0".to_owned())),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 28,
        }),
    };
    let arrived = FILES.map(|(_, text, _)| Download::new(text.to_owned()));
    let whom = "whoever maintains ironstar".to_owned();
    accept(
        &Chemostats,
        whom,
        FILES.iter().map(source).collect(),
        &arrived,
    )
}

/// Makes the dataset usable, unless its newest version already is what this program brings.
///
/// # Errors
///
/// As [`let_be_used`].
pub async fn bring_in(tables: &Tables, log: &DataLog) -> Result<DataRef, String> {
    let set = chemostats().map_err(|refused| refused.to_string())?;
    let_be_used(tables, log, CHEMOSTAT, &set).await
}
