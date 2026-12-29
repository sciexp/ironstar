//! What somebody wants of a database that a running program has open.
//!
//! Only one program can have it open. So a command asks the server when one is running, over a
//! socket beside the database, and opens the database itself when none is. Only the account that
//! the server runs as may use the socket. Which commands there are is the program's to say.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

use crate::{Database, DatabaseError, UNFINISHED, keep_name};

/// More than a command ever is, in bytes.
const MOST: u64 = 16 << 20;
/// Copies stand beside the database under its name with this, until whoever asked takes them.
const COPY: &str = "copy-";
/// How long a command may take to be sent.
const SENT: Duration = Duration::from_secs(10);

/// Makes a copy beside the database, and says where it stands. Whoever asked for it takes it away
/// with [`take`].
///
/// # Errors
///
/// When the copy cannot be written or read.
pub async fn copy_beside(database: &Database, file: &Path) -> Result<PathBuf, DatabaseError> {
    let place = file.with_added_extension(format!("{COPY}{}", uuid::Uuid::new_v4()));
    database.copy(&place).await?;
    // Whoever asked may stand in another folder.
    Ok(std::path::absolute(place)?)
}

fn socket_of(database: &Path) -> PathBuf {
    let mut name = OsString::from(database);
    name.push(".socket");
    name.into()
}

/// Removes the copies that nobody took, because the program or whoever asked was killed. Each is as
/// large as the database. It is called by the program that has the database open, so nobody else
/// makes one now. A command that has just made one without a server can fail, and is given again.
///
/// Only names that [`copy_beside`] gives are touched: people keep their own copies here too.
///
/// # Errors
///
/// When the folder cannot be read, or a copy not be removed.
pub fn remove_left_copies(database: &Path) -> std::io::Result<()> {
    let place = std::path::absolute(database)?;
    let (Some(folder), Some(database)) = (place.parent(), place.file_name()) else {
        return Ok(());
    };
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        let Some(rest) = name.strip_prefix(database.as_encoded_bytes()) else {
            continue;
        };
        let place = entry.path();
        match std::str::from_utf8(rest).ok().and_then(left_copy) {
            Some(Left::Whole) => std::fs::remove_file(&place)?,
            Some(Left::Unfinished) => std::fs::remove_dir_all(&place)?,
            None => continue,
        }
        tracing::info!(place = %place.display(), "Removed a copy that nobody took");
    }
    Ok(())
}

enum Left {
    Whole,
    Unfinished,
}

/// What the program's own copy is, by what its name has after that of the database.
fn left_copy(rest: &str) -> Option<Left> {
    let rest = rest.strip_prefix('.')?.strip_prefix(COPY)?;
    let (id, left) = match rest.strip_suffix(UNFINISHED) {
        Some(id) => (id.strip_suffix('.')?, Left::Unfinished),
        None => (rest, Left::Whole),
    };
    let known = uuid::Uuid::try_parse(id).ok()?;
    (known.to_string() == id).then_some(left)
}

/// Listens for commands. It is called by the program that has the database open, so a socket
/// that is there already is left from one that was killed.
///
/// # Errors
///
/// When the socket cannot be made.
pub fn listen(database: &Path) -> std::io::Result<UnixListener> {
    let place = socket_of(database);
    match std::fs::remove_file(&place) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(&place)?;
    let owner = std::os::unix::fs::PermissionsExt::from_mode(0o600);
    std::fs::set_permissions(&place, owner)?;
    Ok(listener)
}

/// Does what is asked, until the program ends.
pub async fn answer<C, D, F>(listener: UnixListener, doing: D)
where
    C: DeserializeOwned + Send,
    D: Fn(C) -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<String, String>> + Send,
{
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let doing = doing.clone();
                tokio::spawn(async move {
                    if let Err(error) = answer_one(stream, &doing).await {
                        tracing::warn!(%error, "A command got no answer");
                    }
                });
            }
            Err(error) => {
                tracing::warn!(%error, "Could not take a command");
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
    }
}

