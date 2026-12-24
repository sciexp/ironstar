//! The Rust gives the same answer as the Lean on every case in `todo-cases.jsonl`, which
//! `spec/lean/check.sh` compares with what the Lean prints.

#![allow(clippy::panic, clippy::unwrap_used)]

use chrono::{DateTime, Utc};
use ironstar_todo::{
    TodoCommand, TodoErrorKind, TodoEvent, TodoId, TodoState, TodoStatus, TodoText, TodoViewState,
    todo_decider, todo_view,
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
        shown: Vec<Vec<String>>,
    },
    Evolved {
        events: Vec<Vec<String>>,
        state: Vec<String>,
    },
}

fn command(id: TodoId, at: DateTime<Utc>, words: &[String]) -> TodoCommand {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["create", text] => TodoCommand::Create {
            id,
            text: text.to_owned(),
            created_at: at,
        },
        ["updateText", text] => TodoCommand::UpdateText {
            id,
            text: text.to_owned(),
            updated_at: at,
        },
        ["complete"] => TodoCommand::Complete {
            id,
            completed_at: at,
        },
        ["uncomplete"] => TodoCommand::Uncomplete {
            id,
            uncompleted_at: at,
        },
        ["delete"] => TodoCommand::Delete { id, deleted_at: at },
        ["clear"] => TodoCommand::Clear { id, cleared_at: at },
        _ => panic!("{words:?}"),
    }
}

fn event(id: TodoId, at: DateTime<Utc>, words: &[String]) -> TodoEvent {
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let text = |t: &str| TodoText::new(t).unwrap();
    match words[..] {
        ["created", t] => TodoEvent::Created {
            id,
            text: text(t),
            created_at: at,
        },
        ["textUpdated", t] => TodoEvent::TextUpdated {
            id,
            text: text(t),
            updated_at: at,
        },
        ["completed"] => TodoEvent::Completed {
            id,
            completed_at: at,
        },
        ["uncompleted"] => TodoEvent::Uncompleted {
            id,
            uncompleted_at: at,
        },
        ["deleted"] => TodoEvent::Deleted { id, deleted_at: at },
        _ => panic!("{words:?}"),
    }
}

fn say_event(event: &TodoEvent) -> Vec<String> {
    let words: Vec<&str> = match event {
        TodoEvent::Created { text, .. } => vec!["created", text.as_str()],
        TodoEvent::TextUpdated { text, .. } => vec!["textUpdated", text.as_str()],
        TodoEvent::Completed { .. } => vec!["completed"],
        TodoEvent::Uncompleted { .. } => vec!["uncompleted"],
        TodoEvent::Deleted { .. } => vec!["deleted"],
    };
    words.into_iter().map(str::to_owned).collect()
}

fn say_refusal(kind: &TodoErrorKind) -> String {
    match kind {
        TodoErrorKind::EmptyText => "empty text".to_owned(),
        TodoErrorKind::TextTooLong { actual, .. } => format!("text too long: {actual}"),
        TodoErrorKind::AlreadyExists => "already exists".to_owned(),
        TodoErrorKind::NotFound => "not found".to_owned(),
        TodoErrorKind::CannotComplete => "cannot complete".to_owned(),
        TodoErrorKind::CannotUncomplete => "cannot uncomplete".to_owned(),
        TodoErrorKind::CannotDelete => "cannot delete".to_owned(),
        other => format!("{other:?}"),
    }
}

fn say_state(state: Option<&TodoState>) -> Vec<String> {
    let Some(todo) = state else {
        return vec!["absent".to_owned()];
    };
    let text = todo.text.as_ref().unwrap().as_str().to_owned();
    match todo.status {
        TodoStatus::Active => vec!["active".to_owned(), text],
        TodoStatus::Completed => vec!["completed".to_owned(), text],
        TodoStatus::Deleted => vec!["deleted".to_owned()],
        TodoStatus::NotCreated => vec!["not created".to_owned()],
    }
}

#[test]
fn answers_as_the_lean() {
    let (id, at) = (TodoId::new(), Utc::now());
    let (decider, view) = (todo_decider(), todo_view());
    let mut different = Vec::new();
    let mut compared = 0;
    for line in include_str!("todo-cases.jsonl").lines() {
        compared += 1;
        let same = match serde_json::from_str(line).unwrap() {
            Case::Decided {
                commands,
                answers,
                state,
                shown,
            } => {
                let (mut now, mut page) = ((decider.initial_state)(), TodoViewState::default());
                let ours: Vec<Answer> = commands
                    .iter()
                    .map(|c| match (decider.decide)(&command(id, at, c), &now) {
                        Ok(events) => {
                            for e in &events {
                                now = (decider.evolve)(&now, e);
                                page = (view.evolve)(&page, e);
                            }
                            Answer::Wrote(events.iter().map(say_event).collect())
                        }
                        Err(why) => Answer::Refused(say_refusal(why.kind())),
                    })
                    .collect();
                let items: Vec<Vec<String>> = page
                    .todos
                    .iter()
                    .map(|t| {
                        vec![
                            t.text.clone(),
                            if t.completed { "done" } else { "open" }.to_owned(),
                        ]
                    })
                    .collect();
                ours == answers && say_state(now.as_ref()) == state && items == shown
            }
            Case::Evolved { events, state } => {
                let end = events.iter().fold((decider.initial_state)(), |s, e| {
                    (decider.evolve)(&s, &event(id, at, e))
                });
                say_state(end.as_ref()) == state
            }
        };
        if !same {
            different.push(line);
        }
    }
    assert!(compared > 2000, "only {compared} cases");
    assert!(
        different.is_empty(),
        "{} of {compared} differ, first: {:#?}",
        different.len(),
        &different[..different.len().min(6)]
    );
}
