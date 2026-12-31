//! The Rust gives the same answer as the Lean on every case in `key-cases.jsonl`, which
//! `spec/check.sh` compares with what the Lean prints.

#![allow(clippy::panic, clippy::unwrap_used)]

use chrono::{DateTime, Utc};
use ironstar_session::{
    Account, ByKey, Key, KeyCommand, KeyEvent, KeyHash, KeyRefusal, LinkEvent, MayEnter, Needs,
    Right, RightEvent, Scope, Tick, UserId, Way, key_decider, may, what_it_has,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Case {
    kind: String,
    facts: Vec<String>,
    answer: String,
}

fn ada() -> UserId {
    UserId::from_uuid(uuid::Uuid::from_u128(1))
}
fn bob() -> UserId {
    UserId::from_uuid(uuid::Uuid::from_u128(2))
}
fn hash() -> KeyHash {
    KeyHash("h".to_owned())
}
fn time(t: &str) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(t.parse().unwrap()).unwrap()
}
fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}
fn scope(words: &str) -> Scope {
    match words {
        "*" => Scope::All,
        "" => Scope::Only(vec![]),
        words => Scope::Only(words.split(',').map(str::to_owned).collect()),
    }
}
fn say_scope(scope: &Scope) -> String {
    match scope {
        Scope::All => "*".to_owned(),
        Scope::Only(rights) => rights.join(","),
    }
}
fn body(name: &str, scope: &Scope, alone: bool, ends: Option<DateTime<Utc>>) -> String {
    let ends = ends.map_or("-".to_owned(), |t| t.timestamp_millis().to_string());
    [name, &say_scope(scope), yes(alone), &ends].join("|")
}
fn refusal(why: KeyRefusal) -> &'static str {
    match why {
        KeyRefusal::NoName => "no name",
        KeyRefusal::MayNothing => "may nothing",
        KeyRefusal::EndedBefore => "ended before",
        KeyRefusal::Exists => "exists",
        KeyRefusal::NoKey => "no key",
    }
}
fn say(event: &KeyEvent) -> String {
    match event {
        KeyEvent::Made {
            name,
            scope,
            alone,
            ends,
            ..
        } => format!("made|{}", body(name, scope, *alone, *ends)),
        KeyEvent::Ended { .. } => "ended".to_owned(),
    }
}
fn state(key: &Key) -> String {
    match key {
        Key::None => "-".to_owned(),
        Key::Made {
            name,
            scope,
            alone,
            ends,
            ..
        } => body(name, scope, *alone, *ends),
        Key::Ended(person) => {
            assert_eq!(*person, ada());
            "ended ada".to_owned()
        }
    }
}
fn command(text: &str) -> KeyCommand {
    match text.split('|').collect::<Vec<_>>()[..] {
        ["make", name, rights, alone, ends, now] => KeyCommand::Make {
            key: hash(),
            person: ada(),
            name: name.to_owned(),
            scope: scope(rights),
            alone: alone == "yes",
            ends: (ends != "-").then(|| time(ends)),
            now: time(now),
        },
        _ => KeyCommand::End { key: hash() },
    }
}
fn event(text: &str) -> KeyEvent {
    match text.split('|').collect::<Vec<_>>()[..] {
        ["made", name, rights, alone, ends] => KeyEvent::Made {
            key: hash(),
            person: ada(),
            name: name.to_owned(),
            scope: scope(rights),
            alone: alone == "yes",
            ends: (ends != "-").then(|| time(ends)),
        },
        _ => KeyEvent::Ended { key: hash() },
    }
}
fn replay(events: &[String]) -> Key {
    let decider = key_decider();
    events.iter().fold((decider.initial_state)(), |key, e| {
        (decider.evolve)(&key, &event(e))
    })
}

