//! The Rust gives the same answer as the Lean on every case in `door-cases.jsonl`, which
//! `spec/check.sh` compares with what the Lean prints.

#![allow(clippy::panic, clippy::unwrap_used)]

use chrono::{DateTime, Utc};
use ironstar_core::Decider;
use ironstar_session::{
    Account, Asked, Entry, Giver, LinkCommand, LinkEvent, LinkRefusal, NotTaken, Purpose, Right,
    RightCommand, SessionId, SessionState, SignedOut, Token, Trusted, UserId, entry, held,
    link_decider, own_page, right_decider, take_back, who_came,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    kind: String,
    facts: Vec<String>,
    answer: String,
}

const HERE: &str = "https://auth.example.org";

fn time(t: &str) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(t.parse().unwrap()).unwrap()
}
fn maybe(word: &str) -> Option<String> {
    (word != "-").then(|| word.to_owned())
}
fn list(words: &str) -> Vec<String> {
    words
        .split(',')
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}
fn person(name: &str) -> UserId {
    UserId::from_uuid(uuid::Uuid::from_u128(match name {
        "ada" => 1,
        "bob" => 2,
        "new" => 3,
        _ => panic!("{name}"),
    }))
}
fn name(person: UserId) -> &'static str {
    ["ada", "bob", "new"]
        .into_iter()
        .find(|n| self::person(n) == person)
        .unwrap()
}
fn right(word: &str) -> Right {
    match word {
        "use" => Right::Use,
        "giveRights" => Right::GiveRights,
        _ => panic!("{word}"),
    }
}
fn rights(held: &[Right]) -> String {
    let words: Vec<_> = held
        .iter()
        .map(|r| match r {
            Right::Use => "use",
            Right::GiveRights => "giveRights",
        })
        .collect();
    words.join(",")
}
fn yes(b: bool) -> String {
    if b { "yes" } else { "no" }.to_owned()
}
fn refusal(why: LinkRefusal) -> &'static str {
    match why {
        LinkRefusal::SomeoneElses => "someone else's",
    }
}
fn not_taken(why: NotTaken) -> &'static str {
    match why {
        NotTaken::NotAsked => "not asked",
        NotTaken::TooLate => "too late",
        NotTaken::OtherIssuer => "other issuer",
        NotTaken::NotForUs => "not for us",
        NotTaken::OtherNonce => "other nonce",
        NotTaken::Over => "over",
        NotTaken::NoProof => "no proof",
    }
}
fn prove() -> Purpose {
    Purpose::Prove(person("ada"), "c".to_owned())
}
fn asked(state: &str, purpose: Purpose) -> Asked {
    Asked {
        state: state.to_owned(),
        nonce: "n".to_owned(),
        verifier: "v".to_owned(),
        began: time("1000"),
        back: "/".to_owned(),
        purpose,
    }
}
fn session() -> SessionState {
    SessionState::Active {
        session_id: SessionId::from_uuid(uuid::Uuid::from_u128(9)),
        user_id: person("ada"),
        account: Account::new(HERE, "7f3a"),
        expires_at: time("30"),
    }
}

/// Every command in turn: what was written, or why not.
fn play<C, S, E, W>(
    decider: &Decider<'_, C, S, E, W>,
    commands: impl Iterator<Item = C>,
    say: impl Fn(Result<Vec<E>, W>) -> String,
) -> (Vec<String>, S) {
    let mut now = (decider.initial_state)();
    let mut said = Vec::new();
    for command in commands {
        let answer = (decider.decide)(&command, &now);
        for event in answer.iter().flatten() {
            now = (decider.evolve)(&now, event);
        }
        said.push(say(answer));
    }
    (said, now)
}