async fn answer_one<C, F>(mut stream: UnixStream, doing: &impl Fn(C) -> F) -> std::io::Result<()>
where
    C: DeserializeOwned,
    F: Future<Output = Result<String, String>>,
{
    let mut asked = Vec::new();
    let mut reading = (&mut stream).take(MOST);
    tokio::time::timeout(SENT, reading.read_to_end(&mut asked)).await??;
    let done = match serde_json::from_slice(&asked) {
        Ok(command) => doing(command).await,
        Err(e) => Err(format!("not a command: {e}")),
    };
    stream.write_all(&serde_json::to_vec(&done)?).await
}

/// Whether nobody listens at a socket that could not be reached for this reason. A name can be too
/// long for a socket: then no server has one there either.
fn is_nobody(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{ConnectionRefused, InvalidInput, NotADirectory, NotFound};
    matches!(
        error.kind(),
        ConnectionRefused | InvalidInput | NotADirectory | NotFound
    )
}

/// Whether a program answers beside this name. It can be one whose database has been moved away
/// under it: then it still has the old file open. A socket that this account may not use counts as
/// answered, since its server can be running.
pub async fn is_answered(database: &Path) -> bool {
    match UnixStream::connect(socket_of(database)).await {
        Ok(_) => true,
        Err(error) => !is_nobody(&error),
    }
}

/// Asks the server that has this database open, or answers nothing when there is none.
///
/// # Errors
///
/// When the server does not do what it was asked, or does not answer.
pub async fn ask(database: &Path, command: &impl Serialize) -> Result<Option<String>, String> {
    let mut server = match UnixStream::connect(socket_of(database)).await {
        Ok(server) => server,
        // If one is running without a socket, the database says so itself.
        Err(e) if is_nobody(&e) => return Ok(None),
        Err(e) => return Err(format!("the server that is running cannot be asked: {e}")),
    };
    let asked = serde_json::to_vec(command).map_err(|e| e.to_string())?;
    let exchange = async {
        server.write_all(&asked).await?;
        server.shutdown().await?;
        let mut answer = Vec::new();
        server.read_to_end(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = exchange.await.map_err(|e| e.to_string())?;
    let answer: Result<String, String> = serde_json::from_slice(&answer)
        .map_err(|_| "the server ended before it had answered".to_owned())?;
    answer.map(Some)
}

/// Brings a copy to its place. Under that name it is always whole.
///
/// # Errors
///
/// When the place is taken, or cannot be written.
pub fn take(copy: &Path, place: &Path) -> std::io::Result<()> {
    let taken = (|| {
        let unfinished = place.with_added_extension("unfinished");
        let _ = std::fs::remove_file(&unfinished);
        // With its permissions, so only its owner can read it.
        std::fs::copy(copy, &unfinished)?;
        std::fs::File::open(&unfinished)?.sync_all()?;
        // Unlike a rename, this does not replace what is there.
        let linked = std::fs::hard_link(&unfinished, place);
        std::fs::remove_file(&unfinished)?;
        linked?;
        keep_name(place)
    })();
    std::fs::remove_file(copy)?;
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn whoever_asks_is_told_what_was_done_or_why_not() {
        let folder = std::env::temp_dir().join(format!("ironstar-asked-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let database = folder.join("log.db");
        assert_eq!(ask(&database, &"first").await, Ok(None));

        let listener = listen(&database).unwrap();
        let answering = tokio::spawn(answer(listener, |command: String| async move {
            match command.as_str() {
                "first" => Ok("done".to_owned()),
                _ => Err(format!("{command} is refused")),
            }
        }));
        assert_eq!(ask(&database, &"first").await, Ok(Some("done".to_owned())));
        let refused = Err("second is refused".to_owned());
        assert_eq!(ask(&database, &"second").await, refused);
        let unknown = ask(&database, &7).await.unwrap_err();
        assert!(unknown.contains("not a command"), "{unknown}");
        answering.abort();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn a_socket_that_may_not_be_used_counts_as_answered() {
        let folder = std::env::temp_dir().join(format!("ironstar-closed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let database = folder.join("log.db");
        assert!(!is_answered(&database).await);
        let _listener = listen(&database).unwrap();
        assert!(is_answered(&database).await);
        let nobody = std::os::unix::fs::PermissionsExt::from_mode(0o000);
        std::fs::set_permissions(socket_of(&database), nobody).unwrap();
        assert!(is_answered(&database).await);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
