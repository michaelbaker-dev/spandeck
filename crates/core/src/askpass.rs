//! ssh's questions answered without a terminal: the password a person
//! typed, given to ssh once, through the helper ssh runs to ask
//! (`SSH_ASKPASS`, which is this same program: cli `askpass`).
//!
//! Add a machine (add.rs) and a link's sign-in (link/signin.rs) both use
//! it. Nothing secret is in ssh's arguments or environment: the helper
//! gets the password over a socket only this user can open, once, and
//! only for a prompt that asks for a password. The nonce in the
//! environment only proves the helper is ssh's.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use crate::paths::random_token;

/// A password held for one connection. Wiped when dropped. Deliberately has
/// no `Debug`, `Display`, `Clone` or `Serialize`.
pub struct Secret(Vec<u8>);

impl Secret {
    pub fn new(text: String) -> Secret {
        Secret(text.into_bytes())
    }

    pub(crate) fn from_bytes(bytes: Vec<u8>) -> Secret {
        Secret(bytes)
    }

    /// A second copy, for the one case there are two uses: the
    /// connection, and the keychain once the connection has taken it.
    pub(crate) fn copy(&self) -> Secret {
        Secret(self.0.clone())
    }

    /// For the keychain alone (keychain.rs).
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.fill(0);
    }
}

/// Answer ssh's askpass helper. The password goes out once, for a prompt
/// that asks for a password, to a helper that knows the nonce. A second
/// prompt (the first password was wrong) gets nothing, so ssh gives up
/// instead of trying again.
pub(crate) async fn serve(
    mut listener: spandeck_terminal::sys::local::Listener,
    nonce: String,
    mut password: Option<Secret>,
    asked: Arc<AtomicBool>,
) {
    loop {
        let Ok(stream) = listener.accept().await else {
            return;
        };
        let (read, mut write) = tokio::io::split(stream);
        let mut lines = BufReader::new(read.take(4096)).lines();
        let two = tokio::time::timeout(Duration::from_secs(5), async {
            let nonce = lines.next_line().await.ok().flatten()?;
            let prompt = lines.next_line().await.ok().flatten()?;
            Some((nonce, prompt))
        })
        .await;
        let Ok(Some((theirs, prompt))) = two else {
            continue;
        };
        if !crate::rpc::constant_eq(&theirs, &nonce) {
            continue;
        }
        let prompt = prompt.to_lowercase();
        if prompt.contains("password") && !prompt.contains("passphrase") {
            if let Some(secret) = password.take() {
                asked.store(true, Ordering::SeqCst);
                let _ = write.write_all(&secret.0).await;
            }
        }
        let _ = write.shutdown().await;
    }
}

/// The helper's end for one run of ssh: its socket, what ssh's
/// environment must say, and whether ssh asked for the password. Dropped,
/// the listener ends (which wipes a password ssh never asked for) and
/// the socket is removed.
pub(crate) struct Answering {
    sock: PathBuf,
    nonce: String,
    task: tokio::task::JoinHandle<()>,
    asked: Arc<AtomicBool>,
}

impl Answering {
    /// `beside`: the station's own socket; the helper's is made next to
    /// it, where only this user can reach.
    pub(crate) fn start(
        beside: &std::path::Path,
        password: Option<Secret>,
    ) -> std::io::Result<Answering> {
        let sock = beside.with_file_name(format!("a{}.sock", &random_token()[..8]));
        let _ = std::fs::remove_file(&sock);
        let nonce = random_token();
        let listener = spandeck_terminal::sys::local::Listener::bind(&sock)?;
        let asked = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(serve(listener, nonce.clone(), password, asked.clone()));
        Ok(Answering {
            sock,
            nonce,
            task,
            asked,
        })
    }

    /// Set on the `ssh` to be run. `exe` is this program.
    pub(crate) fn env(&self, cmd: &mut tokio::process::Command, exe: &std::path::Path) {
        cmd.env("SSH_ASKPASS", exe)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("SPANDECK_ASKPASS_SOCK", &self.sock)
            .env("SPANDECK_ASKPASS_NONCE", &self.nonce)
            .env_remove("SPANDECK_TOKEN");
    }

    /// Did ssh ask for the password, and was it handed over?
    pub(crate) fn asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Drop for Answering {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_file(&self.sock);
    }
}
