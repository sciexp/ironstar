//! The Rust gives the same answer as the Lean on every case in `sent-cases.jsonl`, which
//! `spec/check.sh` compares with what the Lean prints: commands that come again under their
//! idempotency keys, from two people and from nobody, for two kinds of stream.

#![allow(clippy::panic, clippy::unwrap_used)]

use ironstar_core::{EventType, IsFinal};
use ironstar_database::Database;
use ironstar_event_store::{
    Actor, COMMAND_IDS_MIGRATION_SQL, EVENTS_MIGRATION_SQL, EventRepository, GiveError,
    NO_REPLACE_MIGRATION_SQL, Sent,
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Case {
    /// Each is who sends it, the key, the checksum of the request, the kind of stream, and what
    /// the rules make of it.
    sendings: Vec<[String; 5]>,
    answers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Written;

impl EventType for Written {
    fn event_type(&self) -> String {
        "Written".to_owned()
    }
}

impl IsFinal for Written {
    fn is_final(&self) -> bool {
        false
    }
}

/// Each command names a new stream, as one that begins something does.
async fn played(sendings: &[[String; 5]]) -> Vec<String> {
    let database = Database::in_memory().await.unwrap();
    let scripts = [
        EVENTS_MIGRATION_SQL,
        COMMAND_IDS_MIGRATION_SQL,
        NO_REPLACE_MIGRATION_SQL,
    ];
    database.bring_up_to_date(&scripts).await.unwrap();
    let nobody: EventRepository<(), Written> = EventRepository::new(database);
    let mut answers = Vec::new();
    for (n, [person, id, request, kind, does]) in sendings.iter().enumerate() {
        let log = match person.as_str() {
            "" => nobody.clone(),
            person => nobody.of(Actor::person(person)),
        };
        let sent = Sent::new(id, request.as_str()).unwrap();
        let rules = |_: &[(Written, String)]| match does.as_str() {
            "write 1" => Ok(vec![Written]),
            "write 2" => Ok(vec![Written, Written]),
            "nothing" => Ok(vec![]),
            "refuse" => Err(()),
            _ => panic!("{does}"),
        };
        let stream = format!("s{n}");
        let decided = log.decide_once(kind, &stream, None, Some(&sent), rules);
        let answer = match decided.await {
            Ok(unsaved) => {
                let before = unsaved.before.clone();
                let events = unsaved.save().await.unwrap().len();
                match before {
                    Some(stream) => format!("before {stream} {events}"),
                    None if events == 0 => "nothing".to_owned(),
                    None => format!("wrote {events}"),
                }
            }
            Err(GiveError::Refused(())) => "refused".to_owned(),
            Err(GiveError::Another) => "another".to_owned(),
            Err(other) => panic!("{other}"),
        };
        answers.push(answer);
    }
    answers
}

#[tokio::test]
async fn the_rust_answers_as_the_lean_does() {
    let cases = include_str!("sent-cases.jsonl");
    let mut compared = 0;
    for line in cases.lines() {
        let case: Case = serde_json::from_str(line).unwrap();
        assert_eq!(played(&case.sendings).await, case.answers, "{line}");
        compared += 1;
    }
    assert!(compared > 500, "only {compared} cases");
}
