//! Signing a link in with a password, once (DECISIONS.md, "A fleet over
//! SSH": "Reconnecting: one sign-in, a notice, the deck").
//!
//! A link is always tried first as before: `BatchMode`, the owner's own
//! configuration, no question. When ssh then wants a password, the owner
//! gives it once, at this station, and it is used for **one** connection:
//! spandeck's own control master for that link, at a socket in the
//! station's own folder. Carriers started afterwards go through that
//! socket and need no password, until that connection itself is gone
//! (the machine slept, the network changed, a reboot).
//!
//! It is never the owner's `ControlPath`: `-S` is given first, so the
//! owner's shared connections and the forwards on them are not used,
//! replaced or closed.
//!
//! The password is held in memory, handed to ssh's askpass helper once,
//! and wiped (askpass.rs). A wrong one is said and never tried again by
//! itself: NumberOfPasswordPrompts=1, and the helper answers one prompt.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt};

use super::mux::clean;
use super::near::Near;
use super::{is_ssh, SSH_OPTIONS};
use crate::askpass::{Answering, Secret};
use crate::daemon::{invalid, Daemon, Result};

/// How long one sign-in may take: the connection, the password, a slow
/// directory server behind it.
const SIGNIN_WAIT: Duration = Duration::from_secs(60);
/// "A few tries a minute, then a wait": an account locks after a few
/// wrong passwords, and nothing here may be what locks it.
pub(crate) const TRIES: usize = 3;
pub(crate) const TRIES_IN: Duration = Duration::from_secs(60);

/// Can this machine's ssh keep a connection for later ones to use? The
/// OpenSSH that Windows ships cannot (it has no control sockets), so
/// there a link that wants a password is signed in to in a terminal, as
/// before.
pub(crate) fn shared_connections() -> bool {
    !spandeck_terminal::sys::WINDOWS
}

/// May this link be signed in to here: carried by ssh, on a machine
/// whose ssh keeps connections.
pub(crate) fn possible(cmd: &[String]) -> bool {
    shared_connections() && cmd.first().is_some_and(|p| is_ssh(p))
}

/// Where spandeck's own control socket for a link is: beside the
/// station's socket, where only its user can reach, under a short name
/// (a socket's path is limited to about a hundred bytes).
pub(crate) fn control_path(d: &Daemon, name: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(name.as_bytes());
    let tag: String = digest.iter().take(5).map(|b| format!("{b:02x}")).collect();
    d.paths.socket().with_file_name(format!("l{tag}.ctl"))
}

/// The one connection a sign-in makes: the link's options without
/// `BatchMode`, spandeck's control socket as the master, one password
/// prompt, the owner's own arguments, and a command that does nothing.
/// With `ControlPersist` the connection stays when that command has
/// ended.
pub fn signin_argv(cmd: &[String], control: &std::path::Path) -> Vec<String> {
    signin_argv_with(cmd, control, false)
}

/// The same, for a machine being added from the deck (`first`): a host
/// never seen before has its key written down (ssh's own `accept-new`),
/// since nobody is at a terminal to be asked; a key that has changed is
/// refused as ever.
pub fn signin_argv_with(cmd: &[String], control: &std::path::Path, first: bool) -> Vec<String> {
    let Some(program) = cmd.first() else {
        return vec![];
    };
    let mut argv = vec![program.clone(), "-T".into()];
    // `-S`, not `-o ControlPath=`: an option's value is split at spaces,
    // and a state folder may have one in its name.
    argv.push("-S".into());
    argv.push(control.to_string_lossy().into_owned());
    let own = [
        "ControlMaster=yes",
        "ControlPersist=yes",
        "NumberOfPasswordPrompts=1",
    ];
    for option in own
        .iter()
        .chain(SSH_OPTIONS.iter().filter(|o| **o != "BatchMode=yes"))
    {
        argv.push("-o".into());
        argv.push(if first && *option == "StrictHostKeyChecking=yes" {
            "StrictHostKeyChecking=accept-new".to_string()
        } else {
            (*option).to_string()
        });
    }
    argv.extend(cmd[1..].iter().cloned());
    argv.push("true".into());
    argv
}

