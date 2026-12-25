//! What can be reached, and what a key needs for it.

use ironstar_door::{Command, KeyNeeds};

/// Whoever adds a command sees here who may give it by a key.
#[test]
fn every_command_stands_here_with_its_right() {
    let list = ironstar::presentation::list();
    let commands = list.commands().map(|command| {
        let Command {
            name, verb, path, ..
        } = command;
        let needs = match command.needs {
            KeyNeeds::Right(right) => right,
            KeyNeeds::AskedByTheRules => "asked by the rules",
        };
        format!("{name}: {needs}, {verb:?} {path}")
    });
    // The one that empties the list is there in tests only.
    let commands: Vec<_> = commands.filter(|c| !c.starts_with("todo purge")).collect();
    let kept: Vec<_> = include_str!("commands.txt").lines().collect();
    assert_eq!(commands, kept, "\n{}\n", commands.join("\n"));
    let mut names: Vec<_> = list.commands().map(|command| command.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), list.commands().count(), "a name stands twice");
}
