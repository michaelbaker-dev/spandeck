//! A link: a station with no Tailscale, reached over a command of the
//! owner's own, usually their `ssh` (DECISIONS.md, "A station reached over
//! the owner's own SSH").
//!
//!   mux     the frames and the rules: many streams over one byte stream
//!   conn    a running link: the multiplexer with tasks reading and writing
//!   near    the station the owner is at: one task per `[[link]]`, its
//!           carrier, and a port on 127.0.0.1 for that station's deck
//!   helper  `spandeck link --stdio`, the short-lived program on the far
//!           side that the carrier runs
//!   add     `spandeck link add`: the owner's command line puts spandeck
//!           on the far side over their own ssh and adds the `[[link]]`
//!
//! Nothing here runs unless the configuration has a `[[link]]` or someone
//! runs `spandeck link`: a station without either has no task, no listener
//! and no extra name it answers to.

pub mod add;
pub mod conn;
pub mod deck;
pub mod helper;
pub mod mux;
pub mod near;
pub mod signin;
pub mod wire;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::daemon::{invalid, Daemon, Error, Result};

/// In `station.info`'s `caps`: this station has links, on either side.
pub const CAP: &str = "link";

/// One `[[link]]` of the configuration.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct LinkConfig {
    /// How it is shown, and named in `spandeck link`. Letters, digits,
    /// `-`, `_` and `.` only.
    pub name: String,
    /// The port on 127.0.0.1 for that station's deck. Not set: one is
    /// chosen the first time and kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// The carrier: a command whose standard input and output reach a
    /// shell on the far side. Run as written, with no shell here.
    pub cmd: Vec<String>,
}

/// What a station holds for its links.
#[derive(Default)]
pub struct LinkState {
    /// This station's own links (it is the near side of each).
    pub(crate) near: Mutex<Vec<Arc<near::Near>>>,
    /// As a far side: the local ports of near sides whose helpers are
    /// attached now, and how many helpers named each.
    ports: Mutex<HashMap<u16, usize>>,
    /// Set while this program image is being replaced: no carrier runs.
    pub(crate) stopping: std::sync::atomic::AtomicBool,
    /// As a far side: how the web layer is asked to listen at the socket
    /// a helper brings the near side's connections to (web: overlink.rs).
    /// Asked the first time a helper attaches, and never before.
    listen: std::sync::OnceLock<Listen>,
    /// As a near side: how the web layer serves a stream the far side of
    /// a joined link opened (web: overlink.rs).
    serve: std::sync::OnceLock<Serve>,
    /// As a far side: for each near side's port, the socket its helper
    /// listens at for this station's calls towards that near side.
    backs: Mutex<HashMap<u16, std::path::PathBuf>>,
    /// The machine being added over ssh from the deck, or the last one
    /// (deck.rs): how it stands, for the dialog.
    pub(crate) adding: Mutex<Option<serde_json::Value>>,
}

type Listen = Box<dyn Fn() -> Option<std::path::PathBuf> + Send + Sync>;
type Serve = Box<dyn Fn(&str, u16, tokio::io::DuplexStream) + Send + Sync>;

/// How a far station writes the address of the station that holds its
/// link: the socket its helper listens at, which only its user can open.
pub const UNIX: &str = "unix:";
/// How a station writes the address of one it reaches through another:
/// `via:<the station that passes it on>/<the station meant>`.
pub const VIA: &str = "via:";

/// The first line of a connection, read a byte at a time so that nothing
/// after it is taken with it. Five seconds and 200 bytes at most.
pub async fn first_line<R: tokio::io::AsyncRead + Unpin>(io: &mut R) -> Option<String> {
    use tokio::io::AsyncReadExt;
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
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
    .await
    .ok()
    .flatten()
}

/// What a far station says first on a connection to its helper's socket,
/// for the kind of stream the helper is to open: `spandeck-back 1 call`.
pub fn back_line(kind: u8) -> String {
    format!("spandeck-back 1 {}\n", mux::kind::name(kind))
}

/// The kind such a line asks for. Only the three a fleet uses.
pub fn back_kind(line: &str) -> Option<u8> {
    let mut words = line.trim_end().split(' ');
    if words.next()? != "spandeck-back" || words.next()? != "1" {
        return None;
    }
    let name = words.next()?;
    mux::kind::FLEET
        .iter()
        .copied()
        .find(|k| mux::kind::name(*k) == name)
}

