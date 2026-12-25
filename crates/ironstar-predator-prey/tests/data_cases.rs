//! The Rust gives the same answer as the Lean on every case in `data-cases.jsonl`,
//! which `spec/check.sh` compares with what the Lean prints.

use ironstar_predator_prey::{
    PeltShape, PeltYear, Pelts, Why, YEARS_21, pelt_layout, read_named, read_spaced, years_21,
    years_21_file, years_91, years_91_file,
};
use ironstar_run::{
    Allow, Cell, DataRef, DataSet, DataSetId, Description, Download, Lacking, Layout, MayBeUsed,
    Refused, SourceFile, accept, allow_decider, usable,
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
    Allowed {
        given: Vec<(String, u64)>,
        file: SourceFile,
        text: String,
        answer: String,
    },
    Log {
        written: Vec<(String, String)>,
        answer: String,
    },
}

fn named(usable: Vec<(DataRef, MayBeUsed)>) -> String {
    usable
        .iter()
        .map(|(name, _)| format!("{} {}", name.data.0, name.version))
        .collect::<Vec<_>>()
        .join(", ")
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
        Case::Allowed {
            given,
            file,
            text,
            answer,
        } => {
            let shape = PeltShape {
                first: 1901,
                last: 1903,
                marks: &[],
                read: read_named,
            };
            let arrived = [Download::new(text)];
            let (decider, mut log) = (allow_decider(), Vec::new());
            for (owner, table) in given {
                let Ok(set) = accept(&shape, owner, vec![file.clone()], &arrived) else {
                    continue;
                };
                let allow = Allow::new(DataSetId(YEARS_21.to_owned()), &set, table);
                let Ok(events) = (decider.decide)(&allow, &log.last().cloned());
                log.extend(events);
            }
            (named(usable(log)), answer)
        }
        Case::Log { written, answer } => {
            let log = written.into_iter().map(|(data, owner)| MayBeUsed {
                data: DataSetId(data),
                description: Description {
                    owner,
                    files: vec![years_21_file()],
                    layout: pelt_layout(),
                },
                table: 1,
            });
            (named(usable(log)), answer)
        }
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
        let set = accept(&shape, "somebody".to_owned(), vec![file], &arrived).unwrap();
        assert_eq!(set.rows().len(), rows);
        assert!(set.description().lacks().is_empty());
    }
}
