//! The second dataset that comes with ironstar: eight green algae, each alone and with each of the
//! others, three bottles each. `datasets/algae_pairs/README.md` names the authors and the license,
//! and says how the layout of the two files was found and checked.
//!
//! It is the example for a table whose columns repeat their names: which bottle a count belongs to
//! follows from its place in the line.

use ironstar_analytics_infra::{Stored, Tables, Take};
use ironstar_run::{
    DataRef, DataSet, Day, Download, Kind, Layout, License, Refused, Shape, SourceFile, Unreadable,
    accept,
};

use super::data::{DataLog, column, let_be_used};

/// The name of the dataset, and of its table in SQL.
pub const ALGAE_PAIRS: &str = "algae_pairs";

/// The two files as the authors published them, each with its name and its SHA-256.
const FILES: [(&str, &str, &str); 2] = [
    (
        "Competition monocultures.csv",
        include_str!("../../datasets/algae_pairs/monocultures.csv"),
        "b63a4badd4123c3a3aa3a227cf54d6a6ad97badc33346057a3d3971d2303e415",
    ),
    (
        "Competition bicultures.csv",
        include_str!("../../datasets/algae_pairs/bicultures.csv"),
        "30d4b8d7f84d4f68549832fc996991eb3231d7888ec800ef5ed037352d7c707f",
    ),
];

/// The algae by genus, in the order of the files, each with its three letters there.
const SPECIES: [(&str, &str); 8] = [
    ("chl", "Chlorella"),
    ("clo", "Closteriopsis"),
    ("cos", "Cosmarium"),
    ("pan", "Pandorina"),
    ("sce", "Scenedesmus"),
    ("sel", "Selenastrum"),
    ("sta", "Staurastrum"),
    ("tet", "Tetraedron"),
];

const BOTTLES_EACH: usize = 3;

/// The algae by genus, in the order of the files.
pub fn species() -> impl Iterator<Item = &'static str> {
    SPECIES.iter().map(|(_, name)| *name)
}

/// One column of counts: whose they are, and from which bottle.
struct Series {
    letters: &'static str,
    species: &'static str,
    partner: Option<&'static str>,
    bottle: u32,
}

/// The columns of the first file.
fn alone() -> impl Iterator<Item = Series> {
    let bottles = SPECIES
        .iter()
        .flat_map(|one| std::iter::repeat_n(one, BOTTLES_EACH));
    (1..)
        .zip(bottles)
        .map(|(bottle, (letters, species))| Series {
            letters,
            species,
            partner: None,
            bottle,
        })
}

/// The columns of the second file, which come after those of the first: two for each bottle.
fn together() -> impl Iterator<Item = Series> {
    let pairs = SPECIES.iter().enumerate().flat_map(|(place, first)| {
        let later = SPECIES.iter().skip(place + 1);
        later.map(move |second| (first, second))
    });
    let bottles = pairs.flat_map(|pair| std::iter::repeat_n(pair, BOTTLES_EACH));
    (25..).zip(bottles).flat_map(|(bottle, (first, second))| {
        [(first, second), (second, first)].map(|((letters, species), (_, partner))| Series {
            letters,
            species,
            partner: Some(partner),
            bottle,
        })
    })
}

/// What was counted of one species in one bottle on one day.
pub struct Counted {
    species: &'static str,
    partner: Option<&'static str>,
    bottle: u32,
    day: u32,
    cells: Option<f64>,
}

struct AlgaePairs;

impl Shape for AlgaePairs {
    type Row = Counted;
    type Key = String;

