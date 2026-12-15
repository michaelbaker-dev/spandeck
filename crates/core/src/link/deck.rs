//! A machine reached with `ssh`, added from the Control Deck
//! (DECISIONS.md, "Add a machine over SSH, from the deck", 14 Dec 2026).
//!
//! What `spandeck link add` does in a terminal, for an owner who is at
//! the deck: the host, the user name and, where the server wants one, the
//! password are typed into the dialog. The station the deck is open on
//! does the rest, in this order:
//!
//! 1. **One connection with the password**, which becomes spandeck's own
//!    control master for the link (signin.rs). A host never seen before
//!    has its key written down; one whose key changed is refused.
//! 2. **A key of spandeck's own** for this link is made here and added to
//!    `~/.ssh/authorized_keys` there, through that connection. Then the
//!    key is tried by itself.
//! 3. **`spandeck link add` itself** is run, through that connection: the
//!    far side is looked at, sent a release where it has none, set up to
//!    start, and the `[[link]]` is written. Nothing of that is done twice
//!    here.
//! 4. Where the key was taken, **no password is kept**: the link
//!    reconnects with the key. Where the server refuses keys, the
//!    password goes to this machine's keychain (keychain.rs), and the
//!    link signs in with it by itself, once each time its connection is
//!    gone.
//!
//! Only the owner, only at the station the deck is open on, never passed
//! on (rpc.rs), and only where adding machines is turned on (add.rs).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::AsyncBufReadExt;

use super::add::{carrier_of, config_with_link};
use super::mux::clean;
use super::plain_name;
use super::signin::{control, control_path, shared_connections, signin_argv_with};
use crate::askpass::Secret;
use crate::daemon::{invalid, Daemon, Result};

/// How long the far side may take: a release is sent through ssh.
const INSTALL_WAIT: Duration = Duration::from_secs(55 * 60);
const STEP_WAIT: Duration = Duration::from_secs(40);
const LOG_LINES: usize = 200;

/// A host as the owner types it: a name or an address, nothing ssh could
/// read as an option or a second word.
fn plain_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
}

fn plain_user(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 64
        && !user.starts_with('-')
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '$'))
}

/// Where this link's own key is kept: in the station's state folder,
/// which only its user can read.
pub fn key_file(state_dir: &Path, name: &str) -> PathBuf {
    state_dir.join("link-keys").join(name)
}

/// What the far side's shell is given to take the key: the line is added
/// to `authorized_keys` once, in a folder and a file only that user can
/// write. `public` is checked to be a key's line and nothing else.
fn take_key(public: &str) -> Option<String> {
    let public = public.trim();
    let plain = public.len() <= 1024
        && public.split(' ').count() >= 2
        && public
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " +/=-_.@".contains(c));
    plain.then(|| {
        format!(
            "umask 077; mkdir -p \"$HOME/.ssh\" && {{ grep -qxF '{public}' \"$HOME/.ssh/authorized_keys\" 2>/dev/null || printf '%s\\n' '{public}' >> \"$HOME/.ssh/authorized_keys\"; }}"
        )
    })
}

/// One run of a program whose output nobody needs but its last words.
async fn run(argv: &[String], wait: Duration) -> (bool, Vec<String>) {
    let mut cmd = std::process::Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    for var in [
        "SPANDECK_STATE_DIR",
        "SPANDECK_CONFIG_DIR",
        "SPANDECK_TOKEN",
        "SPANDECK_PANE",
        "SPANDECK_SOCKET",
    ] {
        cmd.env_remove(var);
    }
    spandeck_terminal::sys::no_window(&mut cmd);
    let mut cmd = tokio::process::Command::from(cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let Ok(child) = cmd.spawn() else {
        return (
            false,
            vec![format!(
                "`{}` could not be started on this machine",
                argv[0]
            )],
        );
    };
    match tokio::time::timeout(wait, child.wait_with_output()).await {
        Ok(Ok(out)) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr)
                .lines()
                .map(|l| clean(l, 200))
                .filter(|l| !l.is_empty())
                .take(10)
                .collect(),
        ),
        _ => (false, vec!["it did not finish in time".into()]),
    }
}

struct Job {
    name: String,
    cmd: Vec<String>,
    key: PathBuf,
    pane_env: bool,
    by: String,
}

impl Daemon {
    fn deck_set(&self, change: impl FnOnce(&mut Value)) {
        if let Some(job) = self.link.adding.lock().unwrap().as_mut() {
            change(job);
        }
    }

    fn deck_line(&self, line: &str) {
        let line = clean(line, 300);
        if line.is_empty() {
            return;
        }
        self.deck_set(|j| {
            if let Some(log) = j["log"].as_array_mut() {
                if log.len() < LOG_LINES {
                    log.push(json!(line));
                }
            }
        });
    }

