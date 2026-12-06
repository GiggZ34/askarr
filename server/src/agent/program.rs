//! An agent program run in a subprocess, and the way it is stopped.
//!
//! A program signed in with a subscription renews its sign-in by itself, mostly as it
//! starts. Killed in the middle, it has spent the old sign-in without writing the new
//! one, and its owner is signed out. So a program Askarr no longer needs is left alone
//! for its first seconds, then asked to end, and killed only if it does not. Until it
//! is gone, what it writes is still read: a closed pipe would end it just as abruptly.

use std::{
    process::{ExitStatus, Stdio},
    time::{Duration, Instant},
};

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command},
    runtime::Handle,
    sync::mpsc,
    task::JoinHandle,
};

/// How long a program is given before it is stopped.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// From its start: the time to renew a sign-in and write it down.
    pub settling: Duration,
    /// From the moment it is asked to end, before it is killed.
    pub ending: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            settling: Duration::from_secs(10),
            ending: Duration::from_secs(5),
        }
    }
}

/// A running program. Dropping it stops the program, without cutting it short.
pub struct Program {
    // Always there until the drop, which hands it to what ends the program.
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    lines: mpsc::UnboundedReceiver<String>,
    errors: Option<JoinHandle<String>>,
    started: Instant,
    patience: Patience,
}

impl Program {
    /// Starts the program. `max_error_bytes` is what is kept of its error output.
    pub fn start(command: &mut Command, max_error_bytes: u64, patience: Patience) -> std::io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Only for a server that stops: the program must not outlive it.
            .kill_on_drop(true)
            .spawn()?;
        let missing = |what: &str| std::io::Error::other(format!("no {what} for the program"));
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().ok_or_else(|| missing("output"))?;
        let stderr = child.stderr.take().ok_or_else(|| missing("error output"))?;
        let (sender, lines) = mpsc::unbounded_channel();
        tokio::spawn(forward(stdout, sender));
        Ok(Self {
            child: Some(child),
            stdin,
            lines,
            errors: Some(tokio::spawn(keep(stderr, max_error_bytes))),
            started: Instant::now(),
            patience,
        })
    }

    /// Writes this to the program's input, then closes it.
    pub async fn say(&mut self, text: &str) -> std::io::Result<()> {
        match self.stdin.take() {
            Some(mut stdin) => stdin.write_all(text.as_bytes()).await,
            None => Ok(()),
        }
    }

    /// Writes one line to the program's input, and keeps it open for the next.
    pub async fn write_line(&mut self, line: &str) -> std::io::Result<()> {
        let Some(stdin) = &mut self.stdin else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "the input of the program is closed",
            ));
        };
        let mut line = line.to_owned();
        line.push('\n');
        stdin.write_all(line.as_bytes()).await?;
        stdin.flush().await
    }

    /// Closes the program's input without a word.
    pub fn say_nothing(&mut self) {
        self.stdin = None;
    }

    /// The next line the program writes. `None`: it wrote its last.
    pub async fn line(&mut self) -> Option<String> {
        self.lines.recv().await
    }

    /// Waits for the program to end by itself. Gives how it ended and the beginning of
    /// its error output.
    pub async fn ended(&mut self) -> (Option<ExitStatus>, String) {
        let status = match &mut self.child {
            Some(child) => child.wait().await.ok(),
            None => None,
        };
        let errors = match self.errors.take() {
            Some(reading) => reading.await.unwrap_or_default(),
            None => String::new(),
        };
        (status, errors)
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        // Without a runtime nothing can wait: dropping the child kills it.
        if let Ok(runtime) = Handle::try_current() {
            runtime.spawn(end(child, self.started, self.patience));
        }
    }
}

/// Ends a program nobody listens to any more.
async fn end(mut child: Child, started: Instant, patience: Patience) {
    let left = patience.settling.saturating_sub(started.elapsed());
    if tokio::time::timeout(left, child.wait()).await.is_ok() {
        return;
    }
    let pid = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(rustix::process::Pid::from_raw);
    if let Some(pid) = pid {
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
    }
    if tokio::time::timeout(patience.ending, child.wait()).await.is_ok() {
        return;
    }
    let _ = child.kill().await;
}

/// Passes on the lines of the program. Once nobody reads them, and past any text that
/// cannot be read, the output is still emptied.
async fn forward(stdout: ChildStdout, lines: mpsc::UnboundedSender<String>) {
    let mut reader = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = reader.next_line().await {
        let _ = lines.send(line);
    }
    let _ = tokio::io::copy(&mut reader.into_inner(), &mut tokio::io::sink()).await;
}

