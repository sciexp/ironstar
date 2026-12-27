//! A sign-in server that asks nobody anything, for trying ironstar on one's own machine:
//!
//! ```sh
//! cargo run --example sign_in_server
//! ```
//!
//! It prints the settings with which ironstar uses it. Everybody who comes is the person
//! named by the last word of the command, `me` if there is none.

#[expect(
    dead_code,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "it lies only in the tests, and may fail loudly here"
)]
#[path = "../tests/all/support/mod.rs"]
mod support;

#[tokio::main]
#[expect(clippy::print_stdout, reason = "this is what it is for")]
async fn main() -> std::io::Result<()> {
    let who = std::env::args().nth(1).unwrap_or_else(|| "me".to_owned());
    let server = support::Server::start().await;
    server.say(|says| says.subject = who.leak());
    let secret = std::env::temp_dir().join("ironstar-sign-in-secret");
    std::fs::write(&secret, support::SECRET)?;
    println!("export IRONSTAR_ADDRESS=http://localhost:3000");
    println!("export IRONSTAR_SIGN_IN_SERVER={}", server.issuer);
    println!("export IRONSTAR_SIGN_IN_CLIENT={}", support::CLIENT);
    println!("export IRONSTAR_SIGN_IN_SECRET_FILE={}", secret.display());
    println!("export IRONSTAR_SIGN_IN_ADMIN=me");
    tokio::signal::ctrl_c().await
}
