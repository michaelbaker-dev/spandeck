//! A station reached over the owner's own SSH (DECISIONS.md, 20 Nov 2026).
//!
//! The reason for every test here is the owner's decision of that day: a
//! station with no Tailscale is reached over a command of the owner's own,
//! its deck is opened in the browser of the machine the owner is at, and
//! nothing that works without a link changes. Each test says which rule
//! of that section it holds the build to.
//!
//! Two real stations with folders of their own. The near one has a
//! `[[link]]` whose `cmd` is `env` with the far one's folders, to which a
//! station adds `spandeck link --stdio` as it does to any carrier that is
//! not ssh: the far one's helper runs directly, no SSH is used, and
//! nothing outside the test's own folders is touched. The stand-in agent program; no real agent.
//!
//!   cargo test -p spandeck --test link -- --ignored
#![cfg(unix)]
mod common;

use std::collections::BTreeSet;
use std::process::Command;
use std::time::Duration;

use common::browser::Page;
use common::wire::Deck;
use common::*;
use serde_json::{json, Value};

/// The `[[link]]` that reaches `far` from another station on this
/// machine: a carrier that is told the far station's folders, and finds
/// the `spandeck` this test built first on its PATH.
fn link_to(far: &Station, port: u16) -> String {
    format!(
        "[[link]]\nname = \"devbox\"\nport = {port}\ncmd = [\"env\", \"PATH={}:{}\", \"SPANDECK_STATE_DIR={}\", \"SPANDECK_CONFIG_DIR={}\", \"HOME={}\"]\n",
        std::path::Path::new(SPANDECK).parent().unwrap().display(),
        std::env::var("PATH").unwrap_or_default(),
        far.root.join("state").display(),
        far.root.join("config").display(),
        far.root.join("home").display(),
    )
}

struct Linked {
    near: Station,
    far: Station,
    port: u16,
}

fn linked() -> Linked {
    let far = Station::start("far");
    let port = free_port();
    let near = Station::start_with("near", &link_to(&far, port), &[]);
    let l = Linked { near, far, port };
    l.wait_state("up");
    l
}

impl Linked {
    fn row(&self) -> Value {
        self.near.call("link.list", json!({}))[0].clone()
    }

    fn wait_state(&self, state: &str) -> Value {
        wait_for_or(
            &format!("the link to be {state}"),
            30,
            || self.row().to_string(),
            || Some(self.row()).filter(|r| r["state"] == json!(state)),
        )
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// `spandeck link <args>` at the near station, as the owner types it.
    fn cli(&self, args: &[&str]) -> (bool, String) {
        let out = self
            .near
            .command(SPANDECK)
            .arg("link")
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .unwrap();
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }

    /// `spandeck link open devbox`: the address it prints, and the id and
    /// the code in it.
    fn open(&self) -> (String, String, String) {
        let (ok, said) = self.cli(&["open", "devbox"]);
        assert!(ok, "{said}");
        let url = said.lines().next().unwrap().trim().to_string();
        let (at, sign) = url.split_once("/#signin=").expect(&said);
        assert_eq!(at, format!("http://localhost:{}", self.port));
        let (id, collect) = sign.split_once('.').unwrap();
        (url.clone(), id.to_string(), collect.to_string())
    }

    /// What the page does with that address: exchange it, through the
    /// link, for the browser's token.
    async fn collect(&self, id: &str, collect: &str) -> Value {
        http()
            .post(self.url("/api/device/collect"))
            .json(&json!({"id": id, "collect": collect}))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap()["result"]
            .clone()
    }

    /// A call to the far station through the link's port, with a token
    /// or without: the status and the answer.
    async fn rpc(&self, token: Option<&str>, method: &str) -> (u16, Value) {
        let mut ask = http()
            .post(self.url("/api/rpc"))
            .json(&json!({"method": method, "params": {}}));
        if let Some(token) = token {
            ask = ask.bearer_auth(token);
        }
        let got = ask.send().await.unwrap();
        (
            got.status().as_u16(),
            got.json::<Value>().await.unwrap_or(Value::Null),
        )
    }
}

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap()
}

async fn off<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.unwrap()
}