    /// `link.add_status`: may machines be added here, is there a keychain,
    /// and how the last add stands.
    pub(crate) async fn link_deck_status(&self) -> Value {
        json!({
            "enabled": self.add_enabled(),
            "possible": shared_connections(),
            "keychain": crate::keychain::available().await,
            "station": self.station,
            "job": self.link.adding.lock().unwrap().clone(),
        })
    }

    /// `link.add`: add the machine `host`, reached with ssh as `user`.
    pub(crate) async fn link_deck_add(
        &self,
        params: &Value,
        password: Option<Secret>,
        by: &str,
    ) -> Result<Value> {
        if !self.add_enabled() {
            return Err(invalid(format!(
                "adding machines is turned off on {}: turn it on in the Add a machine dialog, or set `add_machines = true` in its config",
                self.station
            )));
        }
        if !shared_connections() {
            return Err(invalid(
                "this machine's ssh keeps no connection for later ones to use, so a machine cannot be added over ssh from the deck here. In a terminal: `spandeck link add you@host`",
            ));
        }
        let text = |key: &str| params[key].as_str().unwrap_or("").trim().to_string();
        let (host, user) = (text("host"), text("user"));
        if !plain_host(&host) {
            return Err(invalid(
                "the host is a name or an address: letters, digits, `.`, `-`, `_` and `:`",
            ));
        }
        // No user name is `ssh host`: the name ssh itself would use (the
        // `User` of the owner's `~/.ssh/config` for that host, else their
        // name on this machine).
        if !user.is_empty() && !plain_user(&user) {
            return Err(invalid(
                "the user name is letters, digits, `.`, `-` and `_`, or left empty for the one your ssh uses",
            ));
        }
        let port = match &params["port"] {
            Value::Null => None,
            v => match v.as_u64().filter(|p| (1..=65535).contains(p)) {
                Some(p) => Some(p),
                None => return Err(invalid("the port is a number from 1 to 65535")),
            },
        };
        let destination = if user.is_empty() {
            host.clone()
        } else {
            format!("{user}@{host}")
        };
        let default = carrier_of(std::slice::from_ref(&destination))
            .map_err(invalid)?
            .1;
        let name = match text("name") {
            n if n.is_empty() => default.unwrap_or_default(),
            n => n,
        };
        if !plain_name(&name) {
            return Err(invalid(
                "give the link a name: 1 to 32 letters, digits, `-`, `_` or `.`",
            ));
        }
        let key = key_file(&self.paths.state_dir, &name);
        let mut typed = vec!["-i".to_string(), key.to_string_lossy().into_owned()];
        if let Some(port) = port {
            typed.extend(["-p".to_string(), port.to_string()]);
        }
        typed.push(destination);
        let cmd = carrier_of(&typed).map_err(invalid)?.0;
        // Before anything is done on the far side: can the link be written?
        let cfg = crate::paths::Config::load(&self.paths)
            .map_err(|e| invalid(format!("the config file does not read: {e}")))?;
        if cfg.link.iter().any(|l| l.name == name) {
            return Err(invalid(format!(
                "there is a link named {name} already: give this one another name, or remove that one under Links"
            )));
        }
        let file = self.paths.config_file();
        let now = std::fs::read_to_string(&file).unwrap_or_default();
        config_with_link(&now, &name, &cmd)
            .map_err(|e| invalid(format!("{} cannot take the link: {e}", file.display())))?;
        {
            let mut adding = self.link.adding.lock().unwrap();
            if adding.as_ref().is_some_and(|j| j["running"] == json!(true)) {
                return Err(invalid("a machine is being added over ssh already"));
            }
            *adding = Some(json!({
                "name": name, "host": host, "user": user, "port": port,
                "running": true, "stage": "connecting", "log": [],
                "failed": null, "wants_password": false,
                "key": false, "kept": false,
            }));
        }
        self.record(
            "link.add",
            None,
            None,
            None,
            Some(by),
            json!({"link": name, "host": host, "user": user, "outcome": "started",
                "with_password": password.is_some()}),
        );
        let job = Job {
            name,
            cmd,
            key,
            pane_env: params["pane_env"].as_bool().unwrap_or(false),
            by: by.to_string(),
        };
        let me = self.clone();
        tokio::spawn(async move {
            let out = me.deck_run(&job, password).await;
            let failed = out.as_ref().err().cloned();
            if failed.is_some() {
                // Nothing is left behind of an add that did not finish:
                // the connection, and a key no link uses.
                let path = control_path(&me, &job.name);
                if path.exists() {
                    control(&job.cmd, &path, "exit").await;
                    let _ = std::fs::remove_file(&path);
                }
                let linked = crate::paths::Config::load(&me.paths)
                    .is_ok_and(|c| c.link.iter().any(|l| l.name == job.name));
                if !linked {
                    let _ = std::fs::remove_file(&job.key);
                    let _ = std::fs::remove_file(job.key.with_extension("pub"));
                }
            }
            me.deck_set(|j| {
                j["running"] = json!(false);
                j["stage"] = json!(if failed.is_some() { "failed" } else { "done" });
                j["failed"] = json!(failed);
            });
            let status = me.link.adding.lock().unwrap().clone().unwrap_or_default();
            me.record(
                "link.add",
                None,
                None,
                None,
                Some(&job.by),
                json!({"link": job.name, "outcome": if failed.is_some() { "failed" } else { "added" },
                    "key": status["key"], "kept": status["kept"], "why": failed}),
            );
        });
        Ok(self.link_deck_status().await)
    }

