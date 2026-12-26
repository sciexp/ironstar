//! One program for all of these tests: each program that links ironstar links the
//! query engine again, which takes longer than all of these tests.

mod at_once;
mod commands;
mod days;
mod feeds;
mod layout_integration;
mod one_program;
mod runs;
mod sign_in;
#[allow(clippy::expect_used, clippy::indexing_slicing)]
mod support;
mod telemetry;
mod todo_feed;
