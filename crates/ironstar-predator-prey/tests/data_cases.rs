//! The Rust gives the same answer as the Lean on every case in `data-cases.jsonl`,
//! which `spec/lean/check.sh` compares with what the Lean prints.

use ironstar_predator_prey::{
    OWNER, PeltShape, PeltYear, Pelts, Why, read_named, read_spaced, years_21, years_21_file,
    years_91, years_91_file,
};
use ironstar_run::{
    Cell, DataSet, Description, Download, Lacking, Layout, Refused, SourceFile, accept,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
enum Case {
    Whole {
        owner: String,
        files: Vec<SourceFile>,
        texts: Vec<String>,
        named: bool,
        marked: bool,
        answer: String,
    },
    Columns {
        layout: Layout,
        answer: String,
    },
}

fn cell(cell: &Pelts) -> String {
    match cell {
        Cell::Value(v) => format!("{:.0}", v.get() * 1000.0),
        Cell::Missing(Why::NotRecorded) => "notRecorded".to_owned(),
        Cell::Missing(Why::Illegible) => "illegible".to_owned(),
    }
}

fn answer(came: Result<DataSet<PeltYear>, Refused<u32>>) -> String {
    match came {
        Ok(set) => {
            let rows = set.rows().iter();
            let rows: Vec<_> = rows
                .map(|r| format!("{} {} {}", r.year, cell(&r.hare), cell(&r.lynx)))
                .collect();
            format!("accepted: {}", rows.join(", "))
        }
        Err(why) => why.to_string(),
    }
}

fn ours(case: Case) -> (String, String) {
    match case {
        Case::Whole {
            owner,
            files,
            texts,
            named,
            marked,
            answer: expected,
        } => {
            let shape = PeltShape {
                first: 1901,
                last: 1903,
                marks: if marked {
                    &[("", Why::NotRecorded), ("?", Why::Illegible)]
                } else {
                    &[]
                },
                read: if named { read_named } else { read_spaced },
            };
            let arrived: Vec<_> = texts.into_iter().map(Download::new).collect();
            (answer(accept(&shape, owner, files, &arrived)), expected)
        }
        Case::Columns { layout, answer } => {
            let lacks = Description {
                owner: "a".to_owned(),
                files: vec![years_21_file()],
                layout,
            }
            .lacks();
            (
                lacks
                    .iter()
                    .map(Lacking::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
                answer,
            )
        }
    }
}

#[test]
fn answers_as_the_lean() {
    let cases = include_str!("data-cases.jsonl");
    let mut compared = 0;
    for line in cases.lines() {
        let (ours, lean) = ours(serde_json::from_str(line).unwrap());
        assert_eq!(ours, lean, "{line}");
        compared += 1;
    }
    assert!(compared > 500, "only {compared} cases");
}

/// Needs the two published files: `PELTS=<folder> cargo test -- --ignored`.
#[test]
#[ignore = "the files are not kept in this repository"]
fn takes_both_published_files() {
    let folder = std::path::PathBuf::from(std::env::var_os("PELTS").unwrap());
    for (shape, file, name, rows) in [
        (years_21(), years_21_file(), "years21.csv", 21),
        (years_91(), years_91_file(), "years91.txt", 91),
    ] {
        let arrived = [Download::new(
            std::fs::read_to_string(folder.join(name)).unwrap(),
        )];
        let set = accept(&shape, OWNER.to_owned(), vec![file], &arrived).unwrap();
        assert_eq!(set.rows().len(), rows);
        assert!(set.description().lacks().is_empty());
    }
}
