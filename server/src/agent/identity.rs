//! The user the agent programs run as (docs/conception/07-securite.md, section 6).
//!
//! In the image, a second user owns nothing but its own folder: a program driven by a
//! model can read neither the database nor the master key. Starting and stopping a
//! program under another user takes three Linux capabilities. The server's binary
//! carries them as permitted only and switches them on here, before any thread exists.
//! Where that is not possible (a container that drops them, a development machine), the
//! programs run as the server itself, and the status of the server says so.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use tokio::process::Command;

/// What a program keeps of the server's environment: where programs and certificates
/// are, the language and the time zone, the proxy of the installation, and the settings
/// the image gives the programs themselves. Everything else stays with the server: its
/// own settings, and whatever the owner put next to them (a database password, a key).
const INHERITED: [&str; 21] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LANGUAGE",
    "TZ",
    "TMPDIR",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "all_proxy",
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_TMPDIR",
    "DISABLE_AUTOUPDATER",
];
/// Locale settings (`LC_ALL`, `LC_CTYPE`…) are kept too.
const INHERITED_PREFIX: &str = "LC_";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Account {
    name: String,
    uid: u32,
    gid: u32,
    home: PathBuf,
}

/// Who the agent programs run as: a second user, or the server's own.
#[derive(Debug, Clone, Default)]
pub struct AgentUser {
    account: Option<Account>,
    /// Why the second user that was asked for is not used.
    problem: Option<String>,
}

impl AgentUser {
    /// The server's own user: development, tests, and installations without a second user.
    pub fn same() -> Self {
        Self::default()
    }

    /// Looks the user up and switches on what changing user takes. Must be called before
    /// the first thread is started: a thread keeps the capabilities it was created with.
    pub fn prepare(name: Option<&str>) -> Self {
        let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
            return Self::same();
        };
        let found = std::fs::read_to_string("/etc/passwd")
            .ok()
            .and_then(|passwd| lookup(&passwd, name));
        let Some(account) = found else {
            return Self::unavailable(format!("the user `{name}` does not exist"));
        };
        match switch_on() {
            Ok(()) => Self {
                account: Some(account),
                problem: None,
            },
            Err(reason) => Self::unavailable(reason),
        }
    }

    fn unavailable(problem: String) -> Self {
        Self {
            account: None,
            problem: Some(problem),
        }
    }

    pub fn is_separate(&self) -> bool {
        self.account.is_some()
    }

    /// Why the second user asked for is not used, to be logged once the logs are ready.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Opens the data folder to the second user as far as it needs, and no further: it
    /// may go through it, read the files of a turn, and write in the folder of the
    /// providers. On a failure, the programs run as the server itself.
    pub fn open_data_dir(self, data_dir: &Path) -> Self {
        if !self.is_separate() {
            return self;
        }
        match self.try_open(data_dir) {
            Ok(()) => self,
            Err(error) => Self::unavailable(format!(
                "cannot share the data folder with the agent user: {error}"
            )),
        }
    }

    fn try_open(&self, data_dir: &Path) -> io::Result<()> {
        let run = data_dir.join("run");
        let providers = data_dir.join("providers");
        for folder in [data_dir, &run, &run.join("claude"), &providers] {
            std::fs::create_dir_all(folder)?;
            self.let_read(folder)?;
        }
        self.let_write(&providers)?;
        // Its home, for what a program files outside of its own folder.
        if let Some(account) = &self.account {
            self.make_dir(&account.home)?;
        }
        Ok(())
    }

    /// Runs the command as the agent user, with a short list of the server's
    /// environment. What a driver gives a program itself is set after this call.
    pub fn apply(&self, command: &mut Command) {
        inherit(command, std::env::vars_os());
        #[cfg(unix)]
        if let Some(account) = &self.account {
            command
                .uid(account.uid)
                .gid(account.gid)
                .env("HOME", &account.home)
                .env("USER", &account.name)
                .env("LOGNAME", &account.name);
        }
    }

    /// Creates a folder that belongs to the agent user. The server cannot look into
    /// that user's folders, so they are made by a program started as that user.
    pub fn make_dir(&self, path: &Path) -> io::Result<()> {
        let Some(account) = &self.account else {
            return std::fs::create_dir_all(path);
        };
        make_dir_as(account, path)
    }

    /// Lets the agent user read a folder or a file of the server.
    pub fn let_read(&self, path: &Path) -> io::Result<()> {
        self.share(path, 0o750, 0o640)
    }

    /// Lets the agent user create its own folders in one of the server.
    fn let_write(&self, folder: &Path) -> io::Result<()> {
        self.share(folder, 0o770, 0o660)
    }

    #[cfg(unix)]
    fn share(&self, path: &Path, folder_mode: u32, file_mode: u32) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let Some(account) = &self.account else {
            return Ok(());
        };
        let mode = if path.is_dir() { folder_mode } else { file_mode };
        std::os::unix::fs::chown(path, None, Some(account.gid))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }

    #[cfg(not(unix))]
    fn share(&self, _path: &Path, _folder_mode: u32, _file_mode: u32) -> io::Result<()> {
        Ok(())
    }
}

