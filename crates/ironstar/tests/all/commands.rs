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
            KeyNeeds::PeopleOnly => "people only",
        };
        format!("{name}: {needs}, {verb:?} {path}")
    });
    let commands: Vec<_> = commands.collect();
    let kept: Vec<_> = include_str!("commands.txt").lines().collect();
    assert_eq!(commands, kept, "\n{}\n", commands.join("\n"));
}
