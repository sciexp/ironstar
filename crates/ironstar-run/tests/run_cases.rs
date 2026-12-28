//! The Rust gives the same answers as the Lean on every case in `run-cases.jsonl`, which
//! `spec/check.sh` compares with what the Lean prints.

#![allow(clippy::unwrap_used)]

use ironstar_run::{
    Analysis, Attempted, Carried, DataRef, DataSetId, Outcome, Plan, Run, RunCommand, RunEvent,
    RunId, RunRefusal, Step, run_decider,
};
use serde::Deserialize;

type Input = Analysis<String>;

#[derive(Deserialize)]
#[serde(untagged)]
enum Case {
    Decided {
        commands: Vec<String>,
        answers: Vec<String>,
        state: String,
        #[serde(rename = "goesOn")]
        goes_on: bool,
    },
    Evolved {
        events: Vec<String>,
        state: String,
    },
    Carried {
        happens: Vec<String>,
        steps: Vec<String>,
        state: String,
        tried: u32,
    },
    BrokenOff {
        before: Vec<String>,
        steps: Vec<String>,
        state: String,
    },
}

fn run() -> RunId {
    RunId("r1".into())
}

fn years(version: &str) -> Input {
    Analysis {
        data: DataRef {
            data: DataSetId("years".into()),
            version: version.parse().unwrap(),
        },
        question: "compute".into(),
    }
}

fn outcome(text: &str) -> Outcome<String, String> {
    match text.split_once(' ') {
        Some(("finished", table)) => Outcome::Finished(table.into()),
        Some(("failed", why)) => Outcome::Failed(why.into()),
        _ => Outcome::Canceled,
    }
}

fn outcome_text(outcome: &Outcome<String, String>) -> String {
    match outcome {
        Outcome::Finished(table) => format!("finished {table}"),
        Outcome::Failed(why) => format!("failed {why}"),
        Outcome::Canceled => "canceled".into(),
    }
}

fn command(text: &str) -> RunCommand<Input, String, String> {
    let run = run();
    match text.split_once(' ').unwrap_or((text, "")) {
        ("request", version) => RunCommand::Request {
            run,
            input: years(version),
        },
        ("start", _) => RunCommand::Start { run },
        ("cancel", _) => RunCommand::AskCancel { run },
        _ => RunCommand::Finish {
            run,
            outcome: outcome(text),
        },
    }
}

fn event(text: &str) -> RunEvent<Input, String, String> {
    let run = run();
    match text.split_once(' ').unwrap_or((text, "")) {
        ("requested", version) => RunEvent::Requested {
            run,
            input: years(version),
        },
        ("started", _) => RunEvent::Started { run },
        ("cancelAsked", _) => RunEvent::CancelAsked { run },
        (_, how) => RunEvent::Ended {
            run,
            outcome: outcome(how),
        },
    }
}

fn event_text(event: &RunEvent<Input, String, String>) -> String {
    match event {
        RunEvent::Requested { input, .. } => format!("requested {}", input.data.version),
        RunEvent::Started { .. } => "started".into(),
        RunEvent::CancelAsked { .. } => "cancelAsked".into(),
        RunEvent::Ended { outcome, .. } => format!("ended {}", outcome_text(outcome)),
    }
}

fn refusal(why: RunRefusal) -> String {
    match why {
        RunRefusal::DataNotUsable(data) => {
            let names = data.iter().map(|d| format!("{} {}", d.data.0, d.version));
            return format!("dataNotUsable {}", names.collect::<Vec<_>>().join(", "));
        }
        RunRefusal::NoSuchRun => "noSuchRun",
        RunRefusal::ExistsAlready => "existsAlready",
        RunRefusal::NotStarted => "notStarted",
        RunRefusal::HasEnded => "hasEnded",
        RunRefusal::NotAskedToCancel => "notAskedToCancel",
    }
    .into()
}

fn state_text(run: &Run<Input, String, String>) -> String {
    match run {
        Run::Absent => "absent".into(),
        Run::Waiting { cancel_asked, .. } => format!("waiting {cancel_asked}"),
        Run::Running { cancel_asked, .. } => format!("running {cancel_asked}"),
        Run::Ended(outcome) => format!("ended {}", outcome_text(outcome)),
    }
}

struct Tried;

