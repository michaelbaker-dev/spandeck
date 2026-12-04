//! How one station of a fleet reaches another when not both are on one
//! network (DECISIONS.md, "A fleet over SSH").
//!
//! A station's address is, as ever, the text its calls are sent to. Three
//! forms:
//!
//!   `host:port`          its web listener: over Tailscale, or a link's
//!                        port on this machine (the near side of a link
//!                        reaching its far side)
//!   `unix:<socket>`      the helper of a link, at a socket only this
//!                        user can open: the far side of a link reaching
//!                        the station that holds the link
//!   `via:<hub>/<name>`   through another station, which passes on what
//!                        was signed and changes none of it: how the rest
//!                        of a fleet reaches a linked station, and how a
//!                        linked station reaches the rest
//!
//! Over a socket the request is HTTP/1.1 written here, one request to a
//! connection, since the client every other call uses speaks to network
//! addresses only.

use std::path::PathBuf;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{UNIX, VIA};

/// Where a request for a station goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Http { host: String, path: String },
    Unix { sock: PathBuf, path: String },
}

/// What is asked of a station: a call, or its socket for a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Rpc,
    Socket,
}

/// `addr` is `via:<hub>/<name>`: the two names.
pub fn via(addr: &str) -> Option<(&str, &str)> {
    addr.strip_prefix(VIA)?.split_once('/')
}

/// Is this an address only the station that holds it can use (a port or
/// a socket on its own machine)? Such an address means nothing to
/// another station.
pub fn local_only(addr: &str) -> bool {
    addr.starts_with(UNIX) || addr.starts_with("127.") || addr.starts_with("localhost:")
}

/// Where a request for the station at `addr` goes. `addr_of`: the
/// address this station has for another, by name, for `via:`. A hub is
/// never itself reached through a third station.
pub fn route(
    addr: &str,
    what: What,
    addr_of: impl Fn(&str) -> Option<String>,
) -> Result<Route, String> {
    let (at, path) = match via(addr) {
        Some((hub, name)) => {
            let at = addr_of(hub).ok_or_else(|| {
                format!("{name} is reached through {hub}, which is not in the fleet")
            })?;
            if via(&at).is_some() {
                return Err(format!(
                    "{name} is reached through {hub}, which is itself reached through another station"
                ));
            }
            let tail = match what {
                What::Rpc => "rpc",
                What::Socket => "ws",
            };
            (at, format!("/api/peer/relay/{name}/{tail}"))
        }
        None => (
            addr.to_string(),
            match what {
                What::Rpc => "/api/peer/rpc".to_string(),
                What::Socket => "/api/ws".to_string(),
            },
        ),
    };
    Ok(match at.strip_prefix(UNIX) {
        Some(sock) => Route::Unix {
            sock: PathBuf::from(sock),
            path,
        },
        None => Route::Http { host: at, path },
    })
}

/// An answer read from a socket.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// The most that is read of an answer: a piece of a file and room.
const MAX_REPLY: usize = 64 * 1024 * 1024;

/// The request as it is written: one to a connection.
pub fn request_bytes(path: &str, headers: &[(String, String)], body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "POST {path} HTTP/1.1\r\nhost: link\r\nconnection: close\r\ncontent-length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        // A header is a name and one line: anything else is left out.
        if name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !value.contains(['\r', '\n'])
        {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    out.push_str("\r\n");
    let mut out = out.into_bytes();
    out.extend_from_slice(body);
    out
}

/// Read an answer that was sent whole, to the end of the connection.
/// What is not such an answer is said to be none.
pub fn parse_reply(raw: &[u8]) -> Result<Reply, String> {
    let none = || "what answered over the link is not a spandeck station".to_string();
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(none)?;
    let head = std::str::from_utf8(&raw[..end]).map_err(|_| none())?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    if !first.next().is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err(none());
    }
    let status: u16 = first.next().and_then(|s| s.parse().ok()).ok_or_else(none)?;
    let mut reply = Reply {
        status,
        ..Reply::default()
    };
    let mut length: Option<usize> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-type" => reply.content_type = Some(value.to_string()),
            "content-length" => length = value.parse().ok(),
            // An answer in pieces is not one a station gives a station.
            "transfer-encoding" if !value.eq_ignore_ascii_case("identity") => return Err(none()),
            _ => {}
        }
    }
    let body = &raw[end + 4..];
    reply.body = match length {
        Some(n) if n <= body.len() => body[..n].to_vec(),
        Some(_) => return Err("the answer over the link was cut short".to_string()),
        None => body.to_vec(),
    };
    Ok(reply)
}

