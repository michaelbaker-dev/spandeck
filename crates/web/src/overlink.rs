//! What comes over a link is told apart from what this machine sent
//! (DECISIONS.md, "A fleet over SSH": "Who is calling is always known").
//!
//! A station that a link reaches used to be given the near side's
//! connections on its web listener at 127.0.0.1, where any user of the
//! machine can connect: nothing told the owner's laptop from a stranger
//! logged in to the same server. The link's helper now brings them to a
//! socket only this station's user can open. A connection there is
//! served as every other is, and is marked: its address is `LINK_IP`,
//! which no connection over a network can have, and it carries the near
//! station's name as the helper gave it (text, cleaned).
//!
//! Nothing listens here until a helper attaches for the first time, so a
//! station no link reaches has no such socket.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ConnectInfo;
use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo};
use spandeck_core::daemon::Daemon;
use spandeck_core::fleet::LINK_IP;
use tokio::io::AsyncReadExt;
use tower::ServiceExt;

/// On a request that came over a link: the near station's name, as its
/// helper said it. Text from another machine.
#[derive(Clone)]
pub struct OverLink(pub Arc<str>);

/// The first line of every connection: `spandeck-link 1 <port> <name>`.
/// `None`: it is not a link's helper speaking.
fn preamble(line: &str) -> Option<(u16, String)> {
    let mut words = line.trim_end().splitn(4, ' ');
    if words.next()? != "spandeck-link" || words.next()? != "1" {
        return None;
    }
    let port: u16 = words.next()?.parse().ok().filter(|p| *p != 0)?;
    let name = spandeck_core::link::mux::clean(words.next().unwrap_or(""), 64);
    Some((port, name))
}

/// Have the station's links listen through `app` when a helper attaches.
pub fn offer(daemon: &Daemon, app: Router) {
    let at: Mutex<Option<PathBuf>> = Mutex::new(None);
    let d = daemon.clone();
    daemon.link_listen_with(move || {
        if spandeck_terminal::sys::WINDOWS {
            return None;
        }
        let mut at = at.lock().unwrap();
        if at.is_none() {
            let path = d.link_sock_path();
            match spandeck_terminal::sys::local::Listener::bind(&path) {
                Ok(listener) => {
                    tokio::spawn(serve(listener, app.clone()));
                    tracing::info!(path = %path.display(), "listening for a link's helper");
                    *at = Some(path);
                }
                Err(e) => tracing::warn!(error = %e, "could not listen for a link's helper"),
            }
        }
        at.clone()
    });
}

async fn serve(mut listener: spandeck_terminal::sys::local::Listener, app: Router) {
    loop {
        let mut io = match listener.accept().await {
            Ok(io) => io,
            Err(e) => {
                tracing::debug!(error = %e, "a link's connection was not accepted");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let app = app.clone();
        tokio::spawn(async move {
            // One short line first, a byte at a time so that nothing of
            // the request after it is taken with it.
            let line = tokio::time::timeout(Duration::from_secs(5), async {
                let mut line = Vec::with_capacity(96);
                let mut byte = [0u8; 1];
                while line.len() < 200 {
                    if io.read(&mut byte).await.ok()? == 0 {
                        return None;
                    }
                    if byte[0] == b'\n' {
                        return String::from_utf8(line).ok();
                    }
                    line.push(byte[0]);
                }
                None
            })
            .await;
            let Ok(Some(line)) = line else { return };
            let Some((port, name)) = preamble(&line) else {
                return;
            };
            let (addr, over) = (SocketAddr::new(LINK_IP, port), OverLink(name.into()));
            let service = hyper::service::service_fn(
                move |mut req: hyper::Request<hyper::body::Incoming>| {
                    req.extensions_mut().insert(ConnectInfo(addr));
                    req.extensions_mut().insert(over.clone());
                    app.clone().oneshot(req)
                },
            );
            let _ = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                .serve_connection_with_upgrades(TokioIo::new(io), service)
                .await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name is text from another machine and the line is the only
    /// thing that marks a connection as a link's: anything else is no
    /// link, and a name is cleaned and cut.
    #[test]
    fn only_a_helpers_first_line_marks_a_connection_as_a_links() {
        assert_eq!(
            preamble("spandeck-link 1 17400 my laptop\n"),
            Some((17400, "my laptop".to_string()))
        );
        assert_eq!(
            preamble("spandeck-link 1 17400"),
            Some((17400, String::new()))
        );
        for no in [
            "GET / HTTP/1.1",
            "spandeck-link 2 17400 x",
            "spandeck-link 1 0 x",
            "spandeck-link 1 seventy x",
            "",
        ] {
            assert_eq!(preamble(no), None, "{no:?}");
        }
        let (_, name) =
            preamble(&format!("spandeck-link 1 1 a\u{1b}[31m{}", "b".repeat(200))).unwrap();
        assert!(
            name.chars().count() <= 64 && !name.contains('\u{1b}'),
            "{name:?}"
        );
    }
}