    async fn deck_run(
        &self,
        job: &Job,
        password: Option<Secret>,
    ) -> std::result::Result<(), String> {
        let name = &job.name;
        // The second copy: for the keychain, and only if the key is not
        // taken. Wiped when this ends, whichever way.
        let keep = password.as_ref().map(|p| p.copy());

        // The link's own key.
        if let Some(dir) = job.key.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        if !job.key.exists() {
            let argv: Vec<String> = [
                "ssh-keygen",
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-C",
                &format!("spandeck-link-{name}"),
                "-f",
                &job.key.to_string_lossy(),
            ]
            .map(String::from)
            .to_vec();
            let (ok, said) = run(&argv, STEP_WAIT).await;
            if !ok {
                return Err(format!(
                    "a key for the link could not be made on this machine (ssh-keygen): {}",
                    said.join(" ")
                ));
            }
        }

        // 1. One connection, with the password if the server wants one.
        self.deck_line(&format!("Connecting to {name} with this machine's ssh."));
        let path = control_path(self, name);
        if path.exists() {
            control(&job.cmd, &path, "exit").await;
            let _ = std::fs::remove_file(&path);
        }
        let with_password = password.is_some();
        let argv = signin_argv_with(&job.cmd, &path, true);
        if let Err((asked, timed_out, lines)) = self.signin_run(name, argv, &path, password).await {
            let said = lines.join(" ");
            let low = said.to_lowercase();
            return Err(
                if low.contains("host key verification failed")
                    || low.contains("identification has changed")
                {
                    format!("the key of the host has changed since this machine last connected to it, so nothing was sent. If that is expected, remove its old line from ~/.ssh/known_hosts on this machine and try again. ({said})")
                } else if timed_out {
                    format!("connecting did not finish in time. Nothing is tried again by itself. ({said})")
                } else if asked {
                    "the password was not taken. It is not tried again by itself: an account can lock after a few wrong passwords. Check it and try once more".to_string()
                } else if low.contains("permission denied") {
                    self.deck_set(|j| j["wants_password"] = json!(true));
                    if with_password {
                        format!("ssh did not ask for a password, so the one you gave was not used; it wants something a deck cannot give (a code, a touch, a key's passphrase). In a terminal on this machine: `spandeck link add {}`. ({said})", job.cmd.last().cloned().unwrap_or_default())
                    } else {
                        "it wants a password: type it and try again".to_string()
                    }
                } else {
                    format!("ssh could not connect: {said}")
                },
            );
        }

        // 2. The key, through that connection; then tried by itself.
        self.deck_set(|j| j["stage"] = json!("key"));
        let through = |last: &str| -> Vec<String> {
            let mut argv = vec![
                job.cmd[0].clone(),
                "-T".into(),
                "-S".into(),
                path.to_string_lossy().into_owned(),
                "-o".into(),
                "ControlMaster=no".into(),
                "-o".into(),
                "BatchMode=yes".into(),
            ];
            argv.extend(job.cmd[1..].iter().cloned());
            argv.push(last.to_string());
            argv
        };
        let public = std::fs::read_to_string(job.key.with_extension("pub")).unwrap_or_default();
        let mut key_ok = false;
        if let Some(take) = take_key(&public) {
            let (sent, _) = run(&through(&take), STEP_WAIT).await;
            if sent {
                let mut alone = vec![job.cmd[0].clone(), "-T".into(), "-S".into(), "none".into()];
                for option in [
                    "BatchMode=yes",
                    "IdentitiesOnly=yes",
                    "StrictHostKeyChecking=yes",
                    "ConnectTimeout=20",
                ] {
                    alone.extend(["-o".to_string(), option.to_string()]);
                }
                alone.extend(job.cmd[1..].iter().cloned());
                alone.push("true".into());
                key_ok = run(&alone, STEP_WAIT).await.0;
            }
        }
        self.deck_set(|j| j["key"] = json!(key_ok));
        self.deck_line(if key_ok {
            "A key made for this link was added there: it reconnects with the key, and no password is kept."
        } else {
            "The server did not take a key for this link."
        });

        // 3. `spandeck link add`, through the same connection.
        self.deck_set(|j| j["stage"] = json!("installing"));
        // This program itself, which knows how it is being run here; the
        // one on the PATH may be another build.
        let me = std::env::current_exe()
            .ok()
            .filter(|p| p.is_file())
            .unwrap_or_else(|| self.exe.clone());
        let mut cmd = std::process::Command::new(me);
        cmd.args(["link", "add", "--name", name]);
        cmd.arg(if job.pane_env {
            "--pane-env"
        } else {
            "--no-pane-env"
        });
        cmd.args(&job.cmd[1..]);
        cmd.env("SPANDECK_LINK_CONTROL", &path)
            .env_remove("SPANDECK_TOKEN")
            .env_remove("SPANDECK_PANE");
        spandeck_terminal::sys::no_window(&mut cmd);
        let mut cmd = tokio::process::Command::from(cmd);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("spandeck could not be started on this machine: {e}"))?;
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let lines = |from: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>| {
            let me = self.clone();
            tokio::spawn(async move {
                let Some(from) = from else { return };
                let mut read = tokio::io::BufReader::new(from).lines();
                while let Ok(Some(line)) = read.next_line().await {
                    me.deck_line(&line);
                }
            })
        };
        let (a, b) = (
            lines(out.map(|o| Box::new(o) as _)),
            lines(err.map(|e| Box::new(e) as _)),
        );
        let ended = tokio::time::timeout(INSTALL_WAIT, child.wait()).await;
        if ended.is_err() {
            let _ = child.kill().await;
        }
        let _ = tokio::time::timeout(Duration::from_secs(1), async {
            let _ = a.await;
            let _ = b.await;
        })
        .await;
        match ended {
            Ok(Ok(status)) if status.success() => {}
            Ok(_) => {
                return Err(format!(
                "{name} was not set up: what was said is above. Nothing is tried again by itself"
            ))
            }
            Err(_) => return Err(format!("setting {name} up did not finish in time")),
        }

