//! A link's password, kept in this machine's own keychain (DECISIONS.md,
//! "Add a machine over SSH, from the deck", 14 Dec 2026).
//!
//! Only for a link whose server refuses keys, and only when the owner
//! asked for it: the password is then kept by the system's own store (the
//! login keychain of macOS, the Secret Service of a Linux desktop), never
//! in a file of spandeck's, a log, an event or a command line. spandeck
//! reads it back for one thing: to sign that link in again, once, when its
//! connection is gone (link/signin.rs). One that the server refuses is
//! taken out at once.
//!
//! The store is spoken to through its own program (`security`,
//! `secret-tool`), and the password goes to it on standard input, as
//! hexadecimal digits: nothing of it can be read as a word of a command.
//! Where there is no such store (a server without a desktop, Windows,
//! whose ssh keeps no connection a password could be used for), nothing
//! is kept and the owner is asked, as before.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;

use crate::askpass::Secret;

/// What the entries are filed under.
const SERVICE: &str = "spandeck-link";
const WAIT: Duration = Duration::from_secs(10);

#[cfg(target_os = "macos")]
const PROGRAM: &str = "/usr/bin/security";
#[cfg(not(target_os = "macos"))]
const PROGRAM: &str = "secret-tool";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// Run the store's program: what it is given on standard input, and what
/// it said (its exit, its output, whether it complained).
async fn run(args: &[&str], input: Option<String>) -> Option<(bool, String, bool)> {
    if cfg!(windows) {
        return None;
    }
    let mut cmd = std::process::Command::new(PROGRAM);
    cmd.args(args);
    for var in ["SPANDECK_TOKEN", "SPANDECK_PANE", "SPANDECK_SOCKET"] {
        cmd.env_remove(var);
    }
    spandeck_terminal::sys::no_window(&mut cmd);
    let mut cmd = tokio::process::Command::from(cmd);
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    let mut child = cmd.spawn().ok()?;
    if let (Some(mut stdin), Some(mut text)) = (child.stdin.take(), input) {
        let _ = stdin.write_all(text.as_bytes()).await;
        let _ = stdin.shutdown().await;
        // The digits of a password: not left behind in memory.
        // SAFETY: zeroes are valid UTF-8.
        unsafe { text.as_bytes_mut().fill(0) };
    }
    let out = tokio::time::timeout(WAIT, child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        !out.stderr.is_empty(),
    ))
}

/// Is there a store here that a password can be kept in? Asked of the
/// store itself, and remembered for a minute.
pub async fn available() -> bool {
    use std::sync::Mutex;
    use std::time::Instant;
    static KNOWN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if let Some((at, yes)) = *KNOWN.lock().unwrap() {
        if at.elapsed() < Duration::from_secs(60) {
            return yes;
        }
    }
    let yes = if cfg!(target_os = "macos") {
        std::path::Path::new(PROGRAM).exists()
    } else if cfg!(windows) {
        false
    } else {
        // Looking up what is not there: a store that answers says so
        // without a word; no store, or no session to reach it in, says
        // why.
        matches!(
            run(&["lookup", "service", SERVICE, "account", ".probe"], None).await,
            Some((_, _, false))
        )
    };
    *KNOWN.lock().unwrap() = Some((Instant::now(), yes));
    yes
}

/// Keep the password of the link `name`. Says whether it was kept.
pub async fn set(name: &str, password: &Secret) -> bool {
    if !crate::link::plain_name(name) || !available().await {
        return false;
    }
    let digits = hex(password.bytes());
    let done = if cfg!(target_os = "macos") {
        // `security -i` reads its commands from standard input: the
        // digits are on no command line.
        let line = format!("add-generic-password -U -s {SERVICE} -a {name} -l \"spandeck link {name}\" -w {digits}\n");
        let mut digits = digits;
        unsafe { digits.as_bytes_mut().fill(0) };
        run(&["-i"], Some(line)).await
    } else {
        let label = format!("spandeck link {name}");
        run(
            &[
                "store", "--label", &label, "service", SERVICE, "account", name,
            ],
            Some(digits),
        )
        .await
    };
    matches!(done, Some((true, _, _))) && get(name).await.is_some()
}

/// The password kept for the link `name`, if one is.
pub async fn get(name: &str) -> Option<Secret> {
    if !crate::link::plain_name(name) || !available().await {
        return None;
    }
    let out = if cfg!(target_os = "macos") {
        run(
            &["find-generic-password", "-s", SERVICE, "-a", name, "-w"],
            None,
        )
        .await
    } else {
        run(&["lookup", "service", SERVICE, "account", name], None).await
    };
    let (true, mut text, _) = out? else {
        return None;
    };
    let bytes = unhex(&text);
    unsafe { text.as_bytes_mut().fill(0) };
    bytes.map(Secret::from_bytes)
}

/// Take the password of the link `name` out.
pub async fn delete(name: &str) {
    if !crate::link::plain_name(name) || !available().await {
        return;
    }
    if cfg!(target_os = "macos") {
        run(
            &["delete-generic-password", "-s", SERVICE, "-a", name],
            None,
        )
        .await;
    } else {
        run(&["clear", "service", SERVICE, "account", name], None).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A password is any bytes; what the store's program is given is
    /// digits only, and comes back as it went.
    #[test]
    fn a_password_goes_to_the_store_as_digits_and_comes_back_whole() {
        let password = "p w'\"; rm -rf ~ \\ é\n";
        let digits = hex(password.as_bytes());
        assert!(digits.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(unhex(&format!("{digits}\n")).unwrap(), password.as_bytes());
        assert!(unhex("zz").is_none() && unhex("abc").is_none() && unhex("").is_none());
    }
}