/// `ssh -O <what>` for spandeck's control socket: `check` (is the
/// connection there?) and `exit` (end it).
fn control_argv(cmd: &[String], control: &std::path::Path, what: &str) -> Vec<String> {
    let mut argv = vec![
        cmd[0].clone(),
        "-S".into(),
        control.to_string_lossy().into_owned(),
        "-O".into(),
        what.into(),
    ];
    argv.extend(cmd[1..].iter().cloned());
    argv
}

pub(crate) async fn control(cmd: &[String], path: &std::path::Path, what: &str) -> bool {
    let argv = control_argv(cmd, path, what);
    let mut c = std::process::Command::new(&argv[0]);
    c.args(&argv[1..]);
    spandeck_terminal::sys::no_window(&mut c);
    let mut c = tokio::process::Command::from(c);
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    matches!(
        tokio::time::timeout(Duration::from_secs(4), c.status()).await,
        Ok(Ok(status)) if status.success()
    )
}

/// The control socket a carrier of this link is to go through: the one a
/// sign-in made, when its connection is still there. One that is gone is
/// tidied away, and the link is then tried as it always was, with the
/// owner's own configuration.
pub(crate) async fn usable(d: &Daemon, link: &Near) -> Option<PathBuf> {
    if !possible(&link.cmd) {
        return None;
    }
    let path = control_path(d, &link.name);
    if !path.exists() {
        return None;
    }
    if control(&link.cmd, &path, "check").await {
        return Some(path);
    }
    let _ = std::fs::remove_file(&path);
    None
}

/// End the connection a sign-in made: the link is held closed, or is no
/// longer in the configuration.
pub(crate) async fn forget(d: &Daemon, link: &Near) {
    if !possible(&link.cmd) {
        return;
    }
    let path = control_path(d, &link.name);
    if path.exists() {
        control(&link.cmd, &path, "exit").await;
        let _ = std::fs::remove_file(&path);
    }
}

/// What ssh's own words mean after a sign-in that did not work. Only
/// local names and ssh's last line, as text, are in the sentence.
pub fn failure(name: &str, asked: bool, timed_out: bool, lines: &[String]) -> String {
    let all = lines.join("\n").to_lowercase();
    let last = lines.last().cloned().unwrap_or_default();
    let said = match last.is_empty() {
        true => String::new(),
        false => format!(" (ssh: {last})"),
    };
    if all.contains("host key verification failed")
        || all.contains("remote host identification has changed")
    {
        return format!(
            "ssh does not know the host's key for the link {name}, or the key has changed{said}. spandeck accepts no host key for you: connect once in a terminal and answer ssh there, then sign in again"
        );
    }
    if timed_out {
        return format!(
            "signing in to the link {name} did not finish in {} seconds{said}. Nothing is tried again by itself",
            SIGNIN_WAIT.as_secs()
        );
    }
    if asked {
        return format!(
            "the password was not taken for the link {name}{said}. It is not tried again by itself: an account can lock after a few wrong passwords. Check it, and sign in once more"
        );
    }
    format!(
        "ssh did not ask for a password for the link {name}{said}, so the one you gave was not used. If it wants a key's passphrase, a code or a touch, connect once in a terminal, then `spandeck link up {name}`"
    )
}

impl Daemon {
    /// `link.unlock`: sign a link in with the password the owner typed.
    /// One connection is made; see the top of this file.
    /// `keep`: a second copy of the password, when the owner asked for it
    /// to be kept in this machine's keychain once it has been taken.
    pub(crate) async fn link_unlock(
        &self,
        link: Arc<Near>,
        password: Secret,
        keep: Option<Secret>,
    ) -> Result<Value> {
        let name = link.name.clone();
        if !link.cmd.first().is_some_and(|p| is_ssh(p)) {
            return Err(invalid(format!(
                "the link {name} is not carried by ssh: there is nothing to sign in to"
            )));
        }
        if !shared_connections() {
            return Err(invalid(format!(
                "this machine's ssh keeps no connection for later ones to use, so a password given here would be asked for again at every reconnection. Sign in in a terminal instead (`{} true`), then `spandeck link up {name}`",
                super::near::typed(&link.cmd)
            )));
        }
        if !link.try_now() {
            return Err(invalid(format!(
                "{TRIES} sign-ins to the link {name} were tried within a minute. Wait a minute: an account can lock after a few wrong passwords"
            )));
        }
        if link.signing.swap(true, Ordering::SeqCst) {
            return Err(invalid(format!(
                "the link {name} is being signed in to already"
            )));
        }
        let out = self.link_unlock_run(&link, password).await;
        link.signing.store(false, Ordering::SeqCst);
        match out {
            Ok(()) => {
                let kept = match keep {
                    Some(keep) => crate::keychain::set(&name, &keep).await,
                    None => false,
                };
                self.record(
                    "link.signed_in",
                    None,
                    None,
                    None,
                    Some("you"),
                    json!({"link": name, "kept": kept}),
                );
                link.signed_in();
                let mut view = link.view();
                view["kept"] = json!(kept);
                Ok(view)
            }
            Err((why, _)) => {
                self.record(
                    "link.signin_failed",
                    None,
                    None,
                    None,
                    Some("you"),
                    json!({"link": name, "why": why}),
                );
                Err(invalid(why))
            }
        }
    }