    fn layout(&self) -> Layout {
        Layout {
            version: 1,
            columns: vec![
                column(
                    "species",
                    Kind::Text,
                    None,
                    "the green alga that was counted, by genus. The files have only three letters \
                     for it, chl to tet. That they stand for these names is inferred: the authors' \
                     sheet of parameters has eight species in the same order, with the same first \
                     letters",
                ),
                column(
                    "partner",
                    Kind::Text,
                    None,
                    "the other alga in the same bottle, by genus. Missing where the counted one \
                     grew alone",
                ),
                column(
                    "bottle",
                    Kind::WholeNumber,
                    None,
                    "the number of the bottle: 1 to 24 hold one species, 25 to 108 two. The files \
                     do not state it. It follows from the place of the column, and for 25 to 108 \
                     the authors' sheet of parameters names the same two species",
                ),
                column(
                    "day",
                    Kind::WholeNumber,
                    Some("days"),
                    "the day of the experiment, from the column DOE. That DOE means this is \
                     inferred: it ends at 46, and the authors say that the algae grew for 46 days",
                ),
                column(
                    "cells",
                    Kind::Decimal,
                    Some("cells/ml"),
                    "density of the counted species. The table of pairs has every number one too \
                     high, and here the one is taken off, so a 1 there is a 0 here. That it is not \
                     a missing count is inferred: the other alga in the same bottle has a count on \
                     each of these days. 0 means that none was found in the sample, not that none \
                     was in the bottle",
                ),
            ],
            key: ["species", "bottle", "day"].map(str::to_owned).into(),
        }
    }

    fn key(&self, row: &Counted) -> String {
        format!(
            "{} in bottle {} on day {}",
            row.species, row.bottle, row.day
        )
    }

    fn expected(&self) -> Option<Vec<String>> {
        None
    }

    fn read(&self, texts: &[&str]) -> Result<Vec<Counted>, Unreadable> {
        type Count = fn(&str) -> Option<Option<f64>>;
        let single: Vec<Series> = alone().collect();
        let skipped = single.len();
        let both: Vec<Series> = alone().chain(together()).collect();
        // The second file repeats the counts of the first, on fewer days.
        let files: [(Vec<Series>, usize, Count); 2] =
            [(single, 0, count), (both, skipped, count_with_one_added)];
        let mut rows = Vec::new();
        for ((series, skipped, count), text) in files.iter().zip(texts) {
            let mut lines = text.lines();
            let letters: Vec<&str> = series.iter().map(|one| one.letters).collect();
            let header = format!("Modelday,DOE,Sample,{}", letters.join(","));
            if lines.next() != Some(header.as_str()) {
                return Err(Unreadable::NoColumn(header));
            }
            for (line, text) in (2..).zip(lines) {
                let counted = sample(text, series, *count).ok_or_else(|| Unreadable::Cell {
                    line,
                    text: text.to_owned(),
                })?;
                rows.extend(counted.into_iter().skip(*skipped));
            }
        }
        Ok(rows)
    }
}

fn sample(
    line: &str,
    series: &[Series],
    count: fn(&str) -> Option<Option<f64>>,
) -> Option<Vec<Counted>> {
    let cells: Vec<&str> = line.split(',').collect();
    let [_, day, _, counts @ ..] = cells.as_slice() else {
        return None;
    };
    if counts.len() != series.len() {
        return None;
    }
    let day = day.parse().ok()?;
    let counted = series.iter().zip(counts).map(|(one, cell)| {
        Some(Counted {
            species: one.species,
            partner: one.partner,
            bottle: one.bottle,
            day,
            cells: count(cell)?,
        })
    });
    counted.collect()
}

/// `None` is a cell that cannot be read, and `Some(None)` one that says that there is no count.
fn count(cell: &str) -> Option<Option<f64>> {
    match cell {
        "" | "NA" => Some(None),
        cell => cell.parse::<u32>().ok().map(|count| Some(count.into())),
    }
}

fn count_with_one_added(cell: &str) -> Option<Option<f64>> {
    let count = cell.parse::<u32>().ok()?.checked_sub(1)?;
    Some(Some(count.into()))
}

impl Stored for Counted {
    fn column(name: &str) -> Option<Take<Self>> {
        Some(match name {
            "species" => Take::Text(|row| Some(row.species.to_owned())),
            "partner" => Take::Text(|row| row.partner.map(str::to_owned)),
            "bottle" => Take::Whole(|row| row.bottle),
            "day" => Take::Whole(|row| row.day),
            "cells" => Take::Decimal(|row| row.cells),
            _ => return None,
        })
    }
}