/// The options spandeck gives every `ssh` it runs for a link, before the
/// owner's own arguments, so that they win over the owner's configuration
/// file: no terminal, nothing asked behind the owner's back, no forwarding
/// of any kind, no command of the configuration's, a host key that must
/// already be known, and a connection that is noticed when it dies.
pub const SSH_OPTIONS: &[&str] = &[
    "BatchMode=yes",
    "ClearAllForwardings=yes",
    "ForwardAgent=no",
    "ForwardX11=no",
    "PermitLocalCommand=no",
    "RemoteCommand=none",
    "RequestTTY=no",
    "ServerAliveInterval=5",
    "ServerAliveCountMax=2",
    "StrictHostKeyChecking=yes",
];

/// What `ssh` is asked to run on the far side. `spandeck` is installed in
/// `~/.local/bin`, which a shell that is not a login shell often does not
/// search. Inside single quotes, so the far side's own shell (whichever it
/// is) passes it to `sh` untouched.
pub const SSH_REMOTE: &str =
    r#"sh -c 'PATH="$HOME/.local/bin:$PATH"; export PATH; exec spandeck link --stdio'"#;

/// Is this program `ssh` (by any path, with or without `.exe`)?
pub fn is_ssh(program: &str) -> bool {
    std::path::Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("ssh"))
}

/// The command a link's carrier is started with, from the `cmd` of its
/// `[[link]]`. For `ssh`: spandeck's options, the owner's arguments, the
/// far side's command. For anything else (`docker exec -i box`, say):
/// `spandeck link --stdio` is added as arguments.
pub fn carrier_argv(cmd: &[String]) -> Vec<String> {
    carrier_argv_through(cmd, None)
}

/// The same, through the connection a sign-in made (signin.rs) when
/// there is one: spandeck's own control socket, given before anything of
/// the owner's, and never as a master. With none, the command is what it
/// always was.
pub fn carrier_argv_through(cmd: &[String], control: Option<&std::path::Path>) -> Vec<String> {
    let Some(program) = cmd.first() else {
        return vec![];
    };
    let mut argv = vec![program.clone()];
    if is_ssh(program) {
        argv.push("-T".into());
        if let Some(control) = control {
            argv.push("-S".into());
            argv.push(control.to_string_lossy().into_owned());
            argv.push("-o".into());
            argv.push("ControlMaster=no".into());
        }
        for option in SSH_OPTIONS {
            argv.push("-o".into());
            argv.push((*option).to_string());
        }
        argv.extend(cmd[1..].iter().cloned());
        argv.push(SSH_REMOTE.into());
    } else {
        argv.extend(cmd[1..].iter().cloned());
        argv.extend(["spandeck", "link", "--stdio"].map(String::from));
    }
    argv
}

/// Is this a name a link may have?
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.')
}

impl Daemon {
    // ------------------------------------------------------- the far side

    /// The Host values a browser may use here because a link's helper is
    /// attached: `localhost` and `127.0.0.1` with the near side's port. A
    /// page that reaches this station by a trick of DNS arrives with the
    /// attacker's host name, never with these.
    pub fn link_hosts(&self) -> Vec<String> {
        let ports = self.link.ports.lock().unwrap();
        if ports.is_empty() {
            return vec![];
        }
        ports
            .keys()
            .flat_map(|p| [format!("localhost:{p}"), format!("127.0.0.1:{p}")])
            .collect()
    }

    /// This station's web listener on this machine alone, as it is really
    /// bound: what a helper connects to.
    fn link_web(&self) -> Result<std::net::SocketAddr> {
        self.web_addrs
            .lock()
            .unwrap()
            .iter()
            .filter_map(|a| a.parse::<std::net::SocketAddr>().ok())
            .find(|a| a.ip().is_loopback())
            .ok_or_else(|| {
                Error::Invalid(
                    "this station's web listener is not on 127.0.0.1 (see web_bind), so a link cannot reach its deck".into(),
                )
            })
    }