/// One request to the helper at `sock`, as a stream of `kind`. The error
/// says whether anything can have been sent.
pub async fn unix_request(
    sock: &std::path::Path,
    kind: u8,
    path: &str,
    headers: &[(String, String)],
    body: &[u8],
    limit: Duration,
) -> Result<Reply, (bool, String)> {
    let mut io = spandeck_terminal::sys::local::connect_async(sock)
        .await
        .map_err(|_| (false, "the link to it is not up".to_string()))?;
    let asked = async {
        io.write_all(super::back_line(kind).as_bytes()).await?;
        io.write_all(&request_bytes(path, headers, body)).await?;
        io.flush().await?;
        let mut raw = Vec::new();
        (&mut io)
            .take(MAX_REPLY as u64)
            .read_to_end(&mut raw)
            .await?;
        Ok::<Vec<u8>, std::io::Error>(raw)
    };
    match tokio::time::timeout(limit, asked).await {
        Err(_) => Err((true, "did not answer in time".to_string())),
        Ok(Err(_)) => Err((true, "ended the connection before it answered".to_string())),
        // The link took the connection and gave nothing back: the near
        // side does not take this station's calls (it has not joined), or
        // the link went down.
        Ok(Ok(raw)) if raw.is_empty() => {
            Err((true, "ended the connection before it answered".to_string()))
        }
        Ok(Ok(raw)) => parse_reply(&raw).map_err(|why| (true, why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DECISIONS.md, "A fleet over SSH": a linked station is reached
    /// through the station that holds its link, which is itself reached
    /// directly; and an address on a station's own machine means nothing
    /// to another station.
    #[test]
    fn a_station_is_reached_directly_over_a_socket_or_through_one_hub() {
        let addr_of = |name: &str| match name {
            "laptop" => Some("100.64.0.7:7391".to_string()),
            "hub" => Some("unix:/run/user/1/spandeckd.back17400".to_string()),
            "far" => Some("via:laptop/far".to_string()),
            _ => None,
        };
        assert_eq!(
            route("100.64.0.9:7391", What::Rpc, addr_of),
            Ok(Route::Http {
                host: "100.64.0.9:7391".into(),
                path: "/api/peer/rpc".into()
            })
        );
        assert_eq!(
            route("via:laptop/devbox", What::Socket, addr_of),
            Ok(Route::Http {
                host: "100.64.0.7:7391".into(),
                path: "/api/peer/relay/devbox/ws".into()
            })
        );
        assert_eq!(
            route("via:hub/spark", What::Rpc, addr_of),
            Ok(Route::Unix {
                sock: "/run/user/1/spandeckd.back17400".into(),
                path: "/api/peer/relay/spark/rpc".into()
            })
        );
        assert!(route("via:nobody/x", What::Rpc, addr_of).is_err());
        assert!(route("via:far/x", What::Rpc, addr_of).is_err());
        assert!(local_only("127.0.0.1:17400") && local_only("unix:/x"));
        assert!(!local_only("100.64.0.7:7391") && !local_only("via:laptop/far"));
    }

    /// The parser faces whatever is at the other end of a link: only a
    /// whole answer is one, a header cannot be smuggled into a request,
    /// and an answer that says it is longer than it is, is cut short.
    #[test]
    fn a_request_is_one_to_a_connection_and_only_a_whole_answer_is_read() {
        let sent = request_bytes(
            "/api/peer/rpc",
            &[
                ("x-spandeck-station".into(), "far".into()),
                ("x-bad".into(), "a\r\nx-spandeck-sig: forged".into()),
                ("bad name".into(), "v".into()),
            ],
            b"{}",
        );
        let text = String::from_utf8(sent).unwrap();
        assert!(
            text.starts_with("POST /api/peer/rpc HTTP/1.1\r\n"),
            "{text}"
        );
        assert!(text.contains("x-spandeck-station: far\r\n") && text.ends_with("\r\n\r\n{}"));
        assert!(
            !text.contains("forged") && !text.contains("bad name"),
            "{text}"
        );
        let ok = parse_reply(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\ncontent-length: 2\r\n\r\n{}extra",
        )
        .unwrap();
        assert_eq!((ok.status, ok.body.as_slice()), (200, b"{}".as_slice()));
        assert_eq!(ok.content_type.as_deref(), Some("application/json"));
        assert!(parse_reply(b"HTTP/1.1 200 OK\r\ncontent-length: 9\r\n\r\n{}").is_err());
        assert!(parse_reply(b"SSH-2.0-OpenSSH\r\n").is_err());
        assert!(
            parse_reply(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n2\r\n{}").is_err()
        );
    }
}