    /// The link is tried once with the password kept for it in this
    /// machine's keychain, when there is one (keychain.rs). True: its
    /// connection is made and the link is being tried through it. A
    /// password the server refused is taken out of the keychain at once
    /// and never tried again: an account can lock after a few.
    pub(crate) async fn link_saved_signin(&self, link: &Near) -> bool {
        if !possible(&link.cmd) || !shared_connections() {
            return false;
        }
        let Some(password) = crate::keychain::get(&link.name).await else {
            return false;
        };
        if !link.try_now() || link.signing.swap(true, Ordering::SeqCst) {
            return false;
        }
        let out = self.link_unlock_run(link, password).await;
        link.signing.store(false, Ordering::SeqCst);
        let (kind, data) = match &out {
            Ok(()) => ("link.signed_in", json!({"link": link.name, "saved": true})),
            Err((why, asked)) => {
                if *asked {
                    crate::keychain::delete(&link.name).await;
                }
                (
                    "link.signin_failed",
                    json!({"link": link.name, "saved": true, "forgotten": asked, "why": why}),
                )
            }
        };
        self.record(kind, None, None, None, Some("spandeck"), data);
        if out.is_ok() {
            link.signed_in();
        }
        out.is_ok()
    }

    /// What failed, and whether ssh was handed the password (so that it
    /// was the password that was refused).
    async fn link_unlock_run(
        &self,
        link: &Near,
        password: Secret,
    ) -> std::result::Result<(), (String, bool)> {
        let path = control_path(self, &link.name);
        // A connection from an earlier sign-in that is still there needs
        // no second one.
        if path.exists() {
            if control(&link.cmd, &path, "check").await {
                return Ok(());
            }
            let _ = std::fs::remove_file(&path);
        }
        let argv = signin_argv(&link.cmd, &path);
        self.signin_run(&link.name, argv, &path, Some(password))
            .await
            .map_err(|(asked, timed_out, lines)| {
                (failure(&link.name, asked, timed_out, &lines), asked)
            })
    }