fn answer(kind: &str, facts: &[&str], trusted: &Trusted) -> String {
    match (kind, facts) {
        ("token", [issuer, audience, nonce, expires, at, how, proof]) => {
            let token = Token {
                issuer: (*issuer).to_owned(),
                audience: list(audience),
                subject: "7f3a".to_owned(),
                nonce: maybe(nonce),
                expires: time(expires),
                signed_in_at: maybe(at).map(|t| time(&t)),
                how: list(how),
                session: None,
            };
            let purpose = if *proof == "yes" {
                prove()
            } else {
                Purpose::Enter
            };
            match token.check(trusted, &asked("s", purpose), time("2000")) {
                Ok(account) => account.stream(),
                Err(why) => not_taken(why).to_owned(),
            }
        }
        ("back", [browser, state, now]) => {
            let mut kept = vec![asked("s", Purpose::Enter), asked("p", prove())];
            let answer = match take_back(&mut kept, browser, state, time(now)) {
                Ok(asked) => format!("taken {}", asked.state),
                Err(why) => not_taken(why).to_owned(),
            };
            let kept: Vec<_> = kept.into_iter().map(|a| a.state).collect();
            format!("{} {answer}", kept.join(","))
        }
        ("page", [path]) => own_page(path).to_owned(),
        ("came", [owner, link]) => {
            let who = |w: &str| maybe(w).map(|w| person(&w));
            match who_came(who(owner), who(link), person("new")) {
                Ok(p) => name(p),
                Err(why) => refusal(why),
            }
            .to_owned()
        }
        ("linkTo" | "proved", [owner, purpose]) => {
            let purpose = match *purpose {
                "enter" => Purpose::Enter,
                "link" => Purpose::Link(person("ada")),
                _ => prove(),
            };
            let owner = maybe(owner).map(|w| person(&w));
            if kind == "proved" {
                return yes(purpose.proved(owner).is_some());
            }
            match purpose.link_to(owner) {
                Ok(person) => person.map_or("-", name),
                Err(why) => not_taken(why),
            }
            .to_owned()
        }
        ("links", commands) => {
            let account = Account::new(HERE, "7f3a");
            let (mut said, owner) = play(
                &link_decider(),
                commands.iter().map(|c| {
                    let account = account.clone();
                    match c.split_once(' ').unwrap() {
                        ("link", who) => LinkCommand::Link {
                            account,
                            person: person(who),
                        },
                        (_, who) => LinkCommand::Unlink {
                            account,
                            person: person(who),
                        },
                    }
                }),
                |answer| match answer {
                    Ok(events) => events
                        .iter()
                        .map(|e| match e {
                            LinkEvent::Linked { person, .. } => format!("linked {}", name(*person)),
                            LinkEvent::Unlinked { .. } => "unlinked".to_owned(),
                        })
                        .collect(),
                    Err(why) => refusal(why).to_owned(),
                },
            );
            said.push(owner.map_or("-", name).to_owned());
            said.join("; ")
        }
        ("giver", [held]) => {
            let held: Vec<_> = list(held).iter().map(|r| right(r)).collect();
            let giver = Giver::of(person("ada"), &held);
            giver.map_or("-", |giver| name(giver.person())).to_owned()
        }
        ("rights", commands) => {
            let giver = Giver::of(person("ada"), &[Right::GiveRights]).unwrap();
            let (_, held) = play(
                &right_decider(),
                commands
                    .iter()
                    .map(|c| match c.split(' ').collect::<Vec<_>>()[..] {
                        ["give", r, who] => RightCommand::Give {
                            giver,
                            person: person(who),
                            right: right(r),
                        },
                        [_, r, who] => RightCommand::Take {
                            giver,
                            person: person(who),
                            right: right(r),
                        },
                        _ => panic!("{c}"),
                    }),
                |_| String::new(),
            );
            rights(&held)
        }
        ("held", [accounts, written]) => {
            let accounts: Vec<_> = list(accounts)
                .iter()
                .map(|a| {
                    let (issuer, subject) = a.split_once(' ').unwrap();
                    Account::new(issuer, subject)
                })
                .collect();
            let written = list(written).iter().map(|r| right(r)).collect();
            rights(&held(Some(&Account::new(HERE, "7f3a")), &accounts, written))
        }
        ("entry", [now, held]) => {
            let held = list(held).iter().map(|r| right(r)).collect();
            match entry(&session(), time(now), |_| held) {
                Entry::SignIn => "sign in",
                Entry::NoRight(_) => "no right",
                Entry::In(..) => "in",
            }
            .to_owned()
        }
        ("out", [issuer, audience, subject, from, nonce, says_so, there]) => {
            let out = SignedOut {
                issuer: (*issuer).to_owned(),
                audience: list(audience),
                subject: maybe(subject),
                session: maybe(from),
                nonce: maybe(nonce),
                says_so: *says_so == "yes",
            };
            yes(out.ends(trusted, &session(), maybe(there).as_deref()))
        }
        _ => panic!("{kind} {facts:?}"),
    }
}

#[test]
fn answers_as_the_lean() {
    let trusted = Trusted {
        issuer: HERE.to_owned(),
        client: "ironstar".to_owned(),
    };
    let mut compared = 0;
    let mut different = Vec::new();
    for line in include_str!("door-cases.jsonl").lines() {
        compared += 1;
        let case: Case = serde_json::from_str(line).unwrap();
        let facts: Vec<&str> = case.facts.iter().map(String::as_str).collect();
        let got = answer(&case.kind, &facts, &trusted);
        if got != case.answer {
            different.push(format!("{line}\n  here: {got}"));
        }
    }
    assert!(compared > 2000, "only {compared} cases");
    assert!(
        different.is_empty(),
        "{} of {compared} differ, first: {:#?}",
        different.len(),
        different.iter().take(9).collect::<Vec<_>>()
    );
}

/// Without a name in the settings nobody has a right by them.
#[test]
fn nobody_named() {
    let account = Account::new(HERE, "7f3a");
    assert!(held(None, &[account], vec![]).is_empty());
}