        // 4. Where no key was taken, the password is kept, if there is a
        // keychain here to keep it in.
        if !key_ok {
            let kept = match &keep {
                Some(keep) => crate::keychain::set(name, keep).await,
                None => false,
            };
            self.deck_set(|j| j["kept"] = json!(kept));
            self.deck_line(if kept {
                "The password is kept in this machine's keychain: the link signs in with it by itself when its connection is gone, once."
            } else if keep.is_some() {
                "This machine has no keychain to keep the password in: when the link's connection is gone you are asked to sign in (Links)."
            } else {
                "When the link's connection is gone you are asked to sign in (Links)."
            });
        }
        self.deck_set(|j| j["stage"] = json!("opening"));
        let _ = self.link_reload();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the owner types is a host and a user name and never a word of
    /// ssh's own or of a shell's.
    #[test]
    fn a_host_and_a_user_name_are_only_what_they_are() {
        for host in ["devbox", "dev-1.corp.example", "10.0.0.7", "fe80::1"] {
            assert!(plain_host(host), "{host}");
        }
        for host in ["", "-oProxyCommand=x", "a b", "a;b", "a@b", "$(x)", "a/b"] {
            assert!(!plain_host(host), "{host}");
        }
        for user in ["me", "m.baker", "svc_build-2"] {
            assert!(plain_user(user), "{user}");
        }
        for user in ["", "-l", "a b", "a@b", "a'b", "a;b"] {
            assert!(!plain_user(user), "{user}");
        }
    }

    /// The line the far side's shell is given holds the key between
    /// single quotes: only a key's own characters may be in it.
    #[test]
    fn only_a_keys_line_is_ever_given_to_the_far_shell() {
        let line = take_key("ssh-ed25519 AAAAC3Nza+/= spandeck-link-devbox\n").unwrap();
        assert!(line.contains("grep -qxF 'ssh-ed25519 AAAAC3Nza+/= spandeck-link-devbox'"));
        assert!(line.contains("umask 077"));
        for bad in [
            "",
            "ssh-ed25519",
            "ssh-ed25519 A' ; rm -rf ~ '",
            "a b\nc d",
            "a $(x)",
        ] {
            assert!(take_key(bad).is_none(), "{bad}");
        }
    }
}