    /// A helper says which port the near side's browser uses. `first`: it
    /// had not named this port before on its connection.
    pub(crate) fn link_attach(&self, params: &Value, first: bool) -> Result<Value> {
        let port = params["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .ok_or_else(|| invalid("port is a number from 1 to 65535"))?;
        let web = self.link_web()?;
        if first {
            let mut ports = self.link.ports.lock().unwrap();
            if ports.len() >= 32 && !ports.contains_key(&port) {
                return Err(Error::Invalid(
                    "too many links are attached to this station".into(),
                ));
            }
            *ports.entry(port).or_insert(0) += 1;
            drop(ports);
            // For `spandeck doctor`: this station is one a link reaches.
            if self.db.kv_get("link.attached").is_none() {
                self.db
                    .kv_put("link.attached", &crate::paths::now_ms().to_string());
            }
            self.record(
                "link.attached",
                None,
                None,
                None,
                Some("you"),
                json!({"port": port}),
            );
        }
        // Where this helper brings the near side's connections: a socket
        // only this station's user can open, so that what came over the
        // link is told apart from what any user of this machine sent to
        // 127.0.0.1. A helper from before this uses the address below.
        let sock = self.link.listen.get().and_then(|listen| listen());
        // And where the helper listens for what this station sends the
        // near side, once the two are one fleet: beside the station's
        // socket, for this user alone. Not on Windows, which is no far
        // side.
        let back = (!spandeck_terminal::sys::WINDOWS && sock.is_some()).then(|| {
            let back = self.paths.socket().with_extension(format!("back{port}"));
            self.link.backs.lock().unwrap().insert(port, back.clone());
            back
        });
        Ok(json!({
            "port": port,
            "sock": sock,
            "back": back,
            "web": web.to_string(),
            "station": self.station,
            "version": crate::VERSION,
        }))
    }

    /// The web layer says how it serves what a joined link's far side
    /// opens.
    pub fn link_serve_with(
        &self,
        serve: impl Fn(&str, u16, tokio::io::DuplexStream) + Send + Sync + 'static,
    ) {
        let _ = self.link.serve.set(Box::new(serve));
    }

    /// A stream the far side of the link `name` opened: served as a
    /// connection over that link.
    pub(crate) fn link_serve(&self, name: &str, port: u16, stream: conn::Stream) {
        let Some(serve) = self.link.serve.get() else {
            return;
        };
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        tokio::spawn(conn::splice(ours, stream));
        serve(name, port, theirs);
    }

    /// Is the station at the far end of the link with this port a station
    /// of this fleet?
    pub fn link_member_at(&self, port: u16) -> bool {
        let addr = format!("127.0.0.1:{port}");
        self.fleet
            .peers()
            .iter()
            .any(|p| p.addr == addr && p.state != "not_linked")
    }

    /// Where a station of this fleet can be over this station's links:
    /// each link's port on this machine, and (as a far side) the socket
    /// of each helper attached now.
    pub fn link_places(&self) -> Vec<String> {
        let mut places: Vec<String> = self
            .link
            .near
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.port != 0)
            .map(|l| format!("127.0.0.1:{}", l.port))
            .collect();
        let attached = self.link.ports.lock().unwrap();
        for (port, back) in self.link.backs.lock().unwrap().iter() {
            if attached.contains_key(port) {
                places.push(format!("{UNIX}{}", back.display()));
            }
        }
        places
    }

    /// `link.join`, at the station that has the link: have the station at
    /// its far end ask to join this one's fleet. The far station sends
    /// the usual request, over the link; it is approved here (or at any
    /// station of this fleet) under Access, by its code, like any other.
    /// Nothing joins by itself.
    pub(crate) async fn link_join(&self, link: Arc<near::Near>) -> Result<Value> {
        link.join(self).await
    }

    /// `link.join_far`, at the far station, from its link's helper: ask
    /// the station that holds the link, at the helper's socket, to let
    /// this one into its fleet.
    pub(crate) async fn link_join_far(&self, params: &Value) -> Result<Value> {
        let port = params["port"].as_u64().and_then(|p| u16::try_from(p).ok());
        let back = port
            .and_then(|p| self.link.backs.lock().unwrap().get(&p).cloned())
            .ok_or_else(|| invalid("no link is attached under that port"))?;
        let addr = format!("{UNIX}{}", back.display());
        let hello = self
            .fleet
            .call_open(&addr, "station.hello", json!({}))
            .await
            .map_err(|e| invalid(format!("the station that holds the link {e}")))?;
        let text = |key: &str, max: usize| mux::clean(hello[key].as_str().unwrap_or(""), max);
        let station = text("station", 64);
        if !crate::names::valid(&station) {
            return Err(invalid(
                "the station that holds the link did not say its name",
            ));
        }
        if hello["fleet"].as_str() == Some(self.trust.fleet_id().as_str()) {
            return Err(invalid(format!(
                "{} and {station} are one fleet already",
                self.station
            )));
        }
        let peer = crate::fleet::Peer {
            station: station.clone(),
            addr,
            version: text("version", 32),
            protocol: hello["protocol"].as_u64().unwrap_or(0) as u32,
            state: "not_linked".into(),
            last_seen_ms: crate::paths::now_ms(),
            info: json!({}),
        };
        self.fleet_join_at(peer, None, &format!("you (over the link from {station})"))
            .await
    }

    /// The web layer says how it listens for a link's helper.
    pub fn link_listen_with(
        &self,
        listen: impl Fn() -> Option<std::path::PathBuf> + Send + Sync + 'static,
    ) {
        let _ = self.link.listen.set(Box::new(listen));
    }

    /// Where that socket is: beside the station's own.
    pub fn link_sock_path(&self) -> std::path::PathBuf {
        self.paths.socket().with_extension("link")
    }