fn answer(kind: &str, facts: &[String]) -> String {
    match (kind, facts) {
        ("keys", commands) => {
            let decider = key_decider();
            let mut key = (decider.initial_state)();
            let mut said = Vec::new();
            for c in commands {
                said.push(match (decider.decide)(&command(c), &key) {
                    Ok(events) => {
                        for event in &events {
                            key = (decider.evolve)(&key, event);
                        }
                        events.iter().map(say).collect::<Vec<_>>().join(",")
                    }
                    Err(why) => refusal(why).to_owned(),
                });
            }
            said.push(state(&key));
            said.join("; ")
        }
        ("evolved", events) => state(&replay(events)),
        ("principal", [now, has, lost, events @ ..]) => {
            let may_enter = MayEnter {
                now: has == "yes",
                lost: lost == "yes",
            };
            match replay(events).principal(&hash(), time(now), may_enter) {
                Some((person, by)) => {
                    assert_eq!(person, ada());
                    ["ada", &by.key.0, &say_scope(&by.scope), yes(by.alone)].join("|")
                }
                None => "-".to_owned(),
            }
        }
        ("may", [way, needs]) => {
            let way = match &way[..] {
                "page" => Way::Page { proved: None },
                "page c" | "page d" => Way::Page {
                    proved: Some(way.replace("page ", "")),
                },
                rights => Way::Key(ByKey {
                    key: hash(),
                    name: "painter".to_owned(),
                    scope: scope(rights),
                    alone: false,
                }),
            };
            let make = command("make|painter|*|no|-|10");
            let end = command("end");
            let needs = match &needs[..] {
                "page" => Needs::Page,
                "proof" => Needs::Proof,
                "end ada" => Needs::EndKey(ada()),
                "end bob" => Needs::EndKey(bob()),
                "make" => make.needs(ada()),
                "end" => end.needs(ada()),
                "end his" => end.needs(bob()),
                right => Needs::Right(right),
            };
            yes(may(ada(), &way, "c", needs)).to_owned()
        }
        ("has", [stored, declared @ ..]) => {
            let declared = declared.iter().map(|one| match one.split_once('=') {
                Some((right, "set")) => (right, Tick::Set),
                Some((right, "unset")) => (right, Tick::Unset),
                Some((right, "own")) => (right, Tick::OwnOnly),
                _ => panic!("{one}"),
            });
            let has = what_it_has(declared, &scope(stored));
            let each = ["read", "ask", "hear", "old"].map(|right| yes(has.has(right)));
            format!("{}|{}", say_scope(&has), each.join("|"))
        }
        _ => panic!("{kind} {facts:?}"),
    }
}

#[test]
fn answers_as_the_lean() {
    let mut compared = 0;
    for line in include_str!("key-cases.jsonl").lines() {
        compared += 1;
        let case: Case = serde_json::from_str(line).unwrap();
        assert_eq!(answer(&case.kind, &case.facts), case.answer, "{line}");
    }
    assert!(compared > 1000, "only {compared} cases");
}

/// The same with a field that this program does not know, once in each of its objects.
fn with_one_field_more(value: &Value) -> Vec<Value> {
    let Value::Object(fields) = value else {
        return Vec::new();
    };
    let with = |name: &str, inner| {
        let mut more = fields.clone();
        more.insert(name.to_owned(), inner);
        Value::Object(more)
    };
    let mut all = vec![with("later", json!("something"))];
    for (name, inner) in fields {
        let inner = with_one_field_more(inner).into_iter();
        all.extend(inner.map(|inner| with(name, inner)));
    }
    all
}

fn drops_nothing<E: Serialize + DeserializeOwned>(event: &E, objects: usize) {
    let event = serde_json::to_value(event).unwrap();
    serde_json::from_value::<E>(event.clone()).unwrap();
    let all = with_one_field_more(&event);
    assert_eq!(all.len(), objects);
    for later in all {
        let read = serde_json::from_value::<E>(later.clone());
        assert!(read.is_err(), "a field was dropped: {later}");
    }
}

/// An older program that dropped a field could let a key do more than it may, or take somebody for
/// another person.
#[test]
fn a_field_that_is_not_known_is_not_dropped() {
    let made = KeyEvent::Made {
        key: hash(),
        person: ada(),
        name: "painter".to_owned(),
        scope: scope("read"),
        alone: false,
        ends: None,
    };
    drops_nothing(&made, 2);
    drops_nothing(&KeyEvent::Ended { key: hash() }, 1);
    let account = Account::new("https://auth.example.org/", "7f3a");
    let linked = LinkEvent::Linked {
        account: account.clone(),
        person: ada(),
    };
    drops_nothing(&linked, 2);
    drops_nothing(&LinkEvent::Unlinked { account }, 2);
    let given = RightEvent::Given {
        person: bob(),
        right: Right::Use,
        giver: ada(),
    };
    drops_nothing(&given, 1);
}