impl Plan for Tried {
    type Input = Input;
    type Made = u32;
    type Table = u32;
    type Result = String;
    type Failure = String;

    fn retries(&self) -> u32 {
        2
    }
    fn again(&self, failure: &String) -> bool {
        failure != "hopeless"
    }
    fn timeout(&self) -> String {
        "slow".into()
    }
    fn check(&self, _: &Input, made: u32) -> Result<u32, String> {
        if made == 0 {
            Err("empty".into())
        } else {
            Ok(made)
        }
    }
    fn conclude(&self, _: &Input, table: &u32) -> String {
        table.to_string()
    }
}

fn attempted(text: &str) -> Attempted<u32, String> {
    match text.split_once(' ') {
        Some(("made", n)) => Attempted::Made(n.parse().unwrap()),
        Some((_, why)) => Attempted::Failed(why.into()),
        None => Attempted::TimedOut,
    }
}

fn step_text(step: &Step<Input, String, String>) -> String {
    match step {
        Step::Start => "start".into(),
        Step::Work { attempt, .. } => format!("work {attempt}"),
        Step::Finish(outcome) => format!("finish {}", outcome_text(outcome)),
        Step::Done => "done".into(),
    }
}

fn compare(case: Case) {
    let usable = vec![years("1").data];
    let decider = run_decider::<Input, String, String>(usable);
    let mut now = (decider.initial_state)();
    let give = |command: &RunCommand<_, _, _>, now: &mut Run<_, _, _>| {
        let events = (decider.decide)(command, now)?;
        for event in &events {
            *now = (decider.evolve)(now, event);
        }
        Ok::<_, RunRefusal>(events)
    };
    match case {
        Case::Decided {
            commands,
            answers,
            state,
            goes_on,
        } => {
            for (text, expected) in commands.iter().zip(answers) {
                let answer = match give(&command(text), &mut now) {
                    Ok(events) => events.iter().map(event_text).collect::<Vec<_>>().join(", "),
                    Err(why) => refusal(why),
                };
                assert_eq!(answer, expected, "{commands:?}: {text}");
            }
            assert_eq!(state_text(&now), state, "{commands:?}");
            assert_eq!(now.goes_on(), goes_on, "{commands:?}");
        }
        Case::Evolved { events, state } => {
            for text in &events {
                now = now.evolve(&event(text));
            }
            assert_eq!(state_text(&now), state, "{events:?}");
        }
        Case::Carried {
            happens,
            steps,
            state,
            tried,
        } => {
            now = now.evolve(&event("requested 1"));
            let mut carried = Carried::fresh();
            for (what, expected) in happens.iter().zip(steps) {
                let step = Tried.next(&carried, &now);
                assert_eq!(step_text(&step), expected, "{happens:?}: {what}");
                if what == "cancel" {
                    let _ = give(&command("cancel"), &mut now);
                    continue;
                }
                match step {
                    Step::Start => drop(give(&command("start"), &mut now)),
                    Step::Work { input, .. } => {
                        carried = carried.after(Tried.concluded(&input, attempted(what)));
                    }
                    Step::Finish(outcome) => {
                        let finish = RunCommand::Finish {
                            run: run(),
                            outcome,
                        };
                        let _ = give(&finish, &mut now);
                    }
                    Step::Done => {}
                }
            }
            assert_eq!(state_text(&now), state, "{happens:?}");
            assert_eq!(carried.tried, tried, "{happens:?}");
        }
        Case::BrokenOff {
            before,
            steps,
            state,
        } => {
            for text in &before {
                now = now.evolve(&event(text));
            }
            for expected in steps {
                let step = now.broken_off("too often".to_owned());
                assert_eq!(step_text(&step), expected, "{before:?}");
                let command = match step {
                    Step::Start => command("start"),
                    Step::Finish(outcome) => RunCommand::Finish {
                        run: run(),
                        outcome,
                    },
                    Step::Work { .. } | Step::Done => continue,
                };
                give(&command, &mut now).unwrap();
            }
            assert_eq!(state_text(&now), state, "{before:?}");
        }
    }
}

#[test]
fn answers_as_the_lean() {
    let cases = include_str!("run-cases.jsonl");
    for line in cases.lines() {
        compare(serde_json::from_str(line).unwrap());
    }
    assert!(cases.lines().count() > 5000);
}
