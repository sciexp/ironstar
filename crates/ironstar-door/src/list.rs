//! All that a program answers behind its door, in one list.

use std::collections::HashSet;

use axum::Router;
use axum::handler::Handler;
use axum::routing::{MethodFilter, MethodRouter, get, on};

use crate::pages::{Entrance, KeyNeeds, for_keys};

/// How a command is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Post,
    Put,
    Delete,
}

impl From<Verb> for MethodFilter {
    fn from(verb: Verb) -> Self {
        match verb {
            Verb::Post => Self::POST,
            Verb::Put => Self::PUT,
            Verb::Delete => Self::DELETE,
        }
    }
}

/// Something that changes what is recorded.
#[derive(Clone, Debug)]
pub struct Command {
    /// What it is called, for whoever gives it by its name.
    pub name: &'static str,
    pub verb: Verb,
    pub path: String,
    /// What a key needs for it.
    pub needs: KeyNeeds,
}

enum Kind {
    Read(KeyNeeds),
    Command(Command),
}

struct Entry<S> {
    path: String,
    route: MethodRouter<S>,
    kind: Kind,
}

/// The pages of a program, what it tells and its commands. The routes are made from this list and
/// from nothing else. So nothing is answered before somebody has asked who it is, and no command is
/// without a name and without a word on what a key needs for it.
pub struct List<S>(Vec<Entry<S>>);

impl<S> Default for List<S> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<S: Clone + Send + Sync + 'static> List<S> {
    fn with(mut self, path: &str, route: MethodRouter<S>, kind: Kind) -> Self {
        let path = path.to_owned();
        self.0.push(Entry { path, route, kind });
        self
    }

    /// Something to look at, for people. No key gets it.
    #[must_use]
    pub fn page<H: Handler<T, S>, T: 'static>(self, path: &str, handler: H) -> Self {
        self.with(path, get(handler), Kind::Read(KeyNeeds::PeopleOnly))
    }

    /// Something that a program can read too, by a key that has what is needed.
    #[must_use]
    pub fn read<H: Handler<T, S>, T: 'static>(
        self,
        path: &str,
        needs: KeyNeeds,
        handler: H,
    ) -> Self {
        self.with(path, get(handler), Kind::Read(needs))
    }

    /// A command, for people and for keys that have what is needed.
    #[must_use]
    pub fn command<H: Handler<T, S>, T: 'static>(
        self,
        name: &'static str,
        verb: Verb,
        path: &str,
        needs: KeyNeeds,
        handler: H,
    ) -> Self {
        let command = Command {
            name,
            verb,
            path: path.to_owned(),
            needs,
        };
        self.with(path, on(verb.into(), handler), Kind::Command(command))
    }

    /// All of another list, below this path.
    #[must_use]
    pub fn below(mut self, prefix: &str, other: Self) -> Self {
        for mut entry in other.0 {
            entry.path = match entry.path.as_str() {
                "/" => prefix.to_owned(),
                path => format!("{prefix}{path}"),
            };
            if let Kind::Command(command) = &mut entry.kind {
                command.path.clone_from(&entry.path);
            }
            self.0.push(entry);
        }
        self
    }

    /// Every command that there is.
    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.0.iter().filter_map(|entry| match &entry.kind {
            Kind::Command(command) => Some(command),
            Kind::Read(_) => None,
        })
    }

    /// The routes, each behind the entrance.
    ///
    /// # Panics
    ///
    /// When a name stands twice, or when a key needs a right that this door does not give out: no
    /// key would ever get in there, and nobody would see why. Both show when the program starts.
    pub fn router(self, entrance: &Entrance) -> Router<S> {
        let mut names = HashSet::new();
        for command in self.commands() {
            let name = command.name;
            assert!(names.insert(name), "two commands are called \"{name}\"");
        }
        let mut router = Router::new();
        for Entry { path, route, kind } in self.0 {
            let (needs, command) = match kind {
                Kind::Read(needs) => (needs, None),
                Kind::Command(command) => (command.needs, Some(command.name)),
            };
            if let KeyNeeds::Right(right) = needs {
                assert!(
                    entrance.may_give(right),
                    "{path} needs the right \"{right}\", which this door does not know"
                );
            }
            router = router.route(&path, for_keys(entrance, needs, command, route));
        }
        router
    }
}
