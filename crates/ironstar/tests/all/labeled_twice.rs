//! A published file with one label for two flasks, and what `accept` says to it.
//!
//! In the group "pulse" two flasks have the label `r2` on the days 0 to 8. The reader is the one
//! that ironstar uses, without the correction that it states.

use ironstar::application::disturbances::as_published;
use ironstar_run::Refused;

#[test]
fn a_file_that_labels_two_bottles_alike_is_refused_with_their_names() {
    let refused = as_published().err();
    let Some(Refused::Twice(keys)) = &refused else {
        assert!(refused.is_some(), "it was accepted");
        return assert_eq!(refused, Some(Refused::Twice(Vec::new())));
    };
    let mut named: Vec<String> = (0..9)
        .flat_map(|day| ["prey", "predator"].map(|level| format!("pulse {level} day {day} r2")))
        .collect();
    let mut said = keys.clone();
    named.sort();
    said.sort();
    assert_eq!(said, named);
    let words = Refused::Twice(keys.clone()).to_string();
    assert!(
        words.starts_with("there twice: pulse predator day 0 r2, pulse prey day 0 r2, "),
        "{words}"
    );
}
