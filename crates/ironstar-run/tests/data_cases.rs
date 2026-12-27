//! The Rust gives the same answer as the Lean on every case in `data-cases.jsonl`,
//! which `spec/check.sh` compares with what the Lean prints.
//!
//! The table is the small one of `spec/Ironstar/DataTried.lean`: how many there were on each day.

use ironstar_run::{
    Allow, Column, DataRef, DataSet, DataSetId, Day, Description, Download, InUnit, Kind, Lacking,
    Layout, License, MayBeUsed, Refused, Shape, SourceFile, TableRef, Unreadable, accept,
    allow_decider, filled_in, usable,
};
use serde::Deserialize;

struct DayCount {
    day: u32,
    count: u32,
}

/// One row for every day from the first to the third.
struct ThreeDays;

fn number(line: usize, text: &str) -> Result<u32, Unreadable> {
    let plain = !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
    let number = if plain { text.parse().ok() } else { None };
    number.ok_or_else(|| Unreadable::Cell {
        line,
        text: text.to_owned(),
    })
}

fn cells(line: &str) -> Vec<&str> {
    let blank = [' ', '\t', '\r', '\n'];
    line.split(',').map(|c| c.trim_matches(blank)).collect()
}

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

    /// Commas, and a line with the names of the columns, in any order.
    fn read(&self, texts: &[&str]) -> Result<Vec<DayCount>, Unreadable> {
        let no_column = |name: &str| Unreadable::NoColumn(name.to_owned());
        let [text] = texts else {
            return Err(no_column("day"));
        };
        let mut lines = (1..)
            .zip(text.split('\n'))
            .filter(|(_, line)| filled_in(line) && !line.starts_with('#'));
        let names = lines.next().map_or_else(Vec::new, |(_, head)| cells(head));
        let place = |name: &str| {
            let place = names.iter().position(|n| *n == name);
            place.ok_or_else(|| no_column(name))
        };
        let (day, count) = (place("day")?, place("count")?);
        lines
            .map(|(n, line)| {
                let cells = cells(line);
                match (cells.get(day), cells.get(count)) {
                    (Some(day), Some(count)) if cells.len() == names.len() => Ok(DayCount {
                        day: number(n, day)?,
                        count: number(n, count)?,
                    }),
                    _ => Err(Unreadable::Cell {
                        line: n,
                        text: line.to_owned(),
                    }),
                }
            })
            .collect()
    }
}

fn source() -> SourceFile {
    SourceFile {
        origin: "written for this test".to_owned(),
        checksum: "a".repeat(64),
        license: Some(License::Stated("CC0".to_owned())),
        downloaded: Some(Day {
            year: 2026,
            month: 12,
            day: 24,
        }),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Case {
    Whole {
        owner: String,
        files: Vec<SourceFile>,
        texts: Vec<String>,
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

fn named_one(name: &DataRef) -> String {
    format!("{} {}", name.data.0, name.version)
}

fn in_table(of: &DataRef) -> TableRef {
    TableRef {
        name: of.table_name(),
        version: 1,
    }
}

fn named(usable: Vec<(DataRef, MayBeUsed)>) -> String {
    usable
        .iter()
        .map(|(name, _)| named_one(name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn answer(came: Result<DataSet<DayCount>, Refused<u32>>) -> String {
    match came {
        Ok(set) => {
            let rows = set.rows().iter();
            let rows: Vec<_> = rows.map(|r| format!("{} {}", r.day, r.count)).collect();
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
            let arrived = [Download::new(text)];
            let (decider, mut log) = (allow_decider(), Vec::new());
            let mut many = (decider.initial_state)();
            for (owner, table) in given {
                let Ok(set) = accept(&ThreeDays, owner, vec![file.clone()], &arrived) else {
                    continue;
                };
                let table = in_table(&DataRef {
                    data: DataSetId("days".to_owned()),
                    version: table,
                });
                let data = DataSetId("days".to_owned());
                let allow = Allow::new(data, &set, table, "a program".to_owned());
                for event in (decider.decide)(&allow, &many).unwrap_or_default() {
                    many = (decider.evolve)(&many, &event);
                    log.push(event);
                }
            }
            let usable = usable(log);
            let ours = usable
                .iter()
                .map(|(name, what)| format!("{} {}", named_one(name), what.table.name))
                .collect::<Vec<_>>();
            (ours.join(", "), answer)
        }
        Case::Log { written, answer } => {
            let log = written.into_iter().map(|(data, owner)| MayBeUsed {
                data: DataSetId(data),
                description: Description {
                    owner,
                    files: vec![source()],
                    layout: ThreeDays.layout(),
                },
                table: in_table(&DataRef {
                    data: DataSetId("a".to_owned()),
                    version: 1,
                }),
                read_by: "a program".to_owned(),
            });
            (named(usable(log)), answer)
        }
        Case::Whole {
            owner,
            files,
            texts,
            answer: expected,
        } => {
            let arrived: Vec<_> = texts.into_iter().map(Download::new).collect();
            (answer(accept(&ThreeDays, owner, files, &arrived)), expected)
        }
        Case::Columns { layout, answer } => {
            let lacks = Description {
                owner: "a".to_owned(),
                files: vec![source()],
                layout,
            }
            .lacks();
            let lacks: Vec<_> = lacks.iter().map(Lacking::to_string).collect();
            (lacks.join(", "), answer)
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
