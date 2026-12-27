//! A program that computes. It gets rows and gives rows back, both as an Arrow stream. It
//! does not open a store itself.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;

use datafusion::arrow::compute::concat_batches;
use datafusion::arrow::ipc::reader::StreamReader;
use datafusion::arrow::ipc::writer::StreamWriter;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::error::AnalyticsInfraError;
use crate::tables::{NewColumn, from_rows, to_rows};

/// More than this it may not bring, nor say, in bytes.
const MOST: u64 = 256 << 20;
/// Of what it says when it fails, the end, in bytes.
const SAID: usize = 2000;

#[derive(Clone, Debug)]
pub struct Worker {
    pub program: PathBuf,
}

/// What a program has brought.
#[derive(Debug)]
pub struct Brought {
    /// What it says about the table as a whole.
    pub about: HashMap<String, String>,
    pub columns: Vec<NewColumn>,
}

impl Worker {
    /// Starts the program for one job, and waits for its rows. Dropping the future ends it.
    ///
    /// # Errors
    ///
    /// When it cannot be started, ends with an error, or brings something else than rows.
    pub async fn work(
        &self,
        about: HashMap<String, String>,
        columns: Vec<NewColumn>,
    ) -> Result<Brought, AnalyticsInfraError> {
        let sent = stream(about, columns)?;
        let mut child = Command::new(&self.program)
            // The settings of the server, and what they say of its secrets, are not for it.
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(failed)?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(failed("no pipes to the program"));
        };
        // All at once: a program that waits until somebody reads what it writes does not
        // read either.
        let (written, read, heard) = tokio::join!(
            async move { stdin.write_all(&sent).await },
            // At the limit the pipe is closed, so a program that writes for ever ends.
            async move {
                let mut brought = Vec::new();
                let read = stdout.take(MOST).read_to_end(&mut brought).await;
                read.map(|_| brought)
            },
            end_of(stderr),
        );
        let ended = child.wait().await.map_err(failed)?;
        if !ended.success() {
            let said = heard.unwrap_or_default();
            let said = String::from_utf8_lossy(&said);
            return Err(failed(format!("the program ended with {ended}: {said}")));
        }
        heard.map_err(failed)?;
        let brought = written.and(read).map_err(failed)?;
        let reader = StreamReader::try_new(brought.as_slice(), None).map_err(failed)?;
        let schema = reader.schema();
        let batches = reader.collect::<Result<Vec<_>, _>>().map_err(failed)?;
        Ok(Brought {
            about: schema.metadata().clone(),
            columns: from_rows(&concat_batches(&schema, &batches).map_err(failed)?)?,
        })
    }
}

/// Rows as a program gets them and brings them.
///
/// # Errors
///
/// When the columns do not have the same length.
pub fn stream(
    about: HashMap<String, String>,
    columns: Vec<NewColumn>,
) -> Result<Vec<u8>, AnalyticsInfraError> {
    let rows = to_rows(about, columns)?;
    let mut writer = StreamWriter::try_new(Vec::new(), &rows.schema()).map_err(failed)?;
    writer.write(&rows).map_err(failed)?;
    writer.into_inner().map_err(failed)
}

/// The end of what a program says. At the limit this pipe is closed, too.
async fn end_of(said: impl AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    let mut said = said.take(MOST);
    let mut end = Vec::with_capacity(64 << 10);
    while said.read_buf(&mut end).await? > 0 {
        end.drain(..end.len().saturating_sub(SAID));
    }
    Ok(end)
}

fn failed(why: impl ToString) -> AnalyticsInfraError {
    AnalyticsInfraError::analytics(why.to_string())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    use super::*;
    use crate::tables::Values;

    struct Script(PathBuf);

    impl Script {
        fn new(name: &str, text: &str) -> Self {
            let at = std::env::temp_dir().join(format!("ironstar-{name}-{}", std::process::id()));
            // The worker is given no settings, so its script has to know where programs are.
            let path = std::env::var("PATH").unwrap();
            std::fs::write(&at, format!("#!/bin/sh\nPATH='{path}'\n{text}\n")).unwrap();
            std::fs::set_permissions(&at, PermissionsExt::from_mode(0o700)).unwrap();
            Self(at)
        }

        async fn work(&self, rows: u32) -> Result<Brought, AnalyticsInfraError> {
            let columns = vec![
                NewColumn {
                    name: "year".into(),
                    about: HashMap::new(),
                    values: Values::Whole((0..rows).collect()),
                },
                NewColumn {
                    name: "amount".into(),
                    about: HashMap::from([("unit".into(), "things".into())]),
                    values: Values::Decimal((0..rows).map(|y| Some(f64::from(y))).collect()),
                },
            ];
            let worker = Worker {
                program: self.0.clone(),
            };
            let about = HashMap::from([("said".into(), "of the whole".into())]);
            worker.work(about, columns).await
        }
    }

    impl Drop for Script {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[tokio::test]
    async fn rows_go_out_and_come_back_as_they_were() {
        // More than a pipe holds, so that both sides have to go on at the same time.
        let back = Script::new("back", "exec cat").work(100_000).await.unwrap();
        assert_eq!(back.about["said"], "of the whole");
        let [years, amounts] = back.columns.as_slice() else {
            unreachable!("two columns went out")
        };
        assert!(matches!(&years.values, Values::Whole(v) if v.len() == 100_000 && v[7] == 7));
        assert!(matches!(&amounts.values, Values::Decimal(v) if v[7] == Some(7.0)));
        assert_eq!(amounts.about["unit"], "things");
    }

    #[tokio::test]
    async fn a_program_that_fails_brings_nothing() {
        let said = async |script: &str| {
            let name = format!("fails-{}", uuid::Uuid::new_v4());
            Script::new(&name, script)
                .work(1)
                .await
                .unwrap_err()
                .to_string()
        };
        // Of much that it says, the end.
        let error = said("cat; yes more | head -n 100000 >&2; echo too bad >&2; exit 3").await;
        assert!(error.ends_with("more\ntoo bad\n"), "{error}");
        assert!(error.len() < SAID + 100, "{}", error.len());
        // It complains for longer than anybody listens, and would bring its rows after that.
        let most = MOST + (1 << 20);
        said(&format!("head -c {most} /dev/zero >&2 || exit 1; exec cat")).await;
        said("echo no rows").await;
        said("exit 0").await;
        // It never stops writing.
        said("exec cat /dev/zero").await;
        // It is killed when it has written only the beginning of its answer.
        said("cat | head -c 100; kill -9 $$").await;
        said("cat | head -c 300").await;
    }

    #[tokio::test]
    async fn it_ends_when_nobody_waits_for_it_any_more() {
        let mark = std::env::temp_dir().join(format!("ironstar-mark-{}", std::process::id()));
        let _ = std::fs::remove_file(&mark);
        let text = format!("echo $$ > {}; exec sleep 60", mark.display());
        let script = Script::new("ends", &text);
        let started = async {
            for _ in 0..3000 {
                match std::fs::read_to_string(&mark) {
                    Ok(process) if process.ends_with('\n') => return process,
                    _ => tokio::time::sleep(Duration::from_millis(10)).await,
                }
            }
            String::new()
        };
        let process = tokio::select! {
            _ = script.work(1) => String::new(),
            process = started => process,
        };
        assert!(!process.is_empty(), "it did not begin, or ended by itself");
        let _ = std::fs::remove_file(&mark);
        let mut there = true;
        for _ in 0..50 {
            let look = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("kill -0 {}", process.trim())])
                .stderr(Stdio::null())
                .status()
                .unwrap();
            there = look.success();
            if !there {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!there);
    }
}
