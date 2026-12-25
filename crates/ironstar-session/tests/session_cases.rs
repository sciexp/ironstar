//! The Rust gives the same answer as the Lean on every case in `session-cases.jsonl`,
//! which `spec/check.sh` compares with what the Lean prints.

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use chrono::{DateTime, Utc};
use ironstar_session::{
    Account, SessionCommand, SessionErrorKind, SessionEvent, SessionId, SessionState, UserId,
    session_decider,
};
use serde::Deserialize;

#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Answer {
    Wrote(Vec<Vec<String>>),
    Refused(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Case {
    Decided {
        commands: Vec<Vec<String>>,
        answers: Vec<Answer>,
        state: Vec<String>,
    },
    Evolved {
        events: Vec<Vec<String>>,
        state: Vec<String>,
    },
}

struct Names {
    session: SessionId,
    ada: UserId,
}

fn time(t: &str) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(t.parse().unwrap()).unwrap()
}

impl Names {
    fn event(&self, at: &str, words: &[String]) -> SessionEvent {
        let session_id = self.session;
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words[..] {
            ["created", "ada", issuer, subject, t] => SessionEvent::Created {
                session_id,
                user_id: self.ada,
                account: Account::new(issuer, subject),
                created_at: time("0"),
                expires_at: time(t),
            },
            ["refreshed", t] => SessionEvent::Refreshed {
                session_id,
                refreshed_at: time(at),
                new_expires_at: time(t),
            },
            ["invalidated"] => SessionEvent::Invalidated {
                session_id,
                invalidated_at: time("0"),
            },
            ["expired"] => SessionEvent::Expired {
                session_id,
                expired_at: time("0"),
            },
            _ => panic!("{words:?}"),
        }
    }

    fn command(&self, words: &[String]) -> SessionCommand {
        let session_id = self.session;
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words[..] {
            ["create", "ada", issuer, subject, t] => SessionCommand::Create {
                session_id,
                user_id: self.ada,
                account: Account::new(issuer, subject),
                created_at: time("0"),
                expires_at: time(t),
            },
            ["refresh", now, t] => SessionCommand::Refresh {
                session_id,
                refreshed_at: time(now),
                new_expires_at: time(t),
            },
            ["invalidate" | "endedThere"] => SessionCommand::Invalidate {
                session_id,
                invalidated_at: time("0"),
            },
            _ => panic!("{words:?}"),
        }
    }

    fn say_state(&self, state: &SessionState) -> Vec<String> {
        match state {
            SessionState::NoSession => vec!["none".to_owned()],
            SessionState::Active {
                session_id,
                user_id,
                account,
                expires_at,
            } => {
                assert!(*session_id == self.session && *user_id == self.ada);
                vec![
                    "active".to_owned(),
                    "ada".to_owned(),
                    account.issuer.clone(),
                    account.subject.clone(),
                    expires_at.timestamp_millis().to_string(),
                ]
            }
            SessionState::Expired { .. } => vec!["expired".to_owned()],
            SessionState::Invalidated { .. } => vec!["invalidated".to_owned()],
        }
    }
}

#[test]
fn answers_as_the_lean() {
    let names = Names {
        session: SessionId::new(),
        ada: UserId::new(),
    };
    let decider = session_decider();
    let mut different = Vec::new();
    let mut compared = 0;
    for line in include_str!("session-cases.jsonl").lines() {
        compared += 1;
        let same = match serde_json::from_str(line).unwrap() {
            Case::Decided {
                commands,
                answers,
                state,
            } => {
                let mut now = (decider.initial_state)();
                commands.iter().zip(&answers).all(|(command, answer)| {
                    match ((decider.decide)(&names.command(command), &now), answer) {
                        (Ok(events), Answer::Wrote(expected)) => {
                            now = events
                                .iter()
                                .fold(now.clone(), |s, e| (decider.evolve)(&s, e));
                            events
                                == expected
                                    .iter()
                                    .map(|e| {
                                        names.event(
                                            if command.len() == 3 { &command[1] } else { "0" },
                                            e,
                                        )
                                    })
                                    .collect::<Vec<_>>()
                        }
                        (Err(why), Answer::Refused(expected)) => {
                            expected
                                == match why.kind() {
                                    SessionErrorKind::AlreadyActive => "already active",
                                    SessionErrorKind::NoActiveSession => "no active session",
                                    SessionErrorKind::SessionExpired => "expired",
                                    SessionErrorKind::SessionInvalidated => "invalidated",
                                }
                        }
                        _ => false,
                    }
                }) && commands.len() == answers.len()
                    && names.say_state(&now) == state
            }
            Case::Evolved { events, state } => {
                let end = events.iter().fold((decider.initial_state)(), |s, e| {
                    (decider.evolve)(&s, &names.event("0", e))
                });
                names.say_state(&end) == state
            }
        };
        if !same {
            different.push(line);
        }
    }
    assert!(compared > 1000, "only {compared} cases");
    assert!(
        different.is_empty(),
        "{} of {compared} differ, first: {:#?}",
        different.len(),
        &different[..different.len().min(9)]
    );
}