/// The browsers the far station lists as signed in.
fn devices(far: &Station) -> Vec<Value> {
    far.call("trust.status", json!({}))["devices"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The ports a process listens on (TCP, any address).
fn listening(pid: u32) -> BTreeSet<u16> {
    if cfg!(target_os = "linux") {
        // The sockets the process holds, and which of the machine's
        // listening sockets they are.
        let held: BTreeSet<String> = std::fs::read_dir(format!("/proc/{pid}/fd"))
            .unwrap()
            .flatten()
            .filter_map(|f| std::fs::read_link(f.path()).ok())
            .filter_map(|l| {
                let l = l.to_string_lossy().to_string();
                Some(l.strip_prefix("socket:[")?.strip_suffix(']')?.to_string())
            })
            .collect();
        let mut ports = BTreeSet::new();
        for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
            for line in std::fs::read_to_string(table)
                .unwrap_or_default()
                .lines()
                .skip(1)
            {
                let f: Vec<&str> = line.split_whitespace().collect();
                // State 0A is listening; the tenth field is the inode.
                if f.len() > 9 && f[3] == "0A" && held.contains(f[9]) {
                    let port = f[1].rsplit(':').next().unwrap();
                    ports.insert(u16::from_str_radix(port, 16).unwrap());
                }
            }
        }
        ports
    } else {
        let out = Command::new("lsof")
            .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-a", "-p", &pid.to_string()])
            .output()
            .expect("lsof, to list what a station listens on");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(1)
            .filter_map(|l| {
                l.split_whitespace()
                    .rev()
                    .nth(1)?
                    .rsplit(':')
                    .next()?
                    .parse()
                    .ok()
            })
            .collect()
    }
}

/// What a station's API says to a browser that names this machine with
/// another port: the status. (403: "this Host is not served here".)
async fn foreign_host(s: &Station, port: u16) -> u16 {
    http()
        .post(s.url("/api/device/collect"))
        .header("host", format!("localhost:{port}"))
        .json(&json!({"id": "q-none", "collect": "none"}))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

/// A signal by its name, with the system's own `kill`.
fn send(pid: u64, signal: &str) {
    let done = Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(pid.to_string())
        .status()
        .unwrap();
    assert!(done.success(), "kill -{signal} {pid}");
}

/// "Nothing that works today may break ... a station with no link must
/// behave as before (no new listener)". A station without a `[[link]]`
/// listens where it did and nowhere else, answers `link list` with "none",
/// and takes `localhost` with another port for a Host no more than it did.
/// With one, there is exactly one more listening socket: the link's port,
/// on 127.0.0.1.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: starts three daemons"]
async fn a_station_with_no_link_listens_nowhere_new() {
    let (plain, l) = off(|| (Station::start("plain"), linked())).await;
    let ports = |s: &Station| listening(s.daemon_pid());
    assert_eq!(ports(&plain), BTreeSet::from([plain.port]));
    assert_eq!(ports(&l.far), BTreeSet::from([l.far.port]));
    assert_eq!(ports(&l.near), BTreeSet::from([l.near.port, l.port]));
    assert_eq!(plain.call("link.list", json!({})), json!([]));
    assert!(!plain.root.join("state/links").exists());
    // The link's port is on this machine alone.
    let elsewhere = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .ok();
    if let Some(ip) = elsewhere.filter(|ip| !ip.is_loopback() && !ip.is_unspecified()) {
        assert!(
            std::net::TcpStream::connect_timeout(
                &std::net::SocketAddr::new(ip, l.port),
                Duration::from_secs(2)
            )
            .is_err(),
            "the link's port answers at {ip}"
        );
    }
    // A Host of localhost with a port that is no link's is refused by the
    // API of a station that has no helper attached, as it always was.
    assert_eq!(foreign_host(&plain, l.port).await, 403);
    // Every station says it has links, so that a later one can ask.
    for s in [&plain, &l.near, &l.far] {
        let caps = s.call("station.info", json!({}))["caps"].clone();
        assert!(caps.as_array().unwrap().contains(&json!("link")), "{caps}");
    }
}

/// The owner's use: the far station's own deck in the browser of the
/// machine they are at, signed in by `spandeck link open`. Held to:
///  - the page and the API of the far station answer at the local port;
///  - a call with no token is refused, as at any station;
///  - what `link open` prints is not a token, works once, and the entry it
///    makes is listed at the far station and signed out there like any
///    other, after which the browser is locked out;
///  - asked again, the same entry is used, not a second one;
///  - the far station's own token is nowhere at the near station;
///  - the calls of a link are refused to an agent, to a signed-in browser
///    and to the owner's request passed on by another station (rule 7);
///  - the ship's log of both stations says what happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: starts two daemons"]
async fn the_far_deck_is_opened_and_signed_in_through_the_link() {
    let l = std::sync::Arc::new(off(linked).await);
    let row = l.row();
    assert_eq!(row["station"], json!("far"), "{row}");
    assert_eq!(row["version"], json!(env!("CARGO_PKG_VERSION")), "{row}");
    assert!(
        row["rtt_ms"].is_u64() || {
            tokio::time::sleep(Duration::from_secs(3)).await;
            l.row()["rtt_ms"].is_u64()
        }
    );

    // The page, at both names a browser may use for this machine.
    for at in ["127.0.0.1", "localhost"] {
        let page = http()
            .get(format!("http://{at}:{}/", l.port))
            .send()
            .await
            .unwrap();
        assert_eq!(page.status().as_u16(), 200, "{at}");
        assert!(page.text().await.unwrap().contains("spandeck"));
    }
    // No token, no call.
    assert_eq!(l.rpc(None, "station.info").await.0, 401);
    assert_eq!(l.rpc(Some("dev.q-made.up"), "station.info").await.0, 401);

    // Signed in over the link.
    assert!(devices(&l.far).is_empty());
    let ll = l.clone();
    let (url, id, code) = off(move || ll.open()).await;
    assert!(!url.contains("token") && !url.contains("dev."), "{url}");
    let got = l.collect(&id, &code).await;
    assert_eq!(got["status"], json!("approved"), "{got}");
    let token = got["token"].as_str().unwrap().to_string();
    assert!(token.starts_with(&format!("dev.{id}.")), "{token}");
    let (status, info) = l.rpc(Some(&token), "station.info").await;
    assert_eq!((status, &info["result"]["station"]), (200, &json!("far")));
    // The address works once.
    assert_eq!(l.collect(&id, &code).await["status"], json!("gone"));

    // An ordinary entry at the far station, named for this machine.
    let listed = devices(&l.far);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["id"], json!(id));
    let name = listed[0]["name"].as_str().unwrap();
    assert!(name.ends_with("(over a link)"), "{name}");

    // Asked again: the same entry, and again an address that works once.
    let ll = l.clone();
    let (_, id2, code2) = off(move || ll.open()).await;
    assert_eq!(id2, id);
    assert_ne!(code2, code);
    assert_eq!(devices(&l.far).len(), 1);
    assert_eq!(l.collect(&id2, &code2).await["token"], json!(token));

    // The calls of a link are for this machine's command line alone.
    let (status, refused) = l.rpc(Some(&token), "link.signin").await;
    assert!(
        status != 200 && refused["error"]["code"] == json!("denied"),
        "{refused}"
    );
    let ll = l.clone();
    off(move || {
        let pane = ll
            .far
            .fake(json!({"steps": [{"work": 600_000}]}), json!({}));
        for method in [
            "link.attach",
            "link.signin",
            "link.list",
            "link.open",
            "link.up",
            "link.down",
        ] {
            let as_agent = ll
                .far
                .call_as_pane(&pane, method, json!({"port": 1, "name": "devbox"}));
            assert_eq!(as_agent.unwrap_err().code, "denied", "{method}");
        }
    })
    .await;
    // Not even with the station's own token, anywhere but its local
    // socket: over HTTP on this machine it is refused.
    for (s, method) in [
        (&l.far, "link.signin"),
        (&l.near, "link.list"),
        (&l.near, "link.open"),
    ] {
        let got = http()
            .post(s.url("/api/rpc"))
            .bearer_auth(s.token())
            .json(&json!({"method": method, "params": {"name": "devbox"}}))
            .send()
            .await
            .unwrap();
        let said = got.json::<Value>().await.unwrap();
        assert_eq!(said["error"]["code"], json!("denied"), "{method}: {said}");
    }

    // The far station's own token never left it.
    let far_token = l.far.token();
    let mut kept = vec![];
    let mut dirs = vec![l.near.root.join("state")];
    while let Some(dir) = dirs.pop() {
        for f in std::fs::read_dir(&dir).unwrap().flatten() {
            match f.file_type().unwrap().is_dir() {
                true => dirs.push(f.path()),
                false => kept.push(f.path()),
            }
        }
    }
    for file in &kept {
        let text = String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).to_string();
        assert!(!text.contains(&far_token), "{}", file.display());
        assert!(!text.contains(&token), "{}", file.display());
    }
    // What the near station keeps of the link: a file only this user reads.
    use std::os::unix::fs::PermissionsExt;
    let file = l.near.root.join("state/links/devbox.json");
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved["device"], json!(id));

    // Signed out at the far station: locked out at once.
    let (ll, gone) = (l.clone(), id.clone());
    off(move || ll.far.call("device.revoke", json!({"device": gone}))).await;
    assert_eq!(l.rpc(Some(&token), "station.info").await.0, 401);
    assert!(devices(&l.far).is_empty());
    // And the next `link open` makes a new entry, not the old one again.
    let ll = l.clone();
    let (_, id3, _) = off(move || ll.open()).await;
    assert_ne!(id3, id);

    // The ship's logs.
    let up = l.near.log("link.up");
    assert_eq!(up.len(), 1, "{up:?}");
    assert_eq!(up[0]["data"]["station"], json!("far"));
    assert_eq!(up[0]["data"]["over"], json!("exec"));
    assert!(up[0]["data"]["carrier"]
        .as_str()
        .unwrap()
        .starts_with("env PATH="));
    assert_eq!(l.near.log("link.signin").len(), 3);
    assert_eq!(l.far.log("link.attached")[0]["data"]["port"], json!(l.port));
    let approved = l.far.log("trust.approved");
    assert_eq!(approved.len(), 2, "{approved:?}");
    assert_eq!(approved[0]["data"]["by"], json!("you (over a link)"));
}