    /// One run of ssh that is to become the control master at `path`,
    /// answered by the askpass helper. Failing, it says whether the
    /// password was handed over, whether it ran out of time, and what ssh
    /// said.
    pub(crate) async fn signin_run(
        &self,
        name: &str,
        argv: Vec<String>,
        path: &std::path::Path,
        password: Option<Secret>,
    ) -> std::result::Result<(), (bool, bool, Vec<String>)> {
        let cannot = |why: String| (false, false, vec![why]);
        let answering = Answering::start(&self.paths.socket(), password).map_err(|e| {
            cannot(format!(
                "this station could not make the socket ssh asks at: {e}"
            ))
        })?;
        let mut cmd = std::process::Command::new(&argv[0]);
        cmd.args(&argv[1..]);
        for var in [
            "SPANDECK_STATE_DIR",
            "SPANDECK_CONFIG_DIR",
            "SPANDECK_PANE",
            "SPANDECK_SOCKET",
        ] {
            cmd.env_remove(var);
        }
        spandeck_terminal::sys::no_window(&mut cmd);
        let mut cmd = tokio::process::Command::from(cmd);
        answering.env(&mut cmd, &self.exe);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| {
            cannot(format!(
                "`{}` could not be started on this machine: {e}",
                argv[0]
            ))
        })?;
        let stderr = child.stderr.take();
        let said = tokio::spawn(async move {
            let mut lines: Vec<String> = vec![];
            let Some(stderr) = stderr else { return lines };
            let mut read = tokio::io::BufReader::new(stderr.take(16 * 1024)).lines();
            while let Ok(Some(line)) = read.next_line().await {
                let line = clean(&line, 200);
                if !line.is_empty() && lines.len() < 20 {
                    lines.push(line);
                }
            }
            lines
        });
        let began = Instant::now();
        let ended = tokio::time::timeout(SIGNIN_WAIT, child.wait()).await;
        let timed_out = ended.is_err();
        if timed_out {
            let _ = child.kill().await;
        }
        let lines = tokio::time::timeout(Duration::from_millis(500), said)
            .await
            .ok()
            .and_then(|l| l.ok())
            .unwrap_or_default();
        let asked = answering.asked();
        drop(answering);
        tracing::info!(link = %name, ms = began.elapsed().as_millis() as u64, asked, "a link's sign-in ended");
        match ended {
            Ok(Ok(status)) if status.success() => Ok(()),
            _ => {
                let _ = std::fs::remove_file(path);
                Err((asked, timed_out, lines))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's rule (issue #2): the sign-in is one connection with
    /// the link's options and without `BatchMode`, it becomes spandeck's
    /// own control master, and "it is never the owner's ControlPath".
    /// ssh takes the first value given, so spandeck's socket and options
    /// must come before every word of the owner's.
    #[test]
    fn a_sign_in_is_one_connection_at_spandecks_own_socket_never_the_owners() {
        let cmd: Vec<String> = [
            "ssh",
            "-o",
            "ControlPath=~/.ssh/cm-%r@%h",
            "-S",
            "/home/me/.ssh/mine",
            "me@devbox",
        ]
        .map(String::from)
        .to_vec();
        let ours = std::path::Path::new("/state dir/l0123456789.ctl");
        let argv = signin_argv(&cmd, ours);
        assert_eq!(argv[..4], ["ssh", "-T", "-S", "/state dir/l0123456789.ctl"]);
        let owners = argv.iter().position(|a| a == "/home/me/.ssh/mine").unwrap();
        let at = |what: &str| argv.iter().position(|a| a == what).unwrap();
        for first in [
            "ControlMaster=yes",
            "ControlPersist=yes",
            "NumberOfPasswordPrompts=1",
            "StrictHostKeyChecking=yes",
            "ClearAllForwardings=yes",
        ] {
            assert!(at(first) < owners, "{first} comes after the owner's words");
        }
        assert!(!argv.iter().any(|a| a.contains("BatchMode")), "{argv:?}");
        assert_eq!(argv.last().unwrap(), "true");
        // And the carrier that follows goes through it, still with
        // `BatchMode`, and never as a master.
        let carrier = crate::link::carrier_argv_through(&cmd, Some(ours));
        assert_eq!(
            carrier[..4],
            ["ssh", "-T", "-S", "/state dir/l0123456789.ctl"]
        );
        assert!(carrier.iter().any(|a| a == "ControlMaster=no"));
        assert!(carrier.iter().any(|a| a == "BatchMode=yes"));
        // With no sign-in made, the carrier is word for word what it was.
        assert_eq!(
            crate::link::carrier_argv_through(&cmd, None),
            crate::link::carrier_argv(&cmd)
        );
        assert!(!crate::link::carrier_argv(&cmd)
            .iter()
            .any(|a| a == "ControlMaster=no"));
    }

    /// "A wrong password is said plainly and never tried again by
    /// itself", and what the far side or ssh said is only ever text in a
    /// sentence made of local names.
    #[test]
    fn a_sign_in_that_failed_says_which_way_and_nothing_is_tried_again() {
        let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let wrong = failure(
            "devbox",
            true,
            false,
            &lines(&["me@devbox: Permission denied (publickey,password)."]),
        );
        assert!(
            wrong.contains("the password was not taken for the link devbox"),
            "{wrong}"
        );
        assert!(wrong.contains("not tried again"), "{wrong}");
        let key = failure(
            "devbox",
            false,
            false,
            &lines(&["Host key verification failed."]),
        );
        assert!(
            key.contains("spandeck accepts no host key for you"),
            "{key}"
        );
        let unasked = failure(
            "devbox",
            false,
            false,
            &lines(&["me@devbox: Permission denied (publickey)."]),
        );
        assert!(
            unasked.contains("ssh did not ask for a password"),
            "{unasked}"
        );
        assert!(failure("devbox", true, true, &[]).contains("did not finish"));
    }
}