fn algae_pairs() -> Result<DataSet<Counted>, Refused<String>> {
    let source = |(name, _, checksum): &(&str, &str, &str)| SourceFile {
        origin: format!(
            "{name} of Narwani, Bentlage, Alexandrou, Fritschie, Delwiche, Oakley and Cardinale, \
             Data from: Ecological interactions and coexistence are predicted by gene expression \
             similarity in freshwater green algae, Dryad, https://doi.org/10.5061/dryad.2959s, \
             taken from the archive at https://zenodo.org/records/4992336"
        ),
        checksum: (*checksum).to_owned(),
        license: Some(License::Stated(
            "Creative Commons Zero v1.0 Universal (CC0 1.0)".to_owned(),
        )),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 29,
        }),
    };
    let arrived = FILES.map(|(_, text, _)| Download::new(text.to_owned()));
    let whom = "whoever maintains ironstar".to_owned();
    accept(
        &AlgaePairs,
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
    let set = algae_pairs().map_err(|refused| refused.to_string())?;
    let_be_used(tables, log, ALGAE_PAIRS, &set).await
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "tests")]
mod tests {
    use super::*;

    /// One for each row with this key.
    fn cells(rows: &[Counted], species: &str, bottle: u32, day: u32) -> Vec<Option<f64>> {
        rows.iter()
            .filter(|row| (row.species, row.bottle, row.day) == (species, bottle, day))
            .map(|row| row.cells)
            .collect()
    }

    /// The expected values are typed from the files.
    #[test]
    fn each_count_gets_the_bottle_and_the_species_of_its_place() {
        let set = algae_pairs().expect("accepted");
        let rows = set.rows();
        assert_eq!(rows.len(), 18 * 24 + 13 * 168);

        // Line 2 of the first file begins `1,4,P1,20431,44840,12394,1227` and ends `316,356,236`.
        assert_eq!(cells(rows, "Chlorella", 1, 4), [Some(20431.0)]);
        assert_eq!(cells(rows, "Chlorella", 3, 4), [Some(12394.0)]);
        assert_eq!(cells(rows, "Closteriopsis", 4, 4), [Some(1227.0)]);
        assert_eq!(cells(rows, "Tetraedron", 24, 4), [Some(236.0)]);
        // The last line ends `729,,320`, and bottle 6 has `NA` on day 20.
        assert_eq!(cells(rows, "Tetraedron", 22, 46), [Some(729.0)]);
        assert_eq!(cells(rows, "Tetraedron", 23, 46), [None]);
        assert_eq!(cells(rows, "Closteriopsis", 6, 20), [None]);

        // In the second file the pairs begin with `7000,256,7098,358,5792,244,29031,47`, and the
        // last line ends `11670,24359`.
        assert_eq!(cells(rows, "Chlorella", 25, 4), [Some(6999.0)]);
        assert_eq!(cells(rows, "Closteriopsis", 25, 4), [Some(255.0)]);
        assert_eq!(cells(rows, "Closteriopsis", 27, 4), [Some(243.0)]);
        assert_eq!(cells(rows, "Cosmarium", 28, 4), [Some(46.0)]);
        assert_eq!(cells(rows, "Staurastrum", 108, 46), [Some(11669.0)]);
        assert_eq!(cells(rows, "Tetraedron", 108, 46), [Some(24358.0)]);
        // A 1 on day 46.
        assert_eq!(cells(rows, "Pandorina", 31, 46), [Some(0.0)]);

        let missing = |alone: bool| {
            let rows = rows.iter().filter(|row| row.partner.is_none() == alone);
            rows.filter(|row| row.cells.is_none()).count()
        };
        assert_eq!((missing(true), missing(false)), (6, 0));
        // Whoever counted a zero has looked at the sample: the other alga was found in it.
        let zeros = rows.iter().filter(|row| row.cells == Some(0.0));
        let beside = zeros.map(|row| {
            let partner = row.partner.expect("only in pairs");
            cells(rows, partner, row.bottle, row.day)
        });
        let mut beside: Vec<f64> = beside.flatten().flatten().collect();
        beside.sort_by(f64::total_cmp);
        assert_eq!((beside.len(), beside.first()), (27, Some(&8346.0)));
        let pairs = rows.iter().filter(|row| row.bottle == 108);
        let mut pairs: Vec<_> = pairs.map(|row| (row.species, row.partner)).collect();
        pairs.dedup();
        assert_eq!(
            pairs.first_chunk(),
            Some(&[
                ("Staurastrum", Some("Tetraedron")),
                ("Tetraedron", Some("Staurastrum"))
            ])
        );
    }