/// "The WebSocket works through it", and a link carries more than one
/// thing at a time: a pane of the far station is attached through the
/// link's port with the browser's own token, what its agent prints is
/// seen, and a key typed there reaches it, while a megabyte is being
/// fetched on another connection of the same link.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: starts two daemons"]
async fn a_far_pane_is_attached_and_typed_into_through_the_link() {
    let l = std::sync::Arc::new(off(linked).await);
    let ll = l.clone();
    let (pane, shell, (_, id, code)) = off(move || {
        let pane = ll.far.fake(
            json!({"steps": [{"wait_file": "go"}, {"say": "printed on the far side"}, {"work": 600_000}]}),
            json!({"name": "worker"}),
        );
        let shell = ll.far.call(
            "pane.spawn",
            json!({"program": "/bin/sh", "name": "sh", "cwd": ll.far.root.join("home")}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string();
        (pane, shell, ll.open())
    })
    .await;
    let token = l.collect(&id, &code).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let deck = Deck::open_with(&token, l.port, json!({"client": "tab-1", "caps": ["busy"]})).await;
    let chan = deck.attach(json!({"pane": pane})).await.unwrap();
    std::fs::write(l.far.root.join("home/go"), "").unwrap();
    deck.shows(chan, "printed on the far side").await;
    // Other connections of the same link, busy meanwhile.
    let busy: Vec<_> = (0..4)
        .map(|_| {
            let (at, token) = (l.url("/api/rpc"), token.clone());
            tokio::spawn(async move {
                for _ in 0..20 {
                    let got = http()
                        .post(&at)
                        .bearer_auth(&token)
                        .json(&json!({"method": "log.query", "params": {}}))
                        .send()
                        .await
                        .unwrap();
                    assert_eq!(got.status().as_u16(), 200);
                    got.bytes().await.unwrap();
                }
            })
        })
        .collect();
    let at_shell = deck.attach(json!({"pane": shell})).await.unwrap();
    deck.key(at_shell, "echo typed-$((40+2))\r").await;
    deck.shows(at_shell, "typed-42").await;
    for b in busy {
        b.await.unwrap();
    }
    // A wrong token opens no socket through the link either.
    let url = format!("ws://127.0.0.1:{}/api/ws", l.port);
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    use futures_util::{SinkExt, StreamExt};
    ws.send(tokio_tungstenite::tungstenite::Message::Text(
        json!({"auth": {"token": "dev.q-made.up", "client": "tab-2"}})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let first = ws.next().await;
    let refused = match &first {
        Some(Ok(tokio_tungstenite::tungstenite::Message::Text(t))) => {
            serde_json::from_str::<Value>(t).unwrap()["auth"]["ok"] != json!(true)
        }
        _ => true,
    };
    assert!(refused, "{first:?}");
}

/// "Pings every 2 s, not answering after 6 s ... reconnect ... never a
/// hang", and "hold or drop it without editing config".
///  - The far side stops answering without the carrier ending (it is
///    frozen): within the heartbeat's limit the link says so, the carrier
///    is ended, another is started, and the link is up again by itself.
///  - The carrier is killed: the same, at once.
///  - Held closed by the owner: the browser is answered at once in plain
///    words, the listening port stays, no carrier runs; `up` opens it.
///  - The far station goes on running through all of it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: starts two daemons; waits out a heartbeat"]
async fn a_link_that_stops_answering_says_so_and_comes_back_by_itself() {
    let l = std::sync::Arc::new(off(linked).await);
    let ll = l.clone();
    let pane = off(move || {
        let pane = ll.far.fake(
            json!({"steps": [{"prompt": "build"}, {"work": 600_000}]}),
            json!({}),
        );
        ll.far.wait_state(&pane, "working");
        pane
    })
    .await;
    let first = l.row()["pid"].as_u64().unwrap();

    // Frozen: the carrier runs, and nothing comes back.
    let began = std::time::Instant::now();
    send(first, "STOP");
    let ll = l.clone();
    let (down, back) = off(move || {
        let down = wait_for("the link's end to be logged", 20, || {
            ll.near.log("link.down").into_iter().next()
        });
        (down, ll.wait_state("up"))
    })
    .await;
    let took = began.elapsed();
    assert!(
        down["data"]["why"]
            .as_str()
            .unwrap()
            .contains("no answer to a ping for 6 seconds"),
        "{down}"
    );
    // Six seconds after the last answer, which came up to two seconds
    // before the freeze; then a new carrier and its hello.
    assert!(
        took >= Duration::from_secs(3) && took < Duration::from_secs(12),
        "{took:?}"
    );
    let second = back["pid"].as_u64().unwrap();
    assert_ne!(second, first);
    assert_eq!(l.rpc(None, "station.info").await.0, 401);

    // Killed.
    send(second, "KILL");
    let ll = l.clone();
    let third = off(move || {
        wait_for("another carrier", 20, || {
            let row = ll.row();
            (row["state"] == json!("up") && row["pid"] != json!(second))
                .then(|| row["pid"].as_u64().unwrap())
        })
    })
    .await;
    assert_eq!(l.near.log("link.down").len(), 2);
    assert_eq!(l.rpc(None, "station.info").await.0, 401);

    // Held closed.
    let ll = l.clone();
    let (ok, said) = off(move || ll.cli(&["down", "devbox"])).await;
    assert!(ok && said.contains("held closed"), "{said}");
    let ll = l.clone();
    off(move || ll.wait_state("held")).await;
    let began = std::time::Instant::now();
    let told = http().get(l.url("/")).send().await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(told.status().as_u16(), 503);
    assert_eq!(
        told.headers()["content-type"].to_str().unwrap(),
        "text/plain; charset=utf-8"
    );
    // A deck that was open through the link can ask what happened to it,
    // and where this machine's own deck is.
    let said = |name: &str| told.headers()[name].to_str().unwrap().to_string();
    assert_eq!(
        [
            said("x-spandeck-link"),
            said("x-spandeck-link-state"),
            said("x-spandeck-link-deck")
        ],
        ["devbox".to_string(), "held".into(), l.near.port.to_string()]
    );
    let text = told.text().await.unwrap();
    assert!(
        text.contains("The link to devbox is held closed")
            && text.contains("spandeck link up devbox"),
        "{text}"
    );
    // The carrier is gone, and none is started while it is held.
    wait_for("the carrier to end", 10, || {
        (!std::path::Path::new(&format!("/proc/{third}")).exists() || !cfg!(target_os = "linux"))
            .then_some(())
    });
    assert_eq!(
        listening(l.near.daemon_pid()),
        BTreeSet::from([l.near.port, l.port])
    );
    let ll = l.clone();
    let (ok, list) = off(move || ll.cli(&["list"])).await;
    assert!(
        ok && list.contains("devbox") && list.contains("held"),
        "{list}"
    );
    // The far station forgot the near side's address with its helper.
    let ll = l.clone();
    off(move || {
        wait_for("the helper's leaving to be logged", 10, || {
            (ll.far.log("link.detached").len() == 3).then_some(())
        })
    })
    .await;
    assert_eq!(foreign_host(&l.far, l.port).await, 403);

    let ll = l.clone();
    off(move || {
        let (ok, said) = ll.cli(&["up", "devbox"]);
        assert!(ok, "{said}");
        ll.wait_state("up");
    })
    .await;
    assert_eq!(l.rpc(None, "station.info").await.0, 401);
    // The far station and its agent were never touched.
    let ll = l.clone();
    off(move || {
        assert_eq!(ll.far.pane(&pane)["state"], json!("working"));
        assert_eq!(ll.far.log("station.started").len(), 1);
    })
    .await;
}

/// "If no daemon is running it starts one detached from the SSH session
/// and waits for it ... and says so"; and "a background reconnect never
/// installs, updates or restarts anything": a far side whose `spandeck`
/// is not there is said plainly, and is not hammered.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: starts two daemons"]
async fn a_far_side_with_no_station_running_is_started_and_one_with_no_spandeck_is_said() {
    /// The station the helper started is not this test's child.
    struct Started(Station);
    impl Drop for Started {
        fn drop(&mut self) {
            let pid = std::fs::read_to_string(self.0.root.join("state/spandeckd.pid"));
            if let Some(pid) = pid.ok().and_then(|p| p.trim().parse::<u64>().ok()) {
                send(pid, "TERM");
            }
        }
    }
    let l = off(|| {
        let far = Station::not_started("far", "");
        let port = free_port();
        let missing = format!(
            "{}\n[[link]]\nname = \"nowhere\"\ncmd = [\"sh\", \"-c\", \"echo 'sh: 1: exec: spandeck: not found' >&2; exit 127\", \"--\"]\n",
            link_to(&far, port)
        );
        let near = Station::start_with("near", &missing, &[]);
        (Started(far), near, port)
    })
    .await;
    let (far, near, port) = (&l.0 .0, &l.1, l.2);
    let rows = wait_for("the far station to be started and linked", 40, || {
        let rows = near.call("link.list", json!({}));
        (rows[0]["state"] == json!("up")).then_some(rows)
    });
    assert_eq!(rows[0]["station"], json!("far"));
    // It runs by itself: a station of its own, answering on its own port.
    far.wait_ready();
    let page = http()
        .get(format!("http://127.0.0.1:{port}/"))
        .send()
        .await
        .unwrap();
    assert_eq!(page.status().as_u16(), 200);

    // The other link: no spandeck there. Said, with what to do, and it
    // is not tried again and again.
    let row = wait_for("the missing far side to be said", 20, || {
        let row = near.call("link.list", json!({}))[1].clone();
        (row["state"] == json!("needs you")).then_some(row)
    });
    assert_eq!(row["name"], json!("nowhere"));
    let said = row["said"].as_str().unwrap();
    assert!(
        said.contains("nowhere has no spandeck where a link looks for it")
            && said.contains("A link never installs anything")
            && said.contains("spandeck link up nowhere"),
        "{said}"
    );
    // A port of its own was chosen and kept for it.
    let chosen = row["port"].as_u64().unwrap();
    assert!(chosen >= 17400 && chosen != u64::from(port), "{row}");
    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(near.root.join("state/links/nowhere.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["port"], json!(chosen));
    let told = http()
        .get(format!("http://127.0.0.1:{chosen}/"))
        .send()
        .await
        .unwrap();
    assert_eq!(told.status().as_u16(), 503);
    assert_eq!(told.headers()["x-spandeck-link-state"], "needs-you");
    let text = told.text().await.unwrap();
    assert!(
        text.contains("it needs you")
            && text.contains(&format!("http://127.0.0.1:{}/#links", near.port)),
        "{text}"
    );
}

/// The owner's use, in a real browser: the address `spandeck link open`
/// prints is opened, the browser is signed in without a code or a second
/// step, the address keeps nothing of the sign-in, and a pane of the far
/// station is on screen with what its agent printed.
#[test]
#[ignore = "merge tier: a browser"]
fn a_browser_opens_the_far_deck_through_the_link_and_sees_a_pane() {
    let l = linked();
    let pane = l.far.fake(
        json!({"steps": [{"say": "printed on the far side"}, {"work": 600_000}]}),
        json!({"name": "worker"}),
    );
    l.far.wait_text(&pane, "printed on the far side");
    let (url, _, _) = l.open();
    let page = Page::open_address(&url, 1400, 900);
    assert_eq!(
        page.js("[location.host, location.hash.includes('signin'), (localStorage.getItem('spandeck.token') || '').startsWith('dev.')]"),
        json!([format!("localhost:{}", l.port), false, true])
    );
    page.goto(&format!("#/s/far/p/{pane}"));
    page.terminal_face();
    page.wait(
        "what the far agent printed",
        "document.querySelector('.pane .xterm-rows')?.textContent.includes('printed on the far side')",
    );
    // The same address a second time signs nobody in.
    let again = Page::open_signed_out_at(&url, 1000, 700);
    assert_eq!(
        again.js("localStorage.getItem('spandeck.token')"),
        Value::Null
    );
}

/// The owner, 7 Dec 2026: the far station's deck was open on the machine
/// that has the link, the link went, and "there doesn't seem to be a way"
/// to sign it in again from that page (it is the far station's deck, and
/// has no Links). It says the link is what is down and leads to this
/// machine's own deck, at Links.
#[test]
#[ignore = "merge tier: a browser"]
fn a_far_deck_whose_link_went_leads_to_the_deck_that_has_the_link() {
    let l = linked();
    let (url, _, _) = l.open();
    let page = Page::open_address(&url, 1400, 900);
    page.wait(
        "the far deck",
        "!!document.querySelector('.links-btn, .topbar, header')",
    );
    assert!(l.cli(&["down", "devbox"]).0);
    page.wait(
        "the bar that says the link is what is down",
        "!!document.querySelector('.via-link-bar:not([hidden]) .via-link-open')",
    );
    assert_eq!(
        page.js("[document.querySelector('.via-link-bar').textContent.includes('reached over the link devbox from this machine'), document.querySelector('.via-link-open').dataset.to]"),
        json!([true, format!("http://localhost:{}/#links", l.near.port)])
    );
    // Open again: the bar is gone with the reason for it.
    assert!(l.cli(&["up", "devbox"]).0);
    page.wait(
        "the bar to go when the link is back",
        "document.querySelector('.via-link-bar').hidden",
    );
}

/// The owner, the same day: "This is my laptop. I'm running local", and
/// the laptop's own pane said typing was off, because the page was the
/// far station's and asked it for everything. With the two in one fleet,
/// the page carries on through the station of the machine it is open on,
/// which the link's port names, and that station's pane is typed in.
#[test]
#[ignore = "merge tier: a browser"]
fn a_far_deck_whose_link_went_carries_on_through_the_station_it_is_open_on() {
    let l = joined();
    let pane = l.near.fake(
        json!({"steps": [{"say": "printed on the near side"}, {"work": 600_000}]}),
        json!({"name": "local"}),
    );
    l.near.wait_text(&pane, "printed on the near side");
    let (url, _, _) = l.open();
    let page = Page::open_address(&url, 1400, 900);
    page.wait(
        "the near station in the far deck",
        "[...document.querySelectorAll('.station, [data-station]')].some(e => e.textContent.includes('near'))",
    );
    assert!(l.cli(&["down", "devbox"]).0);
    page.wait(
        "the page to work through the near station",
        "document.querySelector('.via-bar')?.textContent.includes('working through near')",
    );
    page.goto(&format!("#/s/near/p/{pane}"));
    page.terminal_face();
    page.wait(
        "the near pane, live",
        "document.querySelector('.pane .xterm-rows')?.textContent.includes('printed on the near side') && !document.querySelector('.pane')?.textContent.includes('typing is off')",
    );
}

/// A stand-in for `ssh` on a server that takes passwords only. With
/// `BatchMode` it is refused, as OpenSSH is; without, it asks for the
/// password through ssh's own askpass helper and takes one only. A
/// sign-in that worked leaves the control socket (here a file) that
/// later carriers go through, and `-O check` and `-O exit` answer for it.
/// Every sign-in tried is a line in `signins`.
fn password_ssh(dir: &std::path::Path, far: &Station) -> String {
    use std::os::unix::fs::PermissionsExt;
    let ssh = dir.join("ssh");
    let script = format!(
        r#"#!/bin/sh
ctl=""; op=""; master=no; prev=""
for a in "$@"; do
  case "$prev" in -S) ctl="$a";; -O) op="$a";; esac
  case "$a" in ControlMaster=yes) master=yes;; esac
  prev="$a"
done
case "$op" in
  check) [ -n "$ctl" ] && [ -e "$ctl" ]; exit $?;;
  exit) rm -f "$ctl"; exit 0;;
esac
if [ "$master" = yes ]; then
  echo tried >> "{log}"
  pw=$("$SSH_ASKPASS" "me@devbox's password: ")
  if [ "$pw" = "{password}" ]; then : > "$ctl"; exit 0; fi
  echo "me@devbox: Permission denied (publickey,password)." >&2
  exit 255
fi
if [ -n "$ctl" ] && [ -e "$ctl" ]; then
  exec env PATH="{bin}:$PATH" SPANDECK_STATE_DIR="{state}" SPANDECK_CONFIG_DIR="{config}" HOME="{home}" spandeck link --stdio
fi
echo "me@devbox: Permission denied (publickey,password)." >&2
exit 255
"#,
        log = dir.join("signins").display(),
        password = PASSWORD,
        bin = std::path::Path::new(SPANDECK).parent().unwrap().display(),
        state = far.root.join("state").display(),
        config = far.root.join("config").display(),
        home = far.root.join("home").display(),
    );
    std::fs::write(&ssh, script).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    // The desktop's notice: a stand-in that writes down each one shown.
    for name in ["notify-send", "osascript"] {
        let at = dir.join(name);
        std::fs::write(
            &at,
            format!(
                "#!/bin/sh\necho shown >> \"{}\"\ntrap 'echo gone >> \"{}\"; exit 0' TERM\nsleep 600 &\nwait\n",
                dir.join("notices").display(),
                dir.join("closed").display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    ssh.display().to_string()
}

const PASSWORD: &str = "Zq9-correct-horse-7781";

fn lines_of(file: &std::path::Path) -> usize {
    std::fs::read_to_string(file)
        .map(|t| t.lines().count())
        .unwrap_or(0)
}

/// Is `needle` in any file under `dir`?
fn found_under(dir: &std::path::Path, needle: &[u8]) -> Option<std::path::PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if let Some(hit) = found_under(&path, needle) {
                return Some(hit);
            }
        } else if kind.is_file() {
            let bytes = std::fs::read(&path).unwrap_or_default();
            if bytes.windows(needle.len()).any(|w| w == needle) {
                return Some(path);
            }
        }
    }
    None
}

/// The owner, 2 Dec 2026 (issue #2): "could spandeck just prompt for a
/// password to startup again, either from reboot, sleep etc?" On a server
/// that takes passwords only the link is "needs you": said once on the
/// desktop and in the Inbox, not once a try. A wrong password is said and
/// never tried a second time. The right one makes one connection, which
/// later carriers use with no password. And the password is in no file
/// the station keeps.
#[test]
#[ignore = "merge tier: two stations and a stand-in for ssh"]
fn a_link_that_wants_a_password_is_signed_in_once_and_reconnects_without_it() {
    let far = Station::start("far");
    let dir = tempfile::tempdir().unwrap();
    let ssh = password_ssh(dir.path(), &far);
    let port = free_port();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let near = Station::start_with(
        "near",
        &format!("[[link]]\nname = \"devbox\"\nport = {port}\ncmd = [\"{ssh}\", \"me@devbox\"]\n"),
        &[("PATH", &path), ("DISPLAY", ":99")],
    );
    let l = Linked { near, far, port };
    let signins = dir.path().join("signins");
    let notices = dir.path().join("notices");

    // It needs the owner, says how, and has told them once.
    let row = l.wait_state("needs you");
    assert_eq!(row["signin"], json!(true), "{row}");
    let said = row["said"].as_str().unwrap();
    assert!(said.contains("`spandeck link signin devbox`"), "{said}");
    wait_for_or(
        "the desktop's notice",
        10,
        || format!("{} shown", lines_of(&notices)),
        || (lines_of(&notices) == 1).then_some(()),
    );
    let inbox = |l: &Linked| {
        l.near
            .call("notify.list", json!({}))
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|n| n["title"] == json!("devbox needs you to sign in"))
            .count()
    };
    assert_eq!(inbox(&l), 1);
    // Tried again twice by the owner's `link up`: still needing them,
    // and nothing said a second time.
    for _ in 0..2 {
        let (ok, out) = l.cli(&["up", "devbox"]);
        assert!(ok, "{out}");
        std::thread::sleep(Duration::from_millis(700));
        l.wait_state("needs you");
    }
    assert_eq!(
        lines_of(&notices),
        1,
        "one notice for one time it needs the owner"
    );
    assert_eq!(inbox(&l), 1);
    assert_eq!(lines_of(&signins), 0, "nothing signs in by itself");

    // A wrong password: said, and tried once.
    let wrong = l
        .near
        .try_call(
            "link.unlock",
            json!({"name": "devbox", "password": "not-it"}),
        )
        .unwrap_err()
        .to_string();
    assert!(
        wrong.contains("the password was not taken for the link devbox"),
        "{wrong}"
    );
    assert!(wrong.contains("not tried again"), "{wrong}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(lines_of(&signins), 1, "a wrong password is tried once");
    assert_eq!(l.row()["state"], json!("needs you"));

    // The right one, as the owner types it at the command line.
    let mut child = l
        .near
        .command(SPANDECK)
        .args(["link", "signin", "devbox"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{PASSWORD}").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    assert!(
        !text.contains(PASSWORD),
        "the password is never shown: {text}"
    );
    let up = l.wait_state("up");
    assert_eq!(up["station"], json!("far"));
    assert_eq!(up["signin"], json!(false));
    assert_eq!(lines_of(&signins), 2);

    // The carrier ends (a blip): the link comes back through the same
    // connection, and nobody is asked.
    let pid = up["pid"].as_u64().unwrap();
    assert!(Command::new("kill")
        .arg(pid.to_string())
        .status()
        .unwrap()
        .success());
    wait_for_or(
        "the link to be up again with another carrier",
        30,
        || l.row().to_string(),
        || Some(l.row()).filter(|r| r["state"] == json!("up") && r["pid"].as_u64() != Some(pid)),
    );
    assert_eq!(lines_of(&signins), 2, "a reconnection asks for no password");
    assert_eq!(lines_of(&notices), 1);
    // The notice that asked for the sign-in was taken off the desktop
    // when the link came up (seen on the Mac: an earlier alert was still
    // on screen when the next one was raised).
    assert_eq!(lines_of(&dir.path().join("closed")), 1);

    // Held closed is closed: the connection of the sign-in ends too.
    let (ok, out) = l.cli(&["down", "devbox"]);
    assert!(ok, "{out}");
    l.wait_state("held");
    wait_for_or(
        "the control socket to be gone",
        10,
        || "still there".to_string(),
        || {
            std::fs::read_dir(l.near.root.join("state"))
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().ends_with(".ctl"))
                .then_some(())
        },
    );

    // The password is in nothing either station keeps: no log, no
    // database, not the ship's log.
    for station in [&l.near, &l.far] {
        assert_eq!(
            found_under(&station.root, PASSWORD.as_bytes()),
            None,
            "the password was written down"
        );
    }
    let log = l.near.call("log.query", json!({"limit": 200})).to_string();
    assert!(
        log.contains("link.signed_in") && log.contains("link.signin_failed"),
        "{log}"
    );
    assert!(!log.contains(PASSWORD) && !log.contains("not-it"));
}

/// The owner's rule of 2 Dec 2026 (issue #2): "who is calling is always
/// known". A request to be let in that comes over the link says so, with
/// the near station's name. One sent to 127.0.0.1 on either station of a
/// link is refused: on a server other people log in to, any of them could
/// have sent it. And a station no link touches takes one as before.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: two stations"]
async fn a_request_over_the_link_says_so_and_one_from_plain_loopback_is_refused() {
    let l = tokio::task::spawn_blocking(linked).await.unwrap();
    let ask = |url: String, host: String| async move {
        let got = http()
            .post(format!("{url}/api/device/request"))
            .header("host", host)
            .json(&json!({"name": "a browser"}))
            .send()
            .await
            .unwrap();
        (got.status().as_u16(), got.text().await.unwrap_or_default())
    };
    // Over the link: taken, and listed with where it came from.
    let (status, text) = ask(
        format!("http://127.0.0.1:{}", l.port),
        format!("localhost:{}", l.port),
    )
    .await;
    assert_eq!(status, 200, "{text}");
    let far = l.far.call("trust.status", json!({}));
    let waiting = far["requests"].as_array().unwrap();
    assert_eq!(waiting.len(), 1, "{far}");
    assert_eq!(waiting[0]["via"], json!("link:near"), "{far}");
    // Straight to the far station's own listener, as another user of
    // that machine would: refused, and nothing more waits.
    let (status, text) = ask(
        format!("http://127.0.0.1:{}", l.far.port),
        format!("127.0.0.1:{}", l.far.port),
    )
    .await;
    assert_eq!(status, 403, "{text}");
    assert!(text.contains("not taken from 127.0.0.1"), "{text}");
    assert_eq!(
        l.far.call("trust.status", json!({}))["requests"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // The same at the station that has the link.
    let (status, text) = ask(
        format!("http://127.0.0.1:{}", l.near.port),
        format!("127.0.0.1:{}", l.near.port),
    )
    .await;
    assert_eq!(status, 403, "{text}");
    // A request to join, sent to 127.0.0.1, is refused the same way.
    let join = http()
        .post(format!("http://127.0.0.1:{}/api/peer/rpc", l.far.port))
        .json(&json!({"method": "fleet.join.request", "params": {"station": "mallory"}, "from": "mallory", "protocol": 2}))
        .send()
        .await
        .unwrap();
    assert_eq!(join.status().as_u16(), 403);
    // A station with no link is as it was: this machine may ask.
    let plain = tokio::task::spawn_blocking(|| Station::start("plain"))
        .await
        .unwrap();
    let (status, text) = ask(
        format!("http://127.0.0.1:{}", plain.port),
        format!("127.0.0.1:{}", plain.port),
    )
    .await;
    assert_eq!(status, 200, "{text}");
    let view = plain.call("trust.status", json!({}));
    assert_eq!(view["requests"][0]["via"], json!("here"), "{view}");
    tokio::task::spawn_blocking(move || drop((l, plain)))
        .await
        .unwrap();
}

/// The same sign-in, in the deck of the station that has the link (issue
/// #2: "Sign in to <link> in the deck"): the top bar says a link waits,
/// its panel says what ssh said as text, the password goes from the box
/// to the station and is gone from the page, and the link is up.
#[test]
#[ignore = "merge tier: a browser, two stations and a stand-in for ssh"]
fn a_link_is_signed_in_from_the_deck_of_the_station_that_has_it() {
    let far = Station::start("far");
    let dir = tempfile::tempdir().unwrap();
    let ssh = password_ssh(dir.path(), &far);
    let port = free_port();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let near = Station::start_with(
        "near",
        &format!("[[link]]\nname = \"devbox\"\nport = {port}\ncmd = [\"{ssh}\", \"me@devbox\"]\n"),
        &[("PATH", &path), ("DISPLAY", ":99")],
    );
    let l = Linked { near, far, port };
    l.wait_state("needs you");
    let page = Page::open(&l.near, 1400, 900);
    page.wait(
        "the Links button to say one waits",
        "document.querySelector('.links-btn.attn .count')?.textContent === '1'",
    );
    page.js("document.querySelector('.links-btn').click()");
    page.wait(
        "the link's row with its sign-in",
        "!!document.querySelector('.links-list [data-link=\"devbox\"] input[type=password]')",
    );
    assert_eq!(
        page.js("[document.querySelector('.links-list .link-state').textContent, document.querySelector('.links-list .link-said').textContent.includes('Permission denied'), document.querySelector('.links-list .link-said').children.length]"),
        json!(["needs you", true, 0])
    );
    // The caret stays in the box while the panel keeps itself up to date
    // (it once left within a second, so no password could be typed).
    page.js("document.querySelector('.links-list input[type=password]').focus()");
    std::thread::sleep(std::time::Duration::from_millis(2500));
    assert_eq!(
        page.js(
            "document.activeElement === document.querySelector('.links-list input[type=password]')"
        ),
        json!(true)
    );
    // A wrong one is said in the panel, and the box is empty again.
    let type_and_send = |password: &str| {
        page.js(&format!(
            "(() => {{ const i = document.querySelector('.links-list input[type=password]'); i.value = {}; document.querySelector('.links-list .link-signin button').click(); return i.value; }})()",
            json!(password)
        ))
    };
    assert_eq!(type_and_send("not-it"), json!(""));
    page.wait(
        "what went wrong, in the panel",
        "document.querySelector('.link-signin-said')?.textContent.includes('the password was not taken')",
    );
    assert_eq!(type_and_send(PASSWORD), json!(""));
    l.wait_state("up");
    page.wait(
        "the row to say it is up, with no sign-in",
        "document.querySelector('.links-list .link-state')?.textContent === 'up' && !document.querySelector('.links-list input[type=password]')",
    );
    page.wait(
        "the button to stop asking",
        "!document.querySelector('.links-btn.attn')",
    );
    assert_eq!(
        page.js(&format!(
            "document.documentElement.innerHTML.includes({})",
            json!(PASSWORD)
        )),
        json!(false)
    );
    assert_eq!(lines_of(&dir.path().join("signins")), 2);
}

/// What each station's fleet says of another: its state and where it is
/// reached.
fn seen(s: &Station, other: &str) -> Value {
    s.call("fleet.view", json!({}))["stations"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .find(|p| p["station"] == json!(other))
        .unwrap_or(Value::Null)
}

/// The far station asks, over the link, to join the near one's fleet, and
/// the request is approved by its code. Afterwards each lists the other
/// as a station that answers.
fn joined() -> Linked {
    let l = linked();
    let (ok, said) = l.cli(&["join", "devbox"]);
    assert!(ok, "{said}");
    let code = said
        .split("the code ")
        .nth(1)
        .and_then(|rest| rest.split('.').next())
        .expect(&said)
        .trim()
        .to_string();
    let waiting = l.near.call("trust.status", json!({}));
    let req = &waiting["requests"][0];
    assert_eq!(req["code"], json!(code), "{waiting}");
    assert_eq!(req["name"], json!("far"), "{waiting}");
    assert_eq!(req["via"], json!("link:devbox"), "{waiting}");
    l.near.call("trust.approve", json!({"request": code}));
    for (at, other) in [(&l.near, "far"), (&l.far, "near")] {
        wait_for_or(
            &format!("{other} to answer as a station of the fleet"),
            40,
            || seen(at, other).to_string(),
            || (seen(at, other)["state"] == json!("online")).then_some(()),
        );
    }
    l
}

/// The owner, 2 Dec 2026 (issue #2): "what could I change in the code to
/// make this operate exactly like tailscale but over ssh instead?" A
/// station reached over a link joins by the usual request and approval,
/// and then the two are one fleet in both directions: each lists the
/// other, the far one reaches the near one at its helper's socket and
/// nowhere on a network, and a call goes each way.
#[test]
#[ignore = "merge tier: two stations"]
fn a_linked_station_joins_the_fleet_and_calls_go_both_ways() {
    let l = joined();
    assert_eq!(
        seen(&l.near, "far")["addr"],
        json!(format!("127.0.0.1:{}", l.port))
    );
    let back = seen(&l.far, "near")["addr"].as_str().unwrap().to_string();
    assert!(back.starts_with("unix:"), "{back}");
    wait_for_or(
        "the link to say it has joined",
        10,
        || l.row().to_string(),
        || (l.row()["joined"] == json!(true)).then_some(()),
    );
    // The owner's request passed on, each way.
    let far = l.near.call(
        "peer.call",
        json!({"station": "far", "method": "station.info", "params": {}}),
    );
    assert_eq!(far["station"], json!("far"));
    let near = l.far.call(
        "peer.call",
        json!({"station": "near", "method": "station.info", "params": {}}),
    );
    assert_eq!(near["station"], json!("near"));
}

/// A stand-in agent that has ended its turn and waits: one that mail
/// sent to it is told of.
fn idle_agent(s: &Station, name: &str) -> String {
    let pane = s.fake(
        json!({"steps": [{"turn_end": "ready"}], "on_input": [{"turn_end": "ok"}]}),
        json!({"name": name}),
    );
    s.wait_state(&pane, "done");
    pane
}

fn told_of_mail(s: &Station, pane: &str) -> bool {
    s.log("msg.nudged").iter().any(|e| e["pane"] == json!(pane))
}

/// "One fleet, the same view everywhere" (issue #2): with the link
/// joined, a deck at either station attaches to a pane of the other
/// through its own station, agents write to each other both ways, and
/// stop-all at one stops the work at both.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: two stations"]
async fn panes_mail_and_stop_all_work_both_ways_over_a_joined_link() {
    let l = std::sync::Arc::new(off(joined).await);
    let ll = l.clone();
    let (on_near, on_far) = off(move || {
        let say = |what: &str| json!({"steps": [{"wait_file": "go"}, {"say": what}, {"prompt": "long job"}, {"work": 600_000}]});
        (
            ll.near.fake(say("printed on the near side"), json!({"name": "nearworker"})),
            ll.far.fake(say("printed on the far side"), json!({"name": "farworker"})),
        )
    })
    .await;
    // A deck at the near station shows a pane of the far one...
    let deck = Deck::open(&l.near, l.near.port, "tab-near").await;
    let chan = deck
        .attach(json!({"pane": on_far, "station": "far"}))
        .await
        .unwrap();
    std::fs::write(l.far.root.join("home/go"), "").unwrap();
    deck.shows(chan, "printed on the far side").await;
    // ...and a deck at the far station, a pane of the near one: the
    // socket goes back over the link.
    let deck = Deck::open(&l.far, l.far.port, "tab-far").await;
    let chan = deck
        .attach(json!({"pane": on_near, "station": "near"}))
        .await
        .unwrap();
    std::fs::write(l.near.root.join("home/go"), "").unwrap();
    deck.shows(chan, "printed on the near side").await;

    // Mail, both ways.
    let ll = l.clone();
    off(move || {
        let near_reader = idle_agent(&ll.near, "nearreader");
        let far_reader = idle_agent(&ll.far, "farreader");
        ll.near.call(
            "msg.send",
            json!({"to": "farreader@far", "body": "from near"}),
        );
        ll.far.call(
            "msg.send",
            json!({"to": "nearreader@near", "body": "from far"}),
        );
        wait_for("the far agent to be told of its mail", 30, || {
            told_of_mail(&ll.far, &far_reader).then_some(())
        });
        wait_for("the near agent to be told of its mail", 30, || {
            told_of_mail(&ll.near, &near_reader).then_some(())
        });
        // Stop-all at the far station stops the work at both.
        ll.near.wait_state(&on_near, "working");
        ll.far.wait_state(&on_far, "working");
        let out = ll.far.call("stop.all", json!({"scope": "fleet"}));
        assert_eq!(out["stops"].as_array().unwrap().len(), 2, "{out}");
        ll.near.wait_text(&on_near, "[fake] interrupted");
        ll.far.wait_text(&on_far, "[fake] interrupted");
    })
    .await;
}

/// A `[[link]]` under another name than `devbox`.
fn link_named(name: &str, far: &Station, port: u16) -> String {
    link_to(far, port).replace("\"devbox\"", &format!("\"{name}\""))
}

/// `spandeck link <args>` at `s`.
fn link_cli(s: &Station, args: &[&str]) -> (bool, String) {
    let out = s
        .command(SPANDECK)
        .arg("link")
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn link_state(s: &Station, name: &str) -> Value {
    s.call("link.list", json!({}))
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .find(|l| l["name"] == json!(name))
        .unwrap_or(Value::Null)
}

/// Ask the far station of `link` into `hub`'s fleet and approve it.
fn join_over(hub: &Station, link: &str) {
    wait_for_or(
        &format!("the link {link} to be up"),
        30,
        || link_state(hub, link).to_string(),
        || (link_state(hub, link)["state"] == json!("up")).then_some(()),
    );
    let (ok, said) = link_cli(hub, &["join", link]);
    assert!(ok, "{said}");
    let code = said
        .split("the code ")
        .nth(1)
        .and_then(|rest| rest.split('.').next())
        .expect(&said)
        .trim()
        .to_string();
    hub.call("trust.approve", json!({"request": code}));
}

fn wait_online(at: &Station, other: &str) -> Value {
    wait_for_or(
        &format!("{} to list {other} as answering", at.name),
        60,
        || seen(at, other).to_string(),
        || Some(seen(at, other)).filter(|p| p["state"] == json!("online")),
    )
}

/// "The station holding the links is the hub" (issue #2): a station of
/// the fleet that was found another way reaches a linked station through
/// the station that holds its link, and the linked station reaches it the
/// same way: each lists the other, calls go both ways, a deck at one
/// shows a pane of the other, and mail arrives. With two links, the two
/// far stations reach each other through the hub too.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "merge tier: four stations"]
async fn the_rest_of_the_fleet_reaches_a_linked_station_through_the_station_that_holds_its_link() {
    let (hub, third, far, far2) = off(|| {
        let far = Station::start("far");
        let far2 = Station::start("fartwo");
        let (ph, pt) = (free_port(), free_port());
        let links = format!(
            "{}{}",
            link_named("devbox", &far, free_port()),
            link_named("devtwo", &far2, free_port())
        );
        let hub = Station::in_fleet("hub", ph, &[pt], &links);
        let third = Station::in_fleet("third", pt, &[ph], "");
        wait_online(&hub, "third");
        join_over(&hub, "devbox");
        join_over(&hub, "devtwo");
        (hub, third, far, far2)
    })
    .await;
    let (hub, third, far, far2) = (
        std::sync::Arc::new(hub),
        std::sync::Arc::new(third),
        std::sync::Arc::new(far),
        std::sync::Arc::new(far2),
    );
    let (h, t, f, f2) = (hub.clone(), third.clone(), far.clone(), far2.clone());
    let (on_far, on_third) = off(move || {
        // Everyone lists everyone, and says how each is reached.
        assert_eq!(wait_online(&t, "far")["addr"], json!("via:hub/far"));
        assert_eq!(wait_online(&f, "third")["addr"], json!("via:hub/third"));
        assert_eq!(wait_online(&f, "fartwo")["addr"], json!("via:hub/fartwo"));
        assert_eq!(wait_online(&f2, "far")["addr"], json!("via:hub/far"));
        wait_online(&h, "far");
        wait_online(&h, "fartwo");
        // Calls, each way, through the hub.
        for (from, to) in [(&t, "far"), (&f, "third"), (&f, "fartwo"), (&f2, "far")] {
            let info = from.call(
                "peer.call",
                json!({"station": to, "method": "station.info", "params": {}}),
            );
            assert_eq!(info["station"], json!(to), "{} asked {to}", from.name);
        }
        let say =
            |what: &str| json!({"steps": [{"wait_file": "go"}, {"say": what}, {"work": 600_000}]});
        (
            f.fake(say("printed on the far side"), json!({"name": "farworker"})),
            t.fake(say("printed on the third"), json!({"name": "thirdworker"})),
        )
    })
    .await;
    // A deck at the third station shows a pane of the linked one, and a
    // deck at the linked one a pane of the third.
    let deck = Deck::open(&third, third.port, "tab-third").await;
    let chan = deck
        .attach(json!({"pane": on_far, "station": "far"}))
        .await
        .unwrap();
    std::fs::write(far.root.join("home/go"), "").unwrap();
    deck.shows(chan, "printed on the far side").await;
    let deck = Deck::open(&far, far.port, "tab-far").await;
    let chan = deck
        .attach(json!({"pane": on_third, "station": "third"}))
        .await
        .unwrap();
    std::fs::write(third.root.join("home/go"), "").unwrap();
    deck.shows(chan, "printed on the third").await;
    // Mail between agents on the two.
    let (t, f) = (third.clone(), far.clone());
    off(move || {
        let far_reader = idle_agent(&f, "farreader");
        let third_reader = idle_agent(&t, "thirdreader");
        t.call(
            "msg.send",
            json!({"to": "farreader@far", "body": "from third"}),
        );
        f.call(
            "msg.send",
            json!({"to": "thirdreader@third", "body": "from far"}),
        );
        wait_for("the far agent to be told of its mail", 30, || {
            told_of_mail(&f, &far_reader).then_some(())
        });
        wait_for(
            "the third station's agent to be told of its mail",
            30,
            || told_of_mail(&t, &third_reader).then_some(()),
        );
    })
    .await;
    drop(deck);
    off(move || drop((hub, third, far, far2))).await;
}

/// The owner, 2 Dec 2026: "I still think a fleet at work should not
/// connect to a fleet at home." A link joins one station into one fleet
/// and never two fleets into one: a station that has fleet-mates of its
/// own is refused by a station that has some too, with the reason, and
/// nothing waits to be approved. And before anything has joined, the far
/// side of a link reaches nothing of the near station.
#[test]
#[ignore = "merge tier: four stations"]
fn a_link_never_joins_two_fleets_into_one() {
    let work = Station::several(&[
        ("workbox", Some(&"6b".repeat(32))),
        ("workmate", Some(&"6b".repeat(32))),
    ]);
    wait_online(&work[0], "workmate");
    let (ph, pm) = (free_port(), free_port());
    let home = Station::in_fleet(
        "homehub",
        ph,
        &[pm],
        &link_named("devbox", &work[0], free_port()),
    );
    let mate = Station::in_fleet("homemate", pm, &[ph], "");
    wait_online(&home, "homemate");
    wait_for_or(
        "the link to be up",
        30,
        || link_state(&home, "devbox").to_string(),
        || (link_state(&home, "devbox")["state"] == json!("up")).then_some(()),
    );
    // Not joined: what the far station sends towards the near one's
    // fleet endpoints gets nowhere.
    let back = work[0]
        .root
        .join("state")
        .read_dir()
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension()
                .is_some_and(|e| e.to_string_lossy().starts_with("back"))
        });
    assert!(back.is_some(), "the helper listens for its station");
    let refused_before = link_state(&home, "devbox");
    let (ok, said) = link_cli(&home, &["join", "devbox"]);
    assert!(!ok, "{said}");
    assert!(said.contains("never two fleets into one"), "{said}");
    assert!(
        said.contains("workmate") && said.contains("homemate"),
        "{said}"
    );
    assert_eq!(
        home.call("trust.status", json!({}))["requests"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    std::thread::sleep(Duration::from_secs(3));
    for (at, other) in [
        (&home, "workbox"),
        (&mate, "workbox"),
        (&work[0], "homehub"),
        (&work[1], "homehub"),
    ] {
        assert_ne!(
            seen(at, other)["state"],
            json!("online"),
            "{} lists {other}",
            at.name
        );
    }
    assert_eq!(
        link_state(&home, "devbox")["joined"],
        json!(false),
        "{refused_before}"
    );
    assert_eq!(link_state(&home, "devbox")["state"], json!("up"));
}

/// "Reconnecting" (issue #2): what joined stays joined. After the station
/// that holds the link is ended and started again, and after the far one
/// is, the link comes up by itself and the two are one fleet with nobody
/// asked: each lists the other as answering, and a call goes each way.
#[test]
#[ignore = "merge tier: two stations, each restarted"]
fn a_joined_link_is_one_fleet_again_after_either_station_restarts() {
    let mut l = joined();
    let both_ways = |l: &Linked| {
        l.wait_state("up");
        wait_online(&l.near, "far");
        wait_online(&l.far, "near");
        for (from, to) in [(&l.near, "far"), (&l.far, "near")] {
            let info = wait_for(&format!("{} to reach {to}", from.name), 40, || {
                from.try_call(
                    "peer.call",
                    json!({"station": to, "method": "station.info", "params": {}}),
                )
                .ok()
            });
            assert_eq!(info["station"], json!(to));
        }
        assert_eq!(
            l.near.call("trust.status", json!({}))["requests"]
                .as_array()
                .unwrap()
                .len(),
            0
        );
    };
    l.near.kill9();
    l.near.launch();
    both_ways(&l);
    l.far.kill9();
    l.far.launch();
    both_ways(&l);
}

/// What happened on the owner's server (issue #2): its login shell sets a
/// proxy whose `NO_PROXY` names `localhost` and not `127.0.0.1`, and the
/// first join went to the proxy: "bad reply: error decoding response
/// body". Stations never call each other through a proxy: with such
/// settings two stations find each other, a call goes each way, and the
/// proxy sees nothing.
#[test]
#[ignore = "merge tier: two stations and a stand-in for a proxy"]
fn stations_reach_each_other_whatever_the_proxy_settings_say() {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", proxy.local_addr().unwrap());
    let asked = std::sync::Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    std::thread::spawn(move || {
        for mut conn in proxy.incoming().flatten() {
            count.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 2048];
            let _ = conn.read(&mut buf);
            let page = "<html><body>Access denied by the proxy</body></html>";
            let _ = write!(
                conn,
                "HTTP/1.1 403 Forbidden\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                page.len()
            );
        }
    });
    let env = |_: &str, _: &std::path::Path| {
        let vars = ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"]
            .iter()
            .map(|v| (v.to_string(), at.clone()))
            .chain([
                ("NO_PROXY".to_string(), "localhost".to_string()),
                ("no_proxy".to_string(), "localhost".to_string()),
            ])
            .collect();
        (String::new(), vars)
    };
    let fleet = Station::fleet(&["alpha", "bravo"], env);
    wait_online(&fleet[0], "bravo");
    wait_online(&fleet[1], "alpha");
    for (from, to) in [(&fleet[0], "bravo"), (&fleet[1], "alpha")] {
        let info = from.call(
            "peer.call",
            json!({"station": to, "method": "station.info", "params": {}}),
        );
        assert_eq!(info["station"], json!(to));
    }
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "a station's call went to the proxy"
    );
}

/// The same join from the deck of the station that has the link (issue
/// #2: "one deck for both"): Links offers it, says the code the far
/// station shows, and the request under Access says it came over the
/// link. Approved there, the far station's pane is in this deck.
#[test]
#[ignore = "merge tier: a browser and two stations"]
fn a_linked_station_is_added_to_the_fleet_from_the_deck() {
    let l = linked();
    let pane = l.far.fake(
        json!({"steps": [{"say": "printed on the far side"}, {"work": 600_000}]}),
        json!({"name": "worker"}),
    );
    let page = Page::open(&l.near, 1400, 900);
    page.wait("the Links button", "!!document.querySelector('.links-btn')");
    page.js("document.querySelector('.links-btn').click()");
    page.wait(
        "the offer to add it",
        "!!document.querySelector('.links-list .link-join')",
    );
    page.js("document.querySelector('.links-list .link-join').click()");
    page.wait(
        "the code the far station shows",
        "!!document.querySelector('.link-join-said .code')?.textContent",
    );
    let code = page.js("document.querySelector('.link-join-said .code').textContent");
    let waiting = l.near.call("trust.status", json!({}));
    assert_eq!(waiting["requests"][0]["code"], code, "{waiting}");
    page.js("document.querySelector('.link-join-said button').click()");
    page.wait(
        "the request under Access, with where it came from",
        "document.querySelector('.request-from')?.textContent.includes('over the link from devbox')",
    );
    page.js("[...document.querySelectorAll('.dialog button')].find(b => b.textContent === 'Approve').click()");
    wait_online(&l.near, "far");
    page.goto(&format!("#/s/far/p/{pane}"));
    page.terminal_face();
    page.wait(
        "what the far agent printed, in this station's deck",
        "document.querySelector('.pane .xterm-rows')?.textContent.includes('printed on the far side')",
    );
    page.goto("#/fleet");
    page.js("document.querySelector('.links-btn').click()");
    page.wait(
        "the link to say it is in this fleet",
        "!!document.querySelector('.links-list .link-joined')",
    );
}

/// Live canary (issue #2, "two real agents message each other both
/// ways"): the real Claude Code in a pane of each of two stations joined
/// over a link. One writes to the other; the other reads its mail and
/// writes back what it read. Spends a little quota; run with
/// `cargo test -p spandeck --test link -- --ignored canary`.
#[test]
#[ignore]
fn canary_two_real_agents_write_to_each_other_over_a_joined_link() {
    let real_home = std::env::var("HOME").unwrap();
    let far = Station::start_with("far", "", &[("HOME", &real_home)]);
    let port = free_port();
    let near = Station::start_with("near", &link_to(&far, port), &[("HOME", &real_home)]);
    join_over(&near, "devbox");
    wait_online(&near, "far");
    wait_online(&far, "near");
    let agent = |s: &Station, name: &str, prompt: String| {
        let work = s.git_repo(&format!("{name}-work"));
        s.call(
            "pane.spawn",
            json!({
                "agent": "claude", "cwd": work, "name": name,
                "args": ["-p", "--model", "haiku", "--allowedTools", "Bash"],
                "prompt": prompt,
            }),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let word = "pineapple-4271";
    let farbot = agent(
        &far,
        "farbot",
        format!("Use the Bash tool for each step. 1) Run exactly: sleep 25 ; {SPANDECK} inbox --all   2) Find the message from nearbot and its body. 3) Run exactly: {SPANDECK} send nearbot@near \"far read: BODY\" with BODY replaced by that body. Then reply with the single word done."),
    );
    let nearbot = agent(
        &near,
        "nearbot",
        format!("Use the Bash tool to run exactly: {SPANDECK} send farbot@far \"{word}\" . Then reply with the single word done."),
    );
    // An agent's first route to another station waits for the owner's
    // approval (Approvals in the deck): given here, for these two
    // throwaway stations, as soon as each is asked.
    let allow = |s: &Station| {
        for a in s
            .call("approval.list", json!({}))
            .as_array()
            .cloned()
            .unwrap_or_default()
        {
            if let Some(id) = a["id"].as_str() {
                let _ = s.try_call("approval.answer", json!({"id": id, "allow": true}));
            }
        }
    };
    // What arrived, by the station's own log: who it was from and to.
    let received = |s: &Station, from: &str, to: &str| {
        s.log("msg.received").iter().any(|e| {
            e["data"]["from"].as_str().is_some_and(|f| f.contains(from))
                && e["data"]["to"].as_str().is_some_and(|t| t.contains(to))
        })
    };
    wait_for_or(
        "the far station to have the near agent's message",
        150,
        || format!("near pane:\n{}", near.text(&nearbot)),
        || {
            allow(&near);
            received(&far, "nearbot", "farbot").then_some(())
        },
    );
    // The far agent read it and wrote back what it read.
    wait_for_or(
        "the near station to have the far agent's answer",
        240,
        || format!("far pane:\n{}", far.text(&farbot)),
        || {
            allow(&far);
            received(&near, "farbot", "nearbot").then_some(())
        },
    );
    let said = near.call("msg.recent", json!({"limit": 50})).to_string();
    assert!(said.contains(&format!("far read: {word}")), "{said}");
}