/// Starts the program's environment from nothing, then gives it the few variables of
/// the server's it may have.
fn inherit(command: &mut Command, environment: impl Iterator<Item = (OsString, OsString)>) {
    command.env_clear();
    for (name, value) in environment {
        let known = name.to_string_lossy();
        if INHERITED.contains(&known.as_ref()) || known.starts_with(INHERITED_PREFIX) {
            command.env(name, value);
        }
    }
}

/// The line of a user in the content of `/etc/passwd`.
fn lookup(passwd: &str, name: &str) -> Option<Account> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        if fields.next()? != name {
            return None;
        }
        let _password = fields.next()?;
        let uid = fields.next()?.parse().ok()?;
        let gid = fields.next()?.parse().ok()?;
        let _comment = fields.next()?;
        let home = fields.next()?;
        Some(Account {
            name: name.to_owned(),
            uid,
            gid,
            home: PathBuf::from(home),
        })
    })
}

/// Switches on the capabilities the binary is allowed: changing user and group to start
/// a program, and signalling it to stop it.
#[cfg(target_os = "linux")]
fn switch_on() -> Result<(), String> {
    use caps::{CapSet, Capability};
    for capability in [
        Capability::CAP_SETUID,
        Capability::CAP_SETGID,
        Capability::CAP_KILL,
    ] {
        caps::raise(None, CapSet::Effective, capability)
            .map_err(|error| format!("{capability} is not allowed to this server: {error}"))?;
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn switch_on() -> Result<(), String> {
    Err("running the agent as another user needs Linux".into())
}

#[cfg(unix)]
fn make_dir_as(account: &Account, path: &Path) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    let made = std::process::Command::new("mkdir")
        .args(["-p", "-m", "700", "--"])
        .arg(path)
        .uid(account.uid)
        .gid(account.gid)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .stdin(std::process::Stdio::null())
        .status()?;
    if made.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the agent user cannot create {}",
            path.display()
        )))
    }
}

#[cfg(not(unix))]
fn make_dir_as(_account: &Account, path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\n\
        askarr:x:1000:1000::/data:/usr/sbin/nologin\n\
        agent:x:1001:1001::/data/providers/home:/usr/sbin/nologin\n";

    #[test]
    fn a_user_is_found_by_its_name() {
        let agent = lookup(PASSWD, "agent").expect("agent");
        assert_eq!((agent.uid, agent.gid), (1001, 1001));
        assert_eq!(agent.home, PathBuf::from("/data/providers/home"));
        // A name that only starts like another one is not that user.
        assert_eq!(lookup(PASSWD, "age"), None);
        assert_eq!(lookup(PASSWD, "nobody"), None);
        assert_eq!(lookup("agent:x:not-a-number:1001::/home:/bin/sh", "agent"), None);
    }

    #[test]
    fn without_a_name_the_programs_run_as_the_server() {
        for name in [None, Some(""), Some("  ")] {
            let user = AgentUser::prepare(name);
            assert!(!user.is_separate());
            assert_eq!(user.problem(), None);
        }
    }

    #[test]
    fn a_user_that_does_not_exist_is_reported() {
        let user = AgentUser::prepare(Some("no-such-user-of-askarr"));
        assert!(!user.is_separate());
        assert!(user.problem().is_some());
    }

    #[test]
    fn a_program_gets_a_short_list_of_the_servers_environment() {
        let mut command = Command::new("true");
        let environment = [
            ("ASKARR_SECRET_KEY", "key"),
            ("ASKARR_DATABASE_URL", "postgres://user:password@db/askarr"),
            // Not Askarr's, and no business of an agent program either.
            ("POSTGRES_PASSWORD", "password"),
            ("ANTHROPIC_API_KEY", "sk-ant"),
            ("PATH", "/usr/bin"),
            ("TZ", "Europe/Paris"),
            ("LC_ALL", "fr_FR.UTF-8"),
            ("CLAUDE_CONFIG_DIR", "/data/providers/claude"),
        ]
        .into_iter()
        .map(|(name, value)| (OsString::from(name), OsString::from(value)));
        inherit(&mut command, environment);
        let kept: Vec<String> = command
            .as_std()
            .get_envs()
            .filter(|(_, value)| value.is_some())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        assert_eq!(kept, ["CLAUDE_CONFIG_DIR", "LC_ALL", "PATH", "TZ"]);
    }

    #[test]
    fn the_same_user_changes_nothing_on_disk() {
        let dir = tempfile::tempdir().expect("temp dir");
        let user = AgentUser::same().open_data_dir(dir.path());
        assert!(!user.is_separate());
        // Nothing was created for a second user that is not there.
        assert!(!dir.path().join("run").exists());
        let folder = dir.path().join("providers").join("codex");
        user.make_dir(&folder).expect("folder");
        assert!(folder.is_dir());
        user.let_read(&folder).expect("nothing to do");
    }
}