    /// Is this a station of a link: one that has links, or one a link's
    /// helper is attached to now? On such a station a request to be let
    /// in is not taken from plain 127.0.0.1 (DECISIONS.md, "Who is
    /// calling is always known").
    pub fn link_station(&self) -> bool {
        !self.link.near.lock().unwrap().is_empty() || !self.link.ports.lock().unwrap().is_empty()
    }

    /// The address a request that came over a link is kept under: this
    /// station's own loopback address, as `link.signin` keeps its own.
    pub fn link_from(&self) -> String {
        self.web_addrs
            .lock()
            .unwrap()
            .iter()
            .filter_map(|a| a.parse::<std::net::SocketAddr>().ok())
            .map(|a| a.ip())
            .find(|ip| ip.is_loopback())
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string())
    }

    /// The helper that named this port is gone.
    pub(crate) fn link_detach(&self, port: u16) {
        let mut ports = self.link.ports.lock().unwrap();
        if let Some(n) = ports.get_mut(&port) {
            *n -= 1;
            if *n == 0 {
                ports.remove(&port);
            }
        }
        drop(ports);
        self.record(
            "link.detached",
            None,
            None,
            None,
            Some("you"),
            json!({"port": port}),
        );
    }

    // ------------------------------------------------------ the near side

    pub(crate) fn link_named(&self, params: &Value) -> Result<Arc<near::Near>> {
        let name = params["name"]
            .as_str()
            .ok_or_else(|| invalid("missing parameter: name"))?;
        let links = self.link.near.lock().unwrap();
        links
            .iter()
            .find(|l| l.name == name)
            .cloned()
            .ok_or_else(|| {
                let names: Vec<&str> = links.iter().map(|l| l.name.as_str()).collect();
                Error::NotFound(if names.is_empty() {
                    "this station has no links: `spandeck link add` makes one".into()
                } else {
                    format!("no link named {name}; there is: {}", names.join(", "))
                })
            })
    }

    /// `link.list`: every `[[link]]` and how it stands.
    pub(crate) fn link_list(&self) -> Value {
        let links = self.link.near.lock().unwrap();
        Value::Array(links.iter().map(|l| l.view()).collect())
    }

    /// `link.up` and `link.down`: hold a link closed, or open it again and
    /// try at once. Kept across a restart.
    pub(crate) fn link_hold(&self, params: &Value, held: bool) -> Result<Value> {
        let link = self.link_named(params)?;
        link.hold(self, held);
        Ok(link.view())
    }

    /// `link.open`: have the far station sign this machine's browser in,
    /// and say the address to open.
    pub(crate) async fn link_open(&self, params: &Value) -> Result<Value> {
        let link = self.link_named(params)?;
        link.open(self).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DECISIONS.md, "A station reached over the owner's own SSH": the
    /// options are spandeck's and come before anything of the owner's (the
    /// first one given wins in ssh), nothing is forwarded, and the far
    /// side's command is found in `~/.local/bin`.
    #[test]
    fn ssh_is_run_with_spandecks_options_first_and_no_forwarding() {
        let argv = carrier_argv(&[
            "ssh".into(),
            "-o".into(),
            "ForwardAgent=yes".into(),
            "me@devbox".into(),
        ]);
        let at = |what: &str| argv.iter().position(|a| a == what).unwrap();
        assert_eq!(argv[..2], ["ssh", "-T"]);
        for option in [
            "BatchMode=yes",
            "ClearAllForwardings=yes",
            "ForwardAgent=no",
            "ForwardX11=no",
            "PermitLocalCommand=no",
            "RemoteCommand=none",
            "RequestTTY=no",
            "StrictHostKeyChecking=yes",
        ] {
            assert_eq!(argv[at(option) - 1], "-o");
            assert!(at(option) < at("ForwardAgent=yes"), "{option}");
        }
        // The owner's own configuration and known hosts are used.
        assert!(!argv.iter().any(|a| a == "-F" || a.contains("KnownHosts")));
        assert!(at("me@devbox") == argv.len() - 2);
        assert!(argv.last().unwrap().contains("$HOME/.local/bin"));
        assert!(argv
            .last()
            .unwrap()
            .ends_with("exec spandeck link --stdio'"));
        // Windows' ssh.exe, by its full path, is ssh too.
        assert!(is_ssh(r"C:\Windows\System32\OpenSSH\ssh.exe") || !cfg!(windows));
        assert!(is_ssh("/usr/bin/ssh") && is_ssh("SSH.EXE") && !is_ssh("sshpass"));
        // Anything else is given the helper as arguments.
        let argv = carrier_argv(&["docker".into(), "exec".into(), "-i".into(), "box".into()]);
        assert_eq!(
            argv,
            ["docker", "exec", "-i", "box", "spandeck", "link", "--stdio"]
        );
    }
}