    /// Where both files have a count, the second has one more, and where the first has none, a 1.
    #[test]
    fn the_second_file_repeats_the_first_with_one_added() {
        let numbers = |text: &'static str| {
            let lines = text.lines().skip(1);
            lines.map(|line| line.split(',').collect::<Vec<_>>())
        };
        let [(_, first, _), (_, second, _)] = FILES;
        let (mut equal, mut ones) = (0, 0);
        for line in numbers(second) {
            let same_day = numbers(first).find(|other| other.get(1) == line.get(1));
            let same_day = same_day.expect("the day");
            for (before, after) in same_day.iter().zip(&line).skip(3) {
                match before.parse::<u32>() {
                    Ok(before) => {
                        assert_eq!(after.parse(), Ok(before + 1));
                        equal += 1;
                    }
                    Err(_) => {
                        assert_eq!(*after, "1");
                        ones += 1;
                    }
                }
            }
        }
        assert_eq!((equal, ones), (308, 4));
    }

    /// The same table with other texts or another layout, under checksums that fit the texts.
    fn accepted(shape: &impl Shape<Key = String>, texts: [String; 2]) -> Option<Refused<String>> {
        let known = algae_pairs().expect("accepted").description().clone();
        let arrived = texts.map(Download::new);
        let mut files = known.files;
        for (file, arrived) in files.iter_mut().zip(&arrived) {
            arrived.checksum().clone_into(&mut file.checksum);
        }
        accept(shape, known.owner, files, &arrived).err()
    }

    fn texts() -> [String; 2] {
        FILES.map(|(_, text, _)| text.to_owned())
    }

    struct WithoutUnit;

    impl Shape for WithoutUnit {
        type Row = Counted;
        type Key = String;

        fn layout(&self) -> Layout {
            let mut layout = AlgaePairs.layout();
            for column in &mut layout.columns {
                if column.name == "cells" {
                    column.unit = None;
                }
            }
            layout
        }

        fn key(&self, row: &Counted) -> String {
            AlgaePairs.key(row)
        }

        fn expected(&self) -> Option<Vec<String>> {
            AlgaePairs.expected()
        }

        fn read(&self, texts: &[&str]) -> Result<Vec<Counted>, Unreadable> {
            AlgaePairs.read(texts)
        }
    }

    #[test]
    fn without_the_unit_of_the_density_it_is_refused() {
        assert_eq!(accepted(&AlgaePairs, texts()), None);
        let refused = accepted(&WithoutUnit, texts()).expect("refused");
        assert_eq!(refused.to_string(), "not known: unit of cells");
    }

    #[test]
    fn a_day_that_stands_there_twice_is_refused_with_its_keys() {
        let [mut alone, pairs] = texts();
        let again = alone.lines().nth(1).expect("a line").to_owned();
        alone.push_str(&again);
        let refused = accepted(&AlgaePairs, [alone, pairs]);
        let Some(Refused::Twice(keys)) = refused else {
            return assert_eq!(refused, Some(Refused::Twice(Vec::new())));
        };
        assert_eq!(keys.len(), 24);
        assert_eq!(
            keys.first().map(String::as_str),
            Some("Chlorella in bottle 1 on day 4")
        );
    }

    #[test]
    fn columns_in_another_order_are_refused() {
        let [alone, pairs] = texts();
        let exchanged = pairs.replacen("tet,chl,clo", "tet,clo,chl", 1);
        assert_ne!(exchanged, pairs);
        let refused = accepted(&AlgaePairs, [alone, exchanged]);
        assert!(
            matches!(refused, Some(Refused::Unreadable(Unreadable::NoColumn(_)))),
            "{refused:?}"
        );
    }
}
