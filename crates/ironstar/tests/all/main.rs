//! One program for all of these tests: each program that links ironstar links the
//! query engine again, which takes longer than all of these tests.

// Whether a request can move between threads is asked through all layers of the database.
#![recursion_limit = "256"]

mod at_once;
mod commands;
mod days;
mod feeds;
mod ingested;
mod kept_file;
mod labeled_twice;
mod layout_integration;
mod one_program;
mod runs;
mod sent_again;
mod sign_in;
mod spans;
#[allow(clippy::expect_used, clippy::indexing_slicing)]
mod support;
mod telemetry;
mod todo_feed;