/// Keeps the beginning of the error output, and empties the rest.
async fn keep(mut stderr: ChildStderr, max_bytes: u64) -> String {
    let mut kept = Vec::new();
    let _ = (&mut stderr).take(max_bytes).read_to_end(&mut kept).await;
    let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
    String::from_utf8_lossy(&kept).into_owned()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const SHORT: Patience = Patience {
        settling: Duration::from_millis(1500),
        ending: Duration::from_millis(300),
    };

    fn shell(script: &str) -> Program {
        shell_given(script, SHORT)
    }

    fn shell_given(script: &str, patience: Patience) -> Program {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        Program::start(&mut command, 1024, patience).unwrap()
    }

    async fn appears(path: &Path, within: Duration) -> bool {
        let limit = Instant::now() + within;
        while Instant::now() < limit {
            if path.exists() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        path.exists()
    }

    fn pid_of(program: &Program) -> rustix::process::Pid {
        let id = program.child.as_ref().and_then(Child::id).unwrap();
        rustix::process::Pid::from_raw(i32::try_from(id).unwrap()).unwrap()
    }

    fn is_running(pid: rustix::process::Pid) -> bool {
        rustix::process::test_kill_process(pid).is_ok()
    }

    #[tokio::test]
    async fn its_lines_and_its_errors_are_read() {
        let mut program = shell("read word; echo one; echo \"$word\"; echo oops >&2; exit 3");
        program.say("two\n").await.unwrap();
        assert_eq!(program.line().await.as_deref(), Some("one"));
        assert_eq!(program.line().await.as_deref(), Some("two"));
        assert_eq!(program.line().await, None);
        let (status, errors) = program.ended().await;
        assert_eq!(status.and_then(|status| status.code()), Some(3));
        assert_eq!(errors.trim(), "oops");
    }

    #[tokio::test]
    async fn line_by_line_its_input_stays_open() {
        let mut program = shell("while read word; do echo \"got $word\"; done; echo closed");
        program.write_line("one").await.unwrap();
        assert_eq!(program.line().await.as_deref(), Some("got one"));
        program.write_line("two").await.unwrap();
        assert_eq!(program.line().await.as_deref(), Some("got two"));
        program.say_nothing();
        assert_eq!(program.line().await.as_deref(), Some("closed"));
        assert_eq!(program.line().await, None);
        assert!(program.write_line("three").await.is_err());
    }

    #[tokio::test]
    async fn dropped_as_it_starts_it_is_left_the_time_to_settle() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join("done");
        // What a program renewing its sign-in does: a moment of work, then a file.
        let program = shell(&format!("sleep 0.4; echo renewed > '{}'", done.display()));
        drop(program);
        assert!(appears(&done, Duration::from_secs(3)).await);
    }

    #[tokio::test]
    async fn what_it_writes_is_read_even_when_nobody_listens() {
        let dir = tempfile::tempdir().unwrap();
        let done = dir.path().join("done");
        // More than a pipe holds: with nobody reading, the program would block, and
        // with the pipe closed it would be ended by its next line.
        let script = format!(
            "i=0; while [ $i -lt 8000 ]; do echo 0123456789; echo 0123456789 >&2; i=$((i+1)); done; echo written > '{}'",
            done.display()
        );
        let unhurried = Patience {
            settling: Duration::from_secs(20),
            ending: Duration::from_millis(300),
        };
        let program = shell_given(&script, unhurried);
        drop(program);
        assert!(appears(&done, Duration::from_secs(10)).await);
    }

    #[tokio::test]
    async fn once_settled_it_is_asked_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let asked = dir.path().join("asked");
        let script = format!(
            "trap 'echo asked > \"{}\"; exit 0' TERM; while :; do sleep 0.05; done",
            asked.display()
        );
        let program = shell(&script);
        let pid = pid_of(&program);
        drop(program);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(is_running(pid), "stopped while settling");
        assert!(appears(&asked, Duration::from_secs(3)).await);
    }

    #[tokio::test]
    async fn deaf_to_the_request_it_is_killed() {
        let program = shell("trap '' TERM; exec sleep 30");
        let pid = pid_of(&program);
        drop(program);
        let limit = Instant::now() + Duration::from_secs(5);
        while is_running(pid) && Instant::now() < limit {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!is_running(pid));
    }
}
