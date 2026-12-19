//! A web browser in a pane (DECISIONS.md, "A web browser in a pane").
//!
//! A Chrome runs on the station, with no window, and what it shows is sent
//! to the Control Deck as pictures; what the owner does there (the mouse,
//! the keys, an address) is sent back. So the page is fetched from the
//! station: its own `localhost`, and whatever that machine can reach.
//!
//! Three programs, all this one:
//!
//!   the pane's      `spandeck browser-host`, the program of a browser pane.
//!                   It has the pane's terminal, where it says what the
//!                   pane is, and it holds the pane's page open: when it
//!                   ends (the pane is closed), the page is closed.
//!   the service     `spandeck browser-service`, one for the station,
//!                   started by the first pane's program and ended when the
//!                   last page has been closed for a while. It starts the
//!                   Chrome and keeps one page of it for each pane.
//!   the station     answers the owner's `browser.frame` and `browser.do`
//!                   by asking the service (`Daemon::browser_call`).
//!
//! Rules kept here:
//!   - Chrome is driven through two pipes of its own
//!     (`--remote-debugging-pipe`): there is no port another program or
//!     user of the machine could connect to.
//!   - It has a profile of its own, in spandeck's state folder: never the
//!     owner's own browser's, its sign-ins or its history.
//!   - A page's address and title go to the owner's deck and nowhere else:
//!     not to the pane's terminal, which an agent may read, and not to a
//!     log.
//!   - Nothing here is for an agent. `browser.*` is on no agent's list and
//!     no station's.
//!   - spandeck installs no browser. A station with none says so.

use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use spandeck_terminal::sys;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};

use crate::daemon::{invalid, Daemon, Result};
use crate::paths::Paths;

/// A station that has browser panes says so (`station.info`, `caps`).
pub const CAP: &str = "browser";
pub const HOST_ARG: &str = "browser-host";
pub const SERVICE_ARG: &str = "browser-service";

const ENV_SOCK: &str = "SPANDECK_BROWSER_SOCK";
const ENV_DIR: &str = "SPANDECK_BROWSER_DIR";
const ENV_URL: &str = "SPANDECK_BROWSER_URL";
const ENV_DOWNLOADS: &str = "SPANDECK_BROWSER_DOWNLOADS";
/// Which Chrome, when the owner names one (`browser = "…"` in config.toml).
pub const ENV_CHROME: &str = "SPANDECK_CHROME";
const ENV_NO_SANDBOX: &str = "SPANDECK_BROWSER_NO_SANDBOX";
/// Where the list of browsers to fetch is asked for, when it is not
/// Google's (a test's stand-in).
const ENV_INDEX: &str = "SPANDECK_BROWSER_INDEX";
/// Chrome for Testing: Google's own builds of Chrome, for every system a
/// browser pane is built for, with the address of each.
const INDEX: &str = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
/// What a pane with no browser can be offered: fetch one, or run the one
/// there is without its sandbox.
const FIX_INSTALL: &str = "install";
const FIX_SANDBOX: &str = "sandbox";

// ---- sound (DECISIONS.md, "Sound in a browser pane")
//
// Chrome gives a program that drives it pictures of a page and nothing of
// what the page plays. Its own tab capture gives both, to an extension. So
// the station's Chrome is given a small one of spandeck's own, written to
// `<state>/browser/sound/` and loaded when Chrome starts. It does one
// thing: on the station's word it captures one pane's tab, picture and
// sound, and sends them as one stream (WebRTC) to the deck that asked.

/// The extension's name to Chrome, which follows from the key below.
const SOUND_ID: &str = "hmndfcincgjhfghdjjgaaimmhnakimfp";
/// How long each picture is held before it is sent, in ms: what Chrome
/// captures of a tab's sound comes that much after its picture (measured
/// on Linux and on a Mac, and seen to close the gap in Chrome and Safari).
const SOUND_HOLD_MS: u32 = 140;
const SOUND_MANIFEST: &str = r#"{
  "manifest_version": 3,
  "name": "spandeck: sound for browser panes",
  "version": "1",
  "description": "Sends one pane's picture and sound to the deck that shows it. Part of spandeck.",
  "key": "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAj0TL/g/ObLQjtm86+57R8AmCbCCs1nvDvqErJE0Fuq5nQl3gwPpk+Mn1mILsz8KTBb0KspgwQQIaaI8yWy8RyqMKXLkaJLsdtyL3mmZ03ULLne6ZSfjxiwSpDUt3tMVouABFx1V67/tgibDb5VTUQfu8oJD65ANqZV4JaWEd43dpL87lYtpe/HeCLxXxpKouE8oM04J0CJoKNwX/D23xLTjgey+xhmQbKW4l7kmr1TdEhruwWdUa3Wnre+BTo/QCCkl2JUegssLIZM8Rd13PQ6r4BJWcR+n04IPO/kSH2zthE2c2HlSBharNF4lieQ1WQxLc4axutmR9DJC0TDRDkwIDAQAB",
  "permissions": ["tabCapture", "tabs", "debugger"],
  "background": {"service_worker": "sw.js"}
}
"#;
const SOUND_SW: &str = include_str!("browser_sound_sw.js");
const SOUND_PAGE: &str = "<!doctype html><meta charset=\"utf-8\"><title>spandeck sound</title><script src=\"send.js\"></script>\n";
const SOUND_SEND: &str = include_str!("browser_sound_send.js");

/// How long a call to Chrome is given.
const CALL: Duration = Duration::from_secs(15);
/// The service ends this long after its last page was closed.
const IDLE: Duration = Duration::from_secs(20);
/// The longest a `browser.frame` waits for something new.
const MAX_WAIT_MS: u64 = 2_000;

// ------------------------------------------------------------- the station

/// Where a pane's page was (the pane's program keeps it): gone with the pane.
pub fn forget(paths: &Paths, pane: &str) {
    let _ = std::fs::remove_file(paths.state_dir.join("browser").join("pages").join(pane));
}

/// Where the service listens: the station's own socket's name with `-web`
/// after it (as the pane host's has `-host`).
pub fn socket(paths: &Paths) -> PathBuf {
    let mut name = paths.socket().into_os_string();
    name.push("-web");
    PathBuf::from(name)
}

/// A browser being fetched for this station on the word of its setting in
/// the deck: how far it is, and why the last one failed.
static FETCHING: Mutex<Option<String>> = Mutex::new(None);
static FETCH_FAILED: Mutex<Option<String>> = Mutex::new(None);

/// A pane's program: what is run, its arguments and what is added to its environment.
type Program = (String, Vec<String>, Vec<(String, String)>);

impl Daemon {
    pub fn browser_can(&self) -> bool {
        sys::PIPED_CHILD
    }

    fn browser_dir(&self) -> PathBuf {
        self.paths.state_dir.join("browser")
    }

    /// One request of this station's to its browser service, which may not
    /// be running.
    async fn browser_tell(&self, req: Value) -> Option<Value> {
        let stream = sys::local::connect_async(&socket(&self.paths)).await.ok()?;
        let (r, mut w) = tokio::io::split(stream);
        let mut line = serde_json::to_vec(&req).ok()?;
        line.push(b'\n');
        let asked = async {
            w.write_all(&line).await?;
            let mut answer = String::new();
            BufReader::new(r).read_line(&mut answer).await?;
            Ok::<_, std::io::Error>(answer)
        };
        let answer = tokio::time::timeout(CALL, asked).await.ok()?.ok()?;
        serde_json::from_str(&answer).ok()
    }

    /// The station's browser, for its owner: which browsers the machine
    /// has, which one its panes are made of and why, and how its sandbox
    /// stands.
    pub(crate) async fn browser_setup(&self) -> Result<Value> {
        let dir = self.browser_dir();
        let found = installed_browsers(&self.home);
        let own = own_chrome(&dir);
        let choice = chosen(&dir);
        let named = self.cfg.browser.as_ref().map(PathBuf::from);
        let using = choice
            .clone()
            .or_else(|| named.clone().filter(|p| p.is_file()))
            .or_else(|| found.first().map(|(_, p)| p.clone()))
            .or_else(|| own.clone());
        let off = !self.cfg.browser_sandbox || dir.join("no-sandbox").exists();
        let tried = std::fs::read_to_string(dir.join("sandbox-state")).unwrap_or_default();
        let running = self.browser_tell(json!({"do": "status"})).await;
        Ok(json!({
            "can": self.browser_can(),
            "found": found.iter().map(|(name, p)| json!({"name": name, "path": p})).collect::<Vec<_>>(),
            "own": own,
            "choice": choice,
            "named": named,
            "using": using,
            "can_download": platform().is_some(),
            "fetching": FETCHING.lock().unwrap().clone(),
            "sandbox_off": off,
            "sandbox_off_in_config": !self.cfg.browser_sandbox,
            // What the last try showed: "on", "off", "refused", or nothing yet.
            "sandbox": tried.trim(),
            "sandbox_cmd": using.as_ref().and_then(|p| sandbox_cmd(p, &dir)),
            "running": running.as_ref().is_some_and(|r| r["running"] == true),
            "pages": running.as_ref().and_then(|r| r["pages"].as_u64()).unwrap_or(0),
        }))
    }

    /// The owner's choices for this station's browser.
    pub(crate) async fn browser_setup_set(&self, params: &Value) -> Result<Value> {
        let dir = self.browser_dir();
        std::fs::create_dir_all(&dir)?;
        let _ = sys::private_dir(&dir);
        if let Some(which) = params.get("browser").and_then(Value::as_str) {
            if which.is_empty() || which == "auto" {
                let _ = std::fs::remove_file(dir.join("choice"));
            } else {
                // One of those this station lists, and no other program.
                let known = installed_browsers(&self.home)
                    .into_iter()
                    .map(|(_, p)| p)
                    .chain(own_chrome(&dir))
                    .any(|p| p == Path::new(which));
                if !known {
                    return Err(invalid(
                        "that is not one of the browsers this station lists",
                    ));
                }
                std::fs::write(dir.join("choice"), which)?;
            }
        }
        if let Some(on) = params.get("sandbox").and_then(Value::as_bool) {
            if on {
                let _ = std::fs::remove_file(dir.join("no-sandbox"));
            } else {
                std::fs::write(
                    dir.join("no-sandbox"),
                    "the owner's choice, made in the deck\n",
                )?;
            }
            let _ = std::fs::remove_file(dir.join("sandbox-state"));
        }
        if params.get("download") == Some(&json!(true)) {
            if platform().is_none() {
                return Err(invalid(
                    "there is no browser to download for this kind of machine",
                ));
            }
            let mut fetching = FETCHING.lock().unwrap();
            if fetching.is_none() {
                *fetching = Some("Asking where a browser is to be had…".to_string());
                let dir = dir.clone();
                tokio::spawn(async move {
                    let tell = Arc::new(|words: String| *FETCHING.lock().unwrap() = Some(words));
                    let done = fetch_chrome(&dir, tell).await;
                    *FETCHING.lock().unwrap() = None;
                    *FETCH_FAILED.lock().unwrap() = done.err();
                });
            }
        }
        // Used from now: the browser that runs is ended, and every pane
        // opens its page again in the one chosen.
        if params.get("apply") == Some(&json!(true)) {
            let _ = self.browser_tell(json!({"do": "apply"})).await;
        }
        let mut view = self.browser_setup().await?;
        view["fetch_failed"] = json!(FETCH_FAILED.lock().unwrap().clone());
        Ok(view)
    }

    /// The program of a browser pane, and what it is told.
    pub(crate) fn browser_spawn(&self, url: Option<&str>) -> Result<Program> {
        if !self.browser_can() {
            return Err(invalid(format!(
                "A browser pane is not built for this system yet, so {} cannot have one",
                self.station
            )));
        }
        let downloads = Some(self.home.join("Downloads"))
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| self.home.clone());
        let mut env = vec![
            (
                ENV_SOCK.to_string(),
                socket(&self.paths).display().to_string(),
            ),
            (
                ENV_DIR.to_string(),
                self.paths.state_dir.join("browser").display().to_string(),
            ),
            (ENV_DOWNLOADS.to_string(), downloads.display().to_string()),
        ];
        if let Some(url) = url.map(str::trim).filter(|u| !u.is_empty()) {
            env.push((ENV_URL.to_string(), url.to_string()));
        }
        if let Ok(index) = std::env::var(ENV_INDEX) {
            env.push((ENV_INDEX.to_string(), index));
        }
        if let Some(chrome) = &self.cfg.browser {
            env.push((ENV_CHROME.to_string(), chrome.clone()));
        }
        if !self.cfg.browser_sandbox {
            env.push((ENV_NO_SANDBOX.to_string(), "1".to_string()));
        }
        Ok((
            self.exe.display().to_string(),
            vec![HOST_ARG.to_string()],
            env,
        ))
    }

    /// The owner's `browser.frame` and `browser.do`, asked of the service.
    /// What is wrong with the browser itself is an answer (`error`), which
    /// the deck shows in the pane; only a request that makes no sense is
    /// refused.
    pub async fn browser_call(&self, act: Option<&str>, params: &Value) -> Result<Value> {
        let id = params
            .get("pane")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("missing parameter: pane"))?;
        let pane = self.pane(id)?;
        let meta = pane.meta();
        if !meta.browser {
            return Err(invalid(format!("{} is not a browser pane", meta.name)));
        }
        if meta.exit.is_some() {
            return Ok(
                json!({"error": "This browser pane has ended. Restart it to use it again.", "ended": true}),
            );
        }
        // A file for the page, from the owner's device: written here, in the
        // pane's own folder, and only a file written so is given to a page.
        let drops = self.paths.drops_dir().join(&pane.id);
        if act == Some("upload") {
            use base64::Engine;
            let name = params.get("name").and_then(Value::as_str).unwrap_or("file");
            let data = base64::engine::general_purpose::STANDARD
                .decode(
                    params
                        .get("data_b64")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )
                .map_err(|_| invalid("data_b64 is not base64"))?;
            if data.len() > 64 << 20 {
                return Err(invalid("file is larger than 64 MB"));
            }
            // Under its own name, which the page is told, in a folder of
            // its own; nothing of a path is kept of the name.
            let name: String = name
                .chars()
                .map(|c| {
                    if c.is_control() || matches!(c, '/' | '\\' | ':') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let name = name.trim_start_matches('.').trim();
            let dir = drops.join(crate::paths::now_ms().to_string());
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(if name.is_empty() { "file" } else { name });
            std::fs::write(&path, &data)?;
            return Ok(json!({"ok": true, "path": path}));
        }
        if act == Some("files") {
            let all_ours = params["paths"].as_array().is_some_and(|ps| {
                ps.iter().all(|p| {
                    p.as_str().is_some_and(|p| {
                        let p = Path::new(p);
                        p.parent().and_then(Path::parent) == Some(drops.as_path())
                            && !p
                                .components()
                                .any(|c| matches!(c, std::path::Component::ParentDir))
                            && p.is_file()
                    })
                })
            });
            if !all_ours {
                return Err(invalid("a page is given only files sent to this pane"));
            }
        }
        let mut req = params.clone();
        req["pane"] = json!(pane.id);
        req["do"] = json!(act.unwrap_or("frame"));
        let wait = params
            .get("wait_ms")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(MAX_WAIT_MS);
        let starting = || json!({"error": "The browser is starting.", "starting": true});
        let Ok(stream) = sys::local::connect_async(&socket(&self.paths)).await else {
            return Ok(starting());
        };
        let (r, mut w) = tokio::io::split(stream);
        let mut line = serde_json::to_vec(&req).unwrap_or_default();
        line.push(b'\n');
        let asked = async {
            w.write_all(&line).await?;
            let mut answer = String::new();
            BufReader::new(r).read_line(&mut answer).await?;
            Ok::<_, std::io::Error>(answer)
        };
        match tokio::time::timeout(CALL + Duration::from_millis(wait), asked).await {
            Ok(Ok(answer)) if !answer.trim().is_empty() => serde_json::from_str(&answer)
                .map_err(|_| invalid("the browser gave an answer that cannot be read")),
            Ok(_) => Ok(starting()),
            Err(_) => Ok(json!({"error": "The browser did not answer."})),
        }
    }
}

// ------------------------------------------------------- finding a Chrome

/// The browsers this machine has that a pane can be made of: a Chrome, a
/// Chromium or a browser made from one, where the system or the owner
/// installed it. (One that a tool fetched for itself, as Playwright does,
/// is that tool's: it is not looked for.)
pub fn installed_browsers(home: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = vec![];
    let mut add = |name: &str, p: PathBuf| {
        let real = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        if !found
            .iter()
            .any(|(_, q)| std::fs::canonicalize(q).unwrap_or_else(|_| q.clone()) == real)
        {
            found.push((name.to_string(), p));
        }
    };
    let names = [
        ("google-chrome", "Google Chrome"),
        ("google-chrome-stable", "Google Chrome"),
        ("chromium", "Chromium"),
        ("chromium-browser", "Chromium"),
        ("chrome", "Chrome"),
        ("microsoft-edge", "Microsoft Edge"),
        ("brave-browser", "Brave"),
    ];
    let path = std::env::var_os("PATH").unwrap_or_default();
    for (program, name) in names {
        for dir in std::env::split_paths(&path) {
            let p = dir.join(program);
            if sys::is_executable(&p) {
                add(name, p);
                break;
            }
        }
    }
    let apps = [
        (
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Google Chrome",
        ),
        ("Chromium.app/Contents/MacOS/Chromium", "Chromium"),
        (
            "Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "Microsoft Edge",
        ),
        ("Brave Browser.app/Contents/MacOS/Brave Browser", "Brave"),
    ];
    for (app, name) in apps {
        for base in [PathBuf::from("/Applications"), home.join("Applications")] {
            let p = base.join(app);
            if p.is_file() {
                add(name, p);
                break;
            }
        }
    }
    found
}

/// The browser the owner chose for this station in the deck, if it is
/// still there (`<dir>/choice`).
fn chosen(own: &Path) -> Option<PathBuf> {
    let named = std::fs::read_to_string(own.join("choice")).ok()?;
    Some(PathBuf::from(named.trim())).filter(|p| p.is_file())
}

/// The browser a pane of this station is made of: the one the owner chose
/// in the deck, the one named in config.toml, the first the machine has
/// installed, the one this station fetched for itself.
pub fn find_chrome(home: &Path, own: &Path) -> Option<PathBuf> {
    if let Some(p) = chosen(own) {
        return Some(p);
    }
    if let Some(named) = std::env::var_os(ENV_CHROME).filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(named)).filter(|p| p.is_file());
    }
    installed_browsers(home)
        .into_iter()
        .next()
        .map(|(_, p)| p)
        .or_else(|| own_chrome(own))
}

/// What an administrator runs, once, for a browser to have its sandbox on a
/// Linux that keeps it from programs it has no AppArmor profile for (Ubuntu
/// since 23.10): a profile that names the program and allows it the one
/// thing, as the system's own profile for Google Chrome does. None on a
/// system that has no such rule.
fn sandbox_cmd(chrome: &Path, own: &Path) -> Option<String> {
    let rule =
        std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns").ok()?;
    if rule.trim() != "1" || !Path::new("/etc/apparmor.d").is_dir() {
        return None;
    }
    // Its own download is named by its build: every build of it, then.
    let at = match chrome.strip_prefix(own.join("chrome")) {
        Ok(_) => format!("{}/chrome/**/chrome", own.display()),
        Err(_) => std::fs::canonicalize(chrome).ok()?.display().to_string(),
    };
    if at.contains(['"', '\'', '\\', '\n']) {
        return None;
    }
    Some(format!(
        "printf 'abi <abi/4.0>,\\ninclude <tunables/global>\\nprofile spandeck-browser \"%s\" flags=(unconfined) {{\\n  userns,\\n}}\\n' '{at}' | sudo tee /etc/apparmor.d/spandeck-browser >/dev/null && sudo apparmor_parser -r /etc/apparmor.d/spandeck-browser"
    ))
}

const NO_CHROME: &str = "This station has no Chrome or Chromium. spandeck can download one for it: Chrome for Testing, from Google, about 200 MB, into spandeck's own folder on the station. Nothing else on the machine is changed.";
const NO_CHROME_HERE: &str = "This station has no Chrome or Chromium, and there is none spandeck can download for this kind of machine. Install one there (Google Chrome, Chromium, Edge or Brave), or name one with `browser = \"/path/to/chrome\"` in spandeck's config.toml and restart the station. Then press Try again.";

/// Which of Chrome for Testing's builds is this machine's.
fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("macos", "aarch64") => Some("mac-arm64"),
        ("macos", "x86_64") => Some("mac-x64"),
        _ => None,
    }
}

/// The browser this station fetched for itself, if it is still there:
/// `<dir>/chrome/path` names its program.
fn own_chrome(dir: &Path) -> Option<PathBuf> {
    let named = std::fs::read_to_string(dir.join("chrome/path")).ok()?;
    Some(dir.join("chrome").join(named.trim())).filter(|p| sys::is_executable(p))
}

/// Unpack a zip into `to`, which is made. Only what is inside `to` is
/// written: a name or a link that leads out of it is refused.
fn unzip(zip: &Path, to: &Path) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom};
    let bad = |why: &str| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("not a zip spandeck can unpack: {why}"),
        )
    };
    let u16at = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let u32at =
        |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as u64;
    let inside = |name: &str| {
        let p = Path::new(name);
        !name.is_empty()
            && p.components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
    };
    let mut f = std::fs::File::open(zip)?;
    let len = f.metadata()?.len();
    // The end record is in the last pages of the file.
    let tail_len = len.min(66_000);
    let mut tail = vec![0u8; tail_len as usize];
    f.seek(SeekFrom::Start(len - tail_len))?;
    f.read_exact(&mut tail)?;
    let end = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| bad("no end record"))?;
    let (count, size, at) = (
        u16at(&tail, end + 10),
        u32at(&tail, end + 12),
        u32at(&tail, end + 16),
    );
    if count == 0xffff || at == 0xffff_ffff || at + size > len {
        return Err(bad("too large"));
    }
    let mut dir = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(&mut dir)?;
    std::fs::create_dir_all(to)?;
    let mut links = vec![];
    let mut i = 0;
    for _ in 0..count {
        if i + 46 > dir.len() || dir[i..i + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err(bad("its list of files is cut short"));
        }
        let (method, sum, packed) = (
            u16at(&dir, i + 10),
            u32at(&dir, i + 16),
            u32at(&dir, i + 20),
        );
        let (n, extra, comment) = (
            u16at(&dir, i + 28),
            u16at(&dir, i + 30),
            u16at(&dir, i + 32),
        );
        let (mode, local) = (u32at(&dir, i + 38) >> 16, u32at(&dir, i + 42));
        if i + 46 + n > dir.len() {
            return Err(bad("its list of files is cut short"));
        }
        let name = String::from_utf8_lossy(&dir[i + 46..i + 46 + n]).to_string();
        i += 46 + n + extra + comment;
        let is_dir = name.ends_with('/');
        let name = name.trim_end_matches('/');
        if !inside(name) {
            return Err(bad("a name leads out of the folder"));
        }
        let path = to.join(name);
        if is_dir {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut head = [0u8; 30];
        f.seek(SeekFrom::Start(local))?;
        f.read_exact(&mut head)?;
        if head[..4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err(bad("a file is not where the list says"));
        }
        f.seek(SeekFrom::Start(
            local + 30 + (u16at(&head, 26) + u16at(&head, 28)) as u64,
        ))?;
        let data = (&mut f).take(packed);
        let mut from: Box<dyn Read + '_> = match method {
            0 => Box::new(data),
            8 => Box::new(flate2::read::DeflateDecoder::new(data)),
            _ => return Err(bad("packed in a way spandeck does not unpack")),
        };
        if mode & 0o170000 == 0o120000 {
            let mut target = String::new();
            from.take(4096).read_to_string(&mut target)?;
            links.push((path, target));
            continue;
        }
        let mut out = std::fs::File::create(&path)?;
        let mut hasher = crc32fast::Hasher::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let got = from.read(&mut buf)?;
            if got == 0 {
                break;
            }
            hasher.update(&buf[..got]);
            out.write_all(&buf[..got])?;
        }
        if u64::from(hasher.finalize()) != sum {
            return Err(bad("a file in it is damaged"));
        }
        drop(out);
        if mode & 0o111 != 0 {
            sys::set_executable(&path)?;
        }
    }
    // Links last, and only ones that stay inside (a Mac's program is a
    // folder with links between its parts).
    for (path, target) in links {
        let mut depth = path
            .strip_prefix(to)
            .map(|p| p.components().count() as i64 - 1)
            .unwrap_or(0);
        let stays = !Path::new(&target).is_absolute()
            && Path::new(&target).components().all(|c| {
                match c {
                    std::path::Component::ParentDir => depth -= 1,
                    std::path::Component::Normal(_) => depth += 1,
                    _ => {}
                }
                depth >= 0
            });
        if !stays {
            return Err(bad("a link leads out of the folder"));
        }
        sys::symlink(Path::new(&target), &path)?;
    }
    Ok(())
}

/// The program in an unpacked Chrome for Testing: `chrome`, or on a Mac the
/// one inside the app. Looked for, since its folder is named by its build.
fn chrome_in(dir: &Path) -> Option<PathBuf> {
    for top in std::fs::read_dir(dir).ok()?.flatten() {
        let top = top.path();
        let direct = top.join("chrome");
        if direct.is_file() {
            return Some(direct);
        }
        for app in std::fs::read_dir(&top).into_iter().flatten().flatten() {
            let app = app.path();
            if app.extension().is_some_and(|e| e == "app") {
                let name = app.file_stem()?.to_string_lossy().to_string();
                let program = app.join("Contents/MacOS").join(name);
                if program.is_file() {
                    return Some(program);
                }
            }
        }
    }
    None
}

/// Fetch a browser for this station, into its own folder: Chrome for
/// Testing, the build Google names as its last good one. Asked for over
/// https, from the addresses that list gives.
pub(crate) async fn fetch_chrome(
    dir: &Path,
    tell: Arc<dyn Fn(String) + Send + Sync>,
) -> std::result::Result<(), String> {
    let say = |words: Option<String>| {
        if let Some(words) = words {
            tell(words);
        }
    };
    let platform = platform().ok_or("there is none for this kind of machine")?;
    let (index, ours) = match std::env::var(ENV_INDEX) {
        Ok(at) if !at.is_empty() => (at, true),
        _ => (INDEX.to_string(), false),
    };
    let http = crate::http::builder()
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let said = |e: reqwest::Error| {
        format!(
            "{} did not answer ({e})",
            e.url()
                .map(|u| u.host_str().unwrap_or("the server").to_string())
                .unwrap_or_else(|| "the server".to_string())
        )
    };
    let list: Value = http
        .get(&index)
        .timeout(Duration::from_secs(40))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(said)?
        .json()
        .await
        .map_err(|e| format!("the list of browsers could not be read ({e})"))?;
    let stable = &list["channels"]["Stable"];
    let version: String = stable["version"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .take(40)
        .collect();
    let url = stable["downloads"]["chrome"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|d| d["platform"] == platform)
        .and_then(|d| d["url"].as_str())
        .filter(|u| ours || u.starts_with("https://"))
        .ok_or("the list of browsers names none for this kind of machine")?
        .to_string();
    if version.is_empty() {
        return Err("the list of browsers names no version".to_string());
    }
    let home = dir.join("chrome");
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    // One fetching at a time, whoever asked for it (a pane, or the deck's
    // setting).
    let one = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(home.join("fetching"))
        .map_err(|e| e.to_string())?;
    if one.try_lock().is_err() {
        return Err("one is being downloaded already".to_string());
    }
    let zip = home.join("download.zip");
    let mut resp = http
        .get(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(said)?;
    let total = resp.content_length().unwrap_or(0);
    let mb = |n: u64| n / 1_000_000;
    {
        let mut out = std::fs::File::create(&zip).map_err(|e| e.to_string())?;
        let (mut got, mut told) = (0u64, Instant::now());
        while let Some(chunk) = resp.chunk().await.map_err(said)? {
            out.write_all(&chunk).map_err(|e| e.to_string())?;
            got += chunk.len() as u64;
            if got > (2 << 30) {
                return Err("what was sent is too large to be a browser".to_string());
            }
            if told.elapsed() > Duration::from_millis(700) {
                told = Instant::now();
                say(Some(if total > 0 {
                    format!(
                        "Downloading Chrome {version} for this station: {} of {} MB",
                        mb(got),
                        mb(total)
                    )
                } else {
                    format!(
                        "Downloading Chrome {version} for this station: {} MB",
                        mb(got)
                    )
                }));
            }
        }
    }
    say(Some(format!("Unpacking Chrome {version}…")));
    let to = home.join(&version);
    let (zip2, to2) = (zip.clone(), to.clone());
    let unpacked = tokio::task::spawn_blocking(move || {
        let _ = std::fs::remove_dir_all(&to2);
        unzip(&zip2, &to2)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r.map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&zip);
    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&to);
        return Err(e);
    }
    let program = chrome_in(&to).ok_or("what was downloaded has no Chrome in it")?;
    let named = program.strip_prefix(&home).map_err(|e| e.to_string())?;
    std::fs::write(home.join("path"), named.to_string_lossy().as_bytes())
        .map_err(|e| e.to_string())?;
    // An earlier one is not kept.
    for old in std::fs::read_dir(&home).into_iter().flatten().flatten() {
        if old.path().is_dir() && old.path() != to {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    Ok(())
}

// --------------------------------------------------------------- Chrome

/// One Chrome and the two pipes it is driven through.
struct Cdp {
    to: Mutex<std::fs::File>,
    next: AtomicU64,
    pending: Mutex<HashMap<u64, oneshot::Sender<std::result::Result<Value, String>>>>,
    child: Mutex<std::process::Child>,
    alive: AtomicBool,
    /// The last of what it wrote to its error output: why it stopped.
    said: Arc<Mutex<String>>,
}

impl Cdp {
    /// Send, and do not wait for the answer.
    fn send(&self, session: Option<&str>, method: &str, params: Value) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut msg = json!({"id": id, "method": method, "params": params});
        if let Some(s) = session {
            msg["sessionId"] = json!(s);
        }
        let mut bytes = serde_json::to_vec(&msg).unwrap_or_default();
        bytes.push(0);
        if self.to.lock().unwrap().write_all(&bytes).is_err() {
            self.alive.store(false, Ordering::Relaxed);
        }
        id
    }

    async fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> std::result::Result<Value, String> {
        let (tx, rx) = oneshot::channel();
        // Registered before it is sent: the answer can come at once.
        let id = {
            let mut pending = self.pending.lock().unwrap();
            let id = self.send(session, method, params);
            pending.insert(id, tx);
            id
        };
        match tokio::time::timeout(CALL, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err("the browser stopped".into()),
            Err(_) => {
                self.pending.lock().unwrap().remove(&id);
                Err(format!("the browser did not answer ({method})"))
            }
        }
    }
}

impl Drop for Cdp {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn start_chrome(
    chrome: &Path,
    profile: &Path,
    sandbox: bool,
    events: mpsc::UnboundedSender<Value>,
) -> std::io::Result<Arc<Cdp>> {
    std::fs::create_dir_all(profile)?;
    let mut cmd = std::process::Command::new(chrome);
    cmd.arg("--headless=new")
        .arg("--remote-debugging-pipe")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-timer-throttling",
            "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding",
            "--disable-features=Translate",
            // No question from the system's own key store, on a machine
            // nobody may be sitting at.
            // A person uses this browser, through the deck: it is not a
            // test being run, and does not tell sites that it is one (some
            // refuse a sign-in to a browser that says so).
            "--disable-blink-features=AutomationControlled",
            // spandeck's own extension, for a pane's sound: loaded over
            // the pipe (which only this service holds), and let to capture
            // a tab on the station's word, with nobody to click a button.
            "--enable-unsafe-extension-debugging",
            "--password-store=basic",
            "--use-mock-keychain",
            "--window-size=1280,800",
            "about:blank",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    cmd.arg(format!("--allowlisted-extension-id={SOUND_ID}"));
    // The owner's choice alone (`browser_sandbox = false`, or the pane's
    // own question answered).
    if !sandbox {
        cmd.arg("--no-sandbox");
    }
    // Nothing of the pane's own is the browser's to have.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("SPANDECK_") {
            cmd.env_remove(name);
        }
    }
    let (mut child, to, mut from) = sys::spawn_piped(&mut cmd)?;
    let said = Arc::new(Mutex::new(String::new()));
    if let Some(mut err) = child.stderr.take() {
        let said = said.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                // What it says first is why it did not start: kept, and
                // nothing after it.
                let mut s = said.lock().unwrap();
                if s.len() < 4096 {
                    s.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
            }
        });
    }
    let cdp = Arc::new(Cdp {
        to: Mutex::new(to),
        next: AtomicU64::new(1),
        pending: Mutex::new(HashMap::new()),
        child: Mutex::new(child),
        alive: AtomicBool::new(true),
        said,
    });
    let reader = Arc::downgrade(&cdp);
    std::thread::spawn(move || {
        let (mut buf, mut chunk) = (Vec::new(), vec![0u8; 1 << 16]);
        loop {
            let n = match from.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            buf.extend_from_slice(&chunk[..n]);
            while let Some(end) = buf.iter().position(|b| *b == 0) {
                let msg: Vec<u8> = buf.drain(..=end).collect();
                let Ok(msg) = serde_json::from_slice::<Value>(&msg[..msg.len() - 1]) else {
                    continue;
                };
                let Some(cdp) = reader.upgrade() else { return };
                match msg.get("id").and_then(Value::as_u64) {
                    Some(id) => {
                        if let Some(tx) = cdp.pending.lock().unwrap().remove(&id) {
                            let _ = tx.send(match msg.get("error") {
                                Some(e) => Err(e["message"].as_str().unwrap_or("refused").into()),
                                None => Ok(msg["result"].clone()),
                            });
                        }
                    }
                    None => {
                        let _ = events.send(msg);
                    }
                }
            }
        }
        if let Some(cdp) = reader.upgrade() {
            cdp.alive.store(false, Ordering::Relaxed);
            cdp.pending.lock().unwrap().clear();
        }
        let _ = events.send(json!({"method": "spandeck.gone"}));
    });
    Ok(cdp)
}

// ------------------------------------------------------------ the service

/// One pane's page.
#[derive(Default)]
struct Tab {
    // A sign-in tab has a fresh, off-the-record Chrome context.
    private: bool,
    ready: bool,
    context: Option<String>,
    // One pending selection per tab. Chrome keeps the actual DOM references.
    cut: Option<(String, String)>,
    target: String,
    session: String,
    main_frame: String,
    /// Raised by every change the deck would show.
    rev: u64,
    /// The picture last sent by Chrome, as it sent it (base64 JPEG).
    frame: Option<Arc<str>>,
    seq: u64,
    /// The picture's own number, said back to Chrome when the deck has
    /// taken it: Chrome sends the next one only then, so a page nobody is
    /// looking at costs nothing.
    unacked: Option<i64>,
    width: u32,
    height: u32,
    scale: f64,
    mobile: bool,
    url: String,
    title: String,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    dialog: Option<Value>,
    error: Option<String>,
    /// What the owner can be offered for that error (`FIX_*`).
    fix: Option<&'static str>,
    fix_cmd: Option<String>,
    note: Option<(u64, String)>,
    /// The page asks for a file (it opened the chooser): which box, and
    /// whether it takes several.
    chooser: Option<(u64, i64, bool)>,
    /// A file the page saved: its name, and where it is on this station.
    saved: Option<(u64, String, String)>,
    /// When its title and its history were last asked for.
    looked: Option<Instant>,
    /// A look that was put off is owed: a title can change with nothing drawn after it.
    look_owed: bool,
    /// How many of the pane's programs hold it (one, but for a moment two
    /// when one takes another's place).
    holds: u32,
    /// The page that sends this pane's picture and sound to a deck, while
    /// one listens: its target and its session.
    sound: Option<(String, String)>,
}

impl Tab {
    fn state(&self) -> Value {
        json!({
            "rev": self.rev, "seq": self.seq, "width": self.width, "height": self.height,
            "private": self.context.is_some() && self.ready,
            "url": if self.private { self.url.split(['?', '#']).next().unwrap_or("") } else { &self.url },
            "title": self.title, "loading": self.loading,
            "can_back": self.can_back, "can_forward": self.can_forward,
            "dialog": self.dialog, "error": self.error, "fix": self.fix, "fix_cmd": self.fix_cmd,
            "note": self.note.as_ref().map(|(id, text)| json!({"id": id, "text": text})),
            "chooser": self.chooser.map(|(id, _, multiple)| json!({"id": id, "multiple": multiple})),
            "saved": self.saved.as_ref().map(|(id, name, path)| json!({"id": id, "name": name, "path": path})),
            "sounding": self.sound.is_some(),
        })
    }
}

struct Service {
    home: PathBuf,
    dir: PathBuf,
    downloads: PathBuf,
    tabs: Mutex<HashMap<String, Tab>>,
    cdp: Mutex<Option<Arc<Cdp>>>,
    /// Why there is no Chrome, when there is none.
    why: Mutex<Option<String>>,
    /// What the owner can be offered for it.
    fix: Mutex<Option<&'static str>>,
    /// What an administrator can run for the browser to have its sandbox.
    fix_cmd: Mutex<Option<String>>,
    /// A browser is being fetched for this station: how far it is, in words.
    setup: Mutex<Option<String>>,
    agent: Mutex<String>,
    events: mpsc::UnboundedSender<Value>,
    changed: watch::Sender<u64>,
    downloads_named: Mutex<HashMap<String, (String, Option<String>)>>,
    /// A page a page opened (a link in a new tab), and the pane whose page
    /// opened it: it is shown in that pane's page, which is the only one.
    popups: Mutex<HashMap<String, String>>,
    last_gone: Mutex<Instant>,
    starting: tokio::sync::Mutex<()>,
    /// This Chrome took the extension that sends a pane's sound.
    sound: AtomicBool,
}

type Svc = Arc<Service>;

impl Service {
    fn bump(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    fn with<T>(&self, pane: &str, f: impl FnOnce(&mut Tab) -> T) -> Option<T> {
        let out = self.tabs.lock().unwrap().get_mut(pane).map(|t| {
            let out = f(t);
            t.rev += 1;
            out
        });
        self.bump();
        out
    }

    fn pane_of(&self, session: &str) -> Option<String> {
        self.tabs
            .lock()
            .unwrap()
            .iter()
            .find(|(_, t)| t.session == session)
            .map(|(p, _)| p.clone())
    }

    fn pane_of_target(&self, target: &str) -> Option<String> {
        self.tabs
            .lock()
            .unwrap()
            .iter()
            .find(|(_, t)| t.target == target)
            .map(|(p, _)| p.clone())
    }

    fn session(&self, pane: &str) -> Option<String> {
        self.tabs
            .lock()
            .unwrap()
            .get(pane)
            .map(|t| t.session.clone())
            .filter(|s| !s.is_empty())
    }

    fn chrome(&self) -> Option<Arc<Cdp>> {
        self.cdp
            .lock()
            .unwrap()
            .clone()
            .filter(|c| c.alive.load(Ordering::Relaxed))
    }

    /// The Chrome, started if it is not running.
    async fn ensure(self: &Svc) -> std::result::Result<Arc<Cdp>, String> {
        let _one = self.starting.lock().await;
        if let Some(cdp) = self.chrome() {
            return Ok(cdp);
        }
        // No browser runs, so nothing is lost by it: a service that is not
        // the spandeck on disk any more ends here, and the panes start the
        // new one. (With a browser running it goes on until that ends, and
        // the pages stay as they are across an upgrade.)
        if replaced() && self.setup.lock().unwrap().is_none() {
            std::process::exit(0);
        }
        let fail_with = |why: String, fix: Option<&'static str>| {
            *self.why.lock().unwrap() = Some(why.clone());
            *self.fix.lock().unwrap() = fix;
            why
        };
        let fail = |why: String| fail_with(why, None);
        if let Some(words) = self.setup.lock().unwrap().clone() {
            return Err(words);
        }
        let chrome = find_chrome(&self.home, &self.dir).ok_or_else(|| match platform() {
            Some(_) => fail_with(NO_CHROME.to_string(), Some(FIX_INSTALL)),
            None => fail(NO_CHROME_HERE.to_string()),
        })?;
        let sandbox =
            std::env::var_os(ENV_NO_SANDBOX).is_none() && !self.dir.join("no-sandbox").exists();
        let cdp = start_chrome(
            &chrome,
            &self.dir.join("profile"),
            sandbox,
            self.events.clone(),
        )
        .map_err(|e| fail(format!("{} could not be started: {e}", chrome.display())))?;
        let version = match cdp.call(None, "Browser.getVersion", json!({})).await {
            Ok(v) => v,
            Err(e) => {
                // Why it ended is what it said, which may be read a moment
                // after it is known to have ended.
                for _ in 0..20 {
                    if !cdp.said.lock().unwrap().trim().is_empty() {
                        tokio::time::sleep(Duration::from_millis(60)).await;
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                let said = cdp.said.lock().unwrap().trim().to_string();
                if said.contains("No usable sandbox") {
                    let _ = std::fs::write(self.dir.join("sandbox-state"), "refused");
                    *self.fix_cmd.lock().unwrap() = sandbox_cmd(&chrome, &self.dir);
                    return Err(fail_with(
                        "Chrome's safety barrier (its sandbox) cannot be turned on for this copy of Chrome: this system allows it only to a browser an administrator has set up. You can run it without. That is fine for pages you trust; a harmful page could then reach the files and programs of this station.".to_string(),
                        Some(FIX_SANDBOX),
                    ));
                }
                let last: Vec<&str> = said
                    .lines()
                    .filter(|l| !l.starts_with('#'))
                    .take(3)
                    .collect();
                return Err(fail(format!(
                    "{} did not start as a browser spandeck can show ({e}).{}",
                    chrome.display(),
                    if last.is_empty() {
                        String::new()
                    } else {
                        format!(" It said: {}", last.join(" "))
                    }
                )));
            }
        };
        // A site is told it is a Chrome, which it is; "HeadlessChrome" is
        // turned away by some.
        *self.agent.lock().unwrap() = version["userAgent"]
            .as_str()
            .unwrap_or_default()
            .replace("HeadlessChrome", "Chrome");
        self.sound
            .store(self.load_sound(&cdp).await, Ordering::Relaxed);
        let _ = cdp
            .call(None, "Target.setDiscoverTargets", json!({"discover": true}))
            .await;
        let _ = cdp
            .call(
                None,
                "Browser.setDownloadBehavior",
                json!({"behavior": "allowAndName", "downloadPath": self.downloads, "eventsEnabled": true}),
            )
            .await;
        // The page Chrome opens by itself is nobody's.
        if let Ok(all) = cdp.call(None, "Target.getTargets", json!({})).await {
            for t in all["targetInfos"].as_array().into_iter().flatten() {
                if t["type"] == "page" {
                    cdp.send(
                        None,
                        "Target.closeTarget",
                        json!({"targetId": t["targetId"]}),
                    );
                }
            }
        }
        *self.why.lock().unwrap() = None;
        *self.fix.lock().unwrap() = None;
        *self.fix_cmd.lock().unwrap() = None;
        let _ = std::fs::write(
            self.dir.join("sandbox-state"),
            if sandbox { "on" } else { "off" },
        );
        *self.cdp.lock().unwrap() = Some(cdp.clone());
        Ok(cdp)
    }

    /// The extension that sends a pane's sound, written out and given to
    /// this Chrome. A Chrome that does not take it shows pictures as before.
    async fn load_sound(&self, cdp: &Cdp) -> bool {
        let dir = self.dir.join("sound");
        let wrote = std::fs::create_dir_all(&dir).is_ok()
            && [
                ("manifest.json", SOUND_MANIFEST),
                ("sw.js", SOUND_SW),
                ("send.html", SOUND_PAGE),
                ("send.js", SOUND_SEND),
            ]
            .iter()
            .all(|(name, text)| std::fs::write(dir.join(name), text).is_ok());
        wrote
            && cdp
                .call(None, "Extensions.loadUnpacked", json!({"path": dir}))
                .await
                .is_ok_and(|v| v["id"] == SOUND_ID)
    }

    /// Nobody listens to `pane` any more: its sending page is closed.
    fn quiet(&self, pane: &str) {
        let was = self.with(pane, |t| t.sound.take()).flatten();
        if let (Some((target, _)), Some(cdp)) = (was, self.chrome()) {
            cdp.send(None, "Target.closeTarget", json!({"targetId": target}));
        }
    }

    /// A deck asks for `pane` with its sound: `offer` is its half of the
    /// connection, and what comes back is the station's.
    async fn sound(self: &Svc, pane: &str, offer: &str) -> std::result::Result<String, String> {
        let cdp = self.chrome().ok_or("The browser is not running.")?;
        if !self.sound.load(Ordering::Relaxed) {
            return Err("This station's browser cannot send sound: it did not take spandeck's own extension for it.".into());
        }
        self.quiet(pane);
        let (target, width, height, scale) = self
            .with(pane, |t| (t.target.clone(), t.width, t.height, t.scale))
            .filter(|t| !t.0.is_empty())
            .ok_or("The page is not open.")?;
        // As many dots as the pane has, to about those of a 1080p picture:
        // each is made thirty times a second.
        let dots = f64::from(width.max(1)) * f64::from(height.max(1));
        let k = scale.clamp(1.0, 2.0).min((2.2e6 / dots).sqrt()).max(0.25);
        let even = |n: u32| ((f64::from(n) * k / 2.0).round() as u32 * 2).max(2);
        let made = cdp
            .call(
                None,
                "Target.createTarget",
                json!({"url": format!("chrome-extension://{SOUND_ID}/send.html"), "newWindow": true, "background": true}),
            )
            .await?;
        let sender = made["targetId"].as_str().unwrap_or_default().to_string();
        let attached = cdp
            .call(
                None,
                "Target.attachToTarget",
                json!({"targetId": sender, "flatten": true}),
            )
            .await;
        let session = match attached {
            Ok(v) => v["sessionId"].as_str().unwrap_or_default().to_string(),
            Err(e) => {
                cdp.send(None, "Target.closeTarget", json!({"targetId": sender}));
                return Err(e);
            }
        };
        self.with(pane, |t| t.sound = Some((sender.clone(), session.clone())));
        let run = |expr: String| {
            let (cdp, session) = (cdp.clone(), session.clone());
            async move {
                let v = cdp
                    .call(
                        Some(&session),
                        "Runtime.evaluate",
                        json!({"expression": expr, "awaitPromise": true, "returnByValue": true}),
                    )
                    .await?;
                match v.get("exceptionDetails") {
                    Some(e) => Err(e["exception"]["description"]
                        .as_str()
                        .or(e["text"].as_str())
                        .unwrap_or("it failed")
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_string()),
                    None => Ok(v["result"]["value"].clone()),
                }
            }
        };
        let got = async {
            // Its page is there a moment after it is made.
            for _ in 0..40 {
                if run("typeof spandeckStart".into()).await? == "function" {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            run(format!(
                "spandeckStart({}, {}, {}, {SOUND_HOLD_MS})",
                json!(target),
                even(width),
                even(height)
            ))
            .await?;
            // Chrome captures a picture when the page changes, and of a page
            // that is still it has none to send. Asked for a picture of one
            // dot of it, it draws the page again, which is a change.
            if let Some(pane_session) = self.session(pane) {
                let _ = cdp
                    .call(
                        Some(&pane_session),
                        "Page.captureScreenshot",
                        json!({"format": "jpeg", "quality": 1, "clip": {"x": 0, "y": 0, "width": 1, "height": 1, "scale": 1}}),
                    )
                    .await;
            }
            let answer = run(format!("spandeckAnswer({})", json!(offer))).await?;
            answer
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "no answer".to_string())
        }
        .await;
        match got {
            Ok(answer) => Ok(reachable(&answer, &own_addresses())),
            Err(e) => {
                self.quiet(pane);
                Err(format!("The page's sound could not be captured ({e})."))
            }
        }
    }

    /// A page for `pane`, at `url`. What goes wrong is said in the pane.
    async fn open(self: &Svc, pane: &str, url: Option<String>) {
        let made = async {
            let cdp = self.ensure().await?;
            let mut options = json!({"url": "about:blank", "newWindow": true});
            if self
                .tabs
                .lock()
                .unwrap()
                .get(pane)
                .is_some_and(|t| t.private)
            {
                if let Some(Some(old)) = self.with(pane, |t| {
                    t.ready = false;
                    t.context.take()
                }) {
                    cdp.send(
                        None,
                        "Target.disposeBrowserContext",
                        json!({"browserContextId":old}),
                    );
                }
                let created = cdp
                    .call(
                        None,
                        "Target.createBrowserContext",
                        json!({"disposeOnDetach":true}),
                    )
                    .await?;
                let id = created["browserContextId"]
                    .as_str()
                    .ok_or("No private browser context")?;
                if self
                    .with(pane, |t| t.context = Some(id.to_owned()))
                    .is_none()
                {
                    cdp.send(
                        None,
                        "Target.disposeBrowserContext",
                        json!({"browserContextId":id}),
                    );
                    return Err("Sign-in was closed".into());
                }
                options["browserContextId"] = json!(id);
            }
            let target = cdp.call(None, "Target.createTarget", options).await?["targetId"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let session = cdp
                .call(
                    None,
                    "Target.attachToTarget",
                    json!({"targetId": target, "flatten": true}),
                )
                .await?["sessionId"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            Ok::<_, String>((cdp, target, session))
        };
        let (cdp, target, session) = match made.await {
            Ok(made) => made,
            Err(why) => {
                let fix = *self.fix.lock().unwrap();
                let fetching = self.setup.lock().unwrap().is_some();
                let cmd = self.fix_cmd.lock().unwrap().clone();
                self.with(pane, |t| {
                    t.error = Some(why);
                    t.fix = if fetching { None } else { fix };
                    t.fix_cmd = cmd.filter(|_| t.fix == Some(FIX_SANDBOX));
                    // Where it was to go is where it goes once there is a browser.
                    if let Some(url) = url.filter(|u| !u.is_empty()) {
                        t.url = url;
                    }
                });
                return;
            }
        };
        let size = self.with(pane, |t| {
            t.target = target;
            t.session = session.clone();
            t.error = None;
            t.fix = None;
            t.frame = None;
            t.unacked = None;
            t.dialog = None;
            t.loading = false;
            (t.width, t.height, t.scale, t.mobile)
        });
        let Some((width, height, scale, mobile)) = size else {
            // The pane was closed meanwhile.
            return;
        };
        let s = Some(session.as_str());
        let _ = cdp.call(s, "Page.enable", json!({})).await;
        // A page that asks for a file asks the owner, in the deck.
        let _ = cdp
            .call(
                s,
                "Page.setInterceptFileChooserDialog",
                json!({"enabled": true}),
            )
            .await;
        let agent = self.agent.lock().unwrap().clone();
        if !agent.is_empty() {
            let _ = cdp
                .call(
                    s,
                    "Emulation.setUserAgentOverride",
                    json!({"userAgent": agent, "userAgentMetadata": agent_hints(&agent)}),
                )
                .await;
        }
        let _ = cdp
            .call(
                s,
                "Emulation.setDeviceMetricsOverride",
                json!({"width": width, "height": height, "deviceScaleFactor": scale, "mobile": mobile}),
            )
            .await;
        let _ = cdp
            .call(
                s,
                "Page.startScreencast",
                json!({"format": "jpeg", "quality": 72, "everyNthFrame": 1}),
            )
            .await;
        self.with(pane, |t| t.ready = true);
        if let Some(url) = url.filter(|u| !u.is_empty()) {
            self.navigate(pane, &url).await;
        }
    }

    async fn navigate(self: &Svc, pane: &str, typed: &str) {
        let (Some(cdp), Some(session)) = (self.chrome(), self.session(pane)) else {
            return;
        };
        let url = address(typed);
        self.with(pane, |t| t.loading = true);
        let went = cdp
            .call(Some(&session), "Page.navigate", json!({"url": url}))
            .await;
        if let Err(e) = went {
            self.with(pane, |t| {
                t.loading = false;
                t.note = Some((t.rev, format!("That address could not be opened: {e}")));
            });
        }
    }

    async fn history(self: &Svc, pane: &str, step: i64) {
        let (Some(cdp), Some(session)) = (self.chrome(), self.session(pane)) else {
            return;
        };
        let s = Some(session.as_str());
        let Ok(h) = cdp.call(s, "Page.getNavigationHistory", json!({})).await else {
            return;
        };
        let at = h["currentIndex"].as_i64().unwrap_or(0);
        let entries = h["entries"].as_array().cloned().unwrap_or_default();
        if step != 0 {
            if let Some(e) = usize::try_from(at + step).ok().and_then(|i| entries.get(i)) {
                let _ = cdp
                    .call(
                        s,
                        "Page.navigateToHistoryEntry",
                        json!({"entryId": e["id"]}),
                    )
                    .await;
            }
            return;
        }
        // (The empty page a pane's browser starts at is not one to go back to.)
        let first = usize::from(entries.first().is_some_and(|e| e["url"] == "about:blank"));
        let now = (at as usize > first, (at as usize) + 1 < entries.len());
        let same = self
            .tabs
            .lock()
            .unwrap()
            .get(pane)
            .is_none_or(|t| (t.can_back, t.can_forward) == now);
        if !same {
            self.with(pane, |t| (t.can_back, t.can_forward) = now);
        }
    }

    /// The page's title, and whether there is a page before it and after
    /// it: asked for when the page has changed to look at (Chrome says a
    /// new title by itself only when the page is a new one), and not more
    /// than a few times a second.
    /// Every pane that has no page tries for one again.
    async fn again(self: &Svc) {
        let panes: Vec<(String, String)> = self
            .tabs
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, t)| t.session.is_empty() || t.error.is_some())
            .map(|(p, t)| (p.clone(), t.url.clone()))
            .collect();
        for (pane, url) in panes {
            self.with(&pane, |t| {
                t.error = None;
                t.fix = None;
            });
            self.open(&pane, Some(url).filter(|u| !u.is_empty())).await;
        }
    }

    /// How far the fetching of a browser is, said in every pane that waits.
    fn say(&self, words: Option<String>) {
        *self.setup.lock().unwrap() = words.clone();
        for t in self.tabs.lock().unwrap().values_mut() {
            if t.session.is_empty() {
                t.error = words.clone().or(t.error.take());
                t.fix = None;
                t.rev += 1;
            }
        }
        self.bump();
    }

    async fn install(self: &Svc) -> std::result::Result<(), String> {
        let svc = self.clone();
        fetch_chrome(&self.dir, Arc::new(move |words| svc.say(Some(words)))).await
    }

    fn look(self: &Svc, pane: &str, now: bool) {
        let due = {
            let mut tabs = self.tabs.lock().unwrap();
            let Some(t) = tabs.get_mut(pane) else { return };
            let due = now
                || t.looked
                    .is_none_or(|at| at.elapsed() > Duration::from_millis(400));
            if due {
                t.looked = Some(Instant::now());
            } else if !t.look_owed {
                t.look_owed = true;
                let (svc, pane) = (self.clone(), pane.to_string());
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                    if let Some(t) = svc.tabs.lock().unwrap().get_mut(&pane) {
                        t.look_owed = false;
                    }
                    svc.look(&pane, true);
                });
            }
            due.then(|| t.target.clone())
        };
        let (Some(_), Some(cdp), Some(session)) = (
            due.filter(|t| !t.is_empty()),
            self.chrome(),
            self.session(pane),
        ) else {
            return;
        };
        let (svc, pane) = (self.clone(), pane.to_string());
        tokio::spawn(async move {
            // (What Chrome calls the page's title is made from its address.)
            if let Ok(got) = cdp.call(Some(&session), "Runtime.evaluate", json!({"expression": "String(document.title).slice(0, 300)", "returnByValue": true})).await {
                let title = got["result"]["value"].as_str().unwrap_or_default().to_string();
                let same = svc.tabs.lock().unwrap().get(&pane).is_none_or(|t| t.title == title);
                if !same {
                    svc.with(&pane, |t| t.title = title);
                }
            }
            svc.history(&pane, 0).await;
        });
    }

    async fn on_event(self: &Svc, ev: Value) {
        let method = ev["method"].as_str().unwrap_or_default();
        let p = &ev["params"];
        let pane = ev["sessionId"].as_str().and_then(|s| self.pane_of(s));
        match (method, pane) {
            ("Page.screencastFrame", Some(pane)) => {
                let data: Option<Arc<str>> = p["data"].as_str().map(Arc::from);
                self.with(&pane, |t| {
                    t.frame = data;
                    t.seq += 1;
                    t.unacked = p["sessionId"].as_i64();
                });
                self.look(&pane, false);
            }
            ("Page.frameNavigated", Some(pane)) if p["frame"].get("parentId").is_none() => {
                let url = format!(
                    "{}{}",
                    p["frame"]["url"].as_str().unwrap_or_default(),
                    p["frame"]["urlFragment"].as_str().unwrap_or_default()
                );
                let frame = p["frame"]["id"].as_str().unwrap_or_default().to_string();
                self.with(&pane, |t| {
                    t.url = url;
                    t.main_frame = frame;
                    // A new page did not ask the last one's question.
                    t.chooser = None;
                });
                self.look(&pane, true);
            }
            ("Page.navigatedWithinDocument", Some(pane)) => {
                let main = self.with(&pane, |t| {
                    let main = t.main_frame == p["frameId"].as_str().unwrap_or_default();
                    if main {
                        t.url = p["url"].as_str().unwrap_or_default().to_string();
                    }
                    main
                });
                if main == Some(true) {
                    self.look(&pane, true);
                }
            }
            ("Page.frameStartedLoading" | "Page.frameStoppedLoading", Some(pane)) => {
                let on = method == "Page.frameStartedLoading";
                self.with(&pane, |t| {
                    if t.main_frame.is_empty()
                        || t.main_frame == p["frameId"].as_str().unwrap_or_default()
                    {
                        t.loading = on;
                    }
                });
                if !on {
                    self.look(&pane, true);
                }
            }
            ("Page.javascriptDialogOpening", Some(pane)) => {
                // "Leave this page?" is the owner's own Back or address: yes.
                if p["type"] == "beforeunload" {
                    if let (Some(cdp), Some(s)) = (self.chrome(), self.session(&pane)) {
                        cdp.send(
                            Some(&s),
                            "Page.handleJavaScriptDialog",
                            json!({"accept": true}),
                        );
                    }
                    return;
                }
                let dialog = json!({"kind": p["type"], "message": p["message"], "default": p["defaultPrompt"]});
                self.with(&pane, |t| t.dialog = Some(dialog));
            }
            ("Page.fileChooserOpened", Some(pane)) => {
                let (node, multiple) = (
                    p["backendNodeId"].as_i64().unwrap_or(0),
                    p["mode"] == "selectMultiple",
                );
                self.with(&pane, |t| t.chooser = Some((t.rev + 1, node, multiple)));
            }
            ("Page.javascriptDialogClosed", Some(pane)) => {
                self.with(&pane, |t| t.dialog = None);
            }
            ("Inspector.targetCrashed", Some(pane)) => {
                self.with(&pane, |t| {
                    t.error =
                        Some("This page stopped working. Press Try again to open it again.".into());
                    t.session.clear();
                });
            }
            ("Target.targetCreated" | "Target.targetInfoChanged", _) => {
                let info = &p["targetInfo"];
                let id = info["targetId"].as_str().unwrap_or_default().to_string();
                if info["type"] != "page" {
                    return;
                }
                if let Some(pane) = self.pane_of_target(&id) {
                    self.look(&pane, false);
                    return;
                }
                // A page that one of ours opened: shown in the pane that
                // opened it, since a pane has one page.
                let opener = info["openerId"]
                    .as_str()
                    .and_then(|o| self.pane_of_target(o))
                    .or_else(|| self.popups.lock().unwrap().get(&id).cloned());
                let Some(opener) = opener else { return };
                let url = info["url"].as_str().unwrap_or_default();
                if url.is_empty() || url == "about:blank" {
                    self.popups.lock().unwrap().insert(id, opener);
                    return;
                }
                self.popups.lock().unwrap().remove(&id);
                if let Some(cdp) = self.chrome() {
                    cdp.send(None, "Target.closeTarget", json!({"targetId": id}));
                }
                self.navigate(&opener, url).await;
            }
            ("Target.targetDestroyed", _) => {
                let id = p["targetId"].as_str().unwrap_or_default();
                self.popups.lock().unwrap().remove(id);
                // A sending page ends by itself when its deck is gone.
                for t in self.tabs.lock().unwrap().values_mut() {
                    if t.sound.as_ref().is_some_and(|(target, _)| target == id) {
                        t.sound = None;
                        t.rev += 1;
                    }
                }
                self.bump();
            }
            ("Browser.downloadWillBegin", _) => {
                // Remembered with the pane whose page asked, when Chrome says.
                let frame = p["frameId"].as_str().unwrap_or_default();
                let pane = self
                    .tabs
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|(_, t)| !frame.is_empty() && t.main_frame == frame)
                    .map(|(p, _)| p.clone());
                self.downloads_named.lock().unwrap().insert(
                    p["guid"].as_str().unwrap_or_default().to_string(),
                    (
                        p["suggestedFilename"]
                            .as_str()
                            .unwrap_or("download")
                            .to_string(),
                        pane,
                    ),
                );
            }
            ("Browser.downloadProgress", _)
                if p["state"] == "completed" || p["state"] == "canceled" =>
            {
                let name = self
                    .downloads_named
                    .lock()
                    .unwrap()
                    .remove(p["guid"].as_str().unwrap_or_default());
                let guid = p["guid"].as_str().unwrap_or_default();
                let (Some((name, asked)), true) = (name, p["state"] == "completed") else {
                    let _ = std::fs::remove_file(self.downloads.join(guid));
                    return;
                };
                // Chrome wrote it under its own number for it: it is given
                // its name, with a number after it when the name is taken.
                let name: String = Path::new(&name)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|n| !n.is_empty() && n != "." && n != "..")
                    .unwrap_or_else(|| "download".into());
                let (stem, ext) = match name.rsplit_once('.') {
                    Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
                    _ => (name.clone(), String::new()),
                };
                let to = (0..1000)
                    .map(|n| {
                        self.downloads.join(if n == 0 {
                            name.clone()
                        } else {
                            format!("{stem} ({n}){ext}")
                        })
                    })
                    .find(|p| !p.exists());
                let Some(to) =
                    to.filter(|to| std::fs::rename(self.downloads.join(guid), to).is_ok())
                else {
                    return;
                };
                let shown = to
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or(name);
                // The pane whose page asked; when Chrome did not say, every pane.
                let panes: Vec<String> =
                    match asked.filter(|p| self.tabs.lock().unwrap().contains_key(p)) {
                        Some(pane) => vec![pane],
                        None => self.tabs.lock().unwrap().keys().cloned().collect(),
                    };
                for pane in panes {
                    self.with(&pane, |t| {
                        t.saved = Some((t.rev + 1, shown.clone(), to.display().to_string()))
                    });
                }
            }
            ("spandeck.gone", _) => {
                // (One that never started as a browser ends too: the one
                // that runs now, if one does, is not it.)
                if self.chrome().is_some() {
                    return;
                }
                *self.cdp.lock().unwrap() = None;
                *self.last_gone.lock().unwrap() = Instant::now();
                // A pane that had no page already says why it has none.
                let panes: Vec<String> = self
                    .tabs
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|(_, t)| !t.session.is_empty())
                    .map(|(p, _)| p.clone())
                    .collect();
                for pane in panes {
                    self.with(&pane, |t| {
                        t.session.clear();
                        t.target.clear();
                        t.frame = None;
                        t.unacked = None;
                        t.sound = None;
                        t.error = Some("The browser on this station stopped. Press Try again to start it again.".into());
                    });
                }
            }
            _ => {}
        }
    }

    /// One request of the station's, and its answer.
    async fn answer(self: &Svc, req: &Value) -> Value {
        let Some(pane) = req["pane"].as_str() else {
            return match req["do"].as_str() {
                // The station's own questions (its setting in the deck).
                Some("status") => json!({
                    "running": self.chrome().is_some(),
                    "pages": self.tabs.lock().unwrap().len(),
                }),
                // What the owner chose is used from now: the browser that
                // runs ends, and every pane's page is opened again.
                Some("apply") => {
                    let old = self.cdp.lock().unwrap().take();
                    if let Some(old) = old {
                        old.send(None, "Browser.close", json!({}));
                        for _ in 0..30 {
                            if !old.alive.load(Ordering::Relaxed) {
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    }
                    for t in self.tabs.lock().unwrap().values_mut() {
                        t.session.clear();
                        t.target.clear();
                        t.frame = None;
                        t.unacked = None;
                        t.sound = None;
                    }
                    let svc = self.clone();
                    tokio::spawn(async move { svc.again().await });
                    json!({"ok": true})
                }
                _ => json!({"error": "no pane"}),
            };
        };
        if !self.tabs.lock().unwrap().contains_key(pane) {
            return json!({"error": "The browser is starting.", "starting": true});
        }
        let act = req["do"].as_str().unwrap_or("frame");
        let live = (self.chrome(), self.session(pane));
        match act {
            "frame" => return self.frame(pane, req).await,
            // The pane with its sound, to the deck that asks; and no more.
            "sound" => {
                return match self
                    .sound(pane, req["offer"].as_str().unwrap_or_default())
                    .await
                {
                    Ok(answer) => json!({"ok": true, "answer": answer}),
                    Err(e) => json!({"ok": false, "error": e}),
                };
            }
            "quiet" => {
                self.quiet(pane);
                return json!({"ok": true});
            }
            // The owner's answer to "run it without its sandbox?": kept
            // for this station, until the file is removed.
            "unsandboxed" => {
                if let Err(e) = std::fs::write(
                    self.dir.join("no-sandbox"),
                    "the owner's choice, made in a browser pane\n",
                ) {
                    return json!({"ok": false, "error": e.to_string()});
                }
                self.again().await;
            }
            // The owner's answer to "download a browser?".
            "install" => {
                if self.setup.lock().unwrap().is_none() && self.chrome().is_none() {
                    self.say(Some("Asking where a browser is to be had…".to_string()));
                    let svc = self.clone();
                    tokio::spawn(async move {
                        let done = svc.install().await;
                        *svc.setup.lock().unwrap() = None;
                        if let Err(why) = done {
                            let words = format!(
                                "A browser could not be downloaded for this station: {why}"
                            );
                            let panes: Vec<String> =
                                svc.tabs.lock().unwrap().keys().cloned().collect();
                            for pane in panes {
                                svc.with(&pane, |t| {
                                    t.error = Some(words.clone());
                                    t.fix = Some(FIX_INSTALL);
                                });
                            }
                        } else {
                            svc.again().await;
                        }
                    });
                }
            }
            "retry" => {
                let url = self.with(pane, |t| {
                    t.error = None;
                    t.fix = None;
                    t.url.clone()
                });
                if live.0.is_none() || live.1.is_none() {
                    self.open(pane, url).await;
                } else if let (Some(cdp), Some(s)) = &live {
                    cdp.send(Some(s), "Page.reload", json!({}));
                }
            }
            "size" => {
                let n = |k: &str, lo: f64, hi: f64, or: f64| {
                    req[k].as_f64().unwrap_or(or).clamp(lo, hi)
                };
                let (mut scale, mobile) = (n("scale", 1.0, 3.0, 1.0), req["mobile"] == true);
                let (width, height) = (
                    n("width", 200.0, 3840.0, 1280.0) as u32,
                    n("height", 150.0, 2400.0, 800.0) as u32,
                );
                // No picture is larger than about four million dots.
                while scale > 1.0 && f64::from(width) * f64::from(height) * scale * scale > 4.2e6 {
                    scale = (scale - 0.5).max(1.0);
                }
                let same = self.with(pane, |t| {
                    let same =
                        (t.width, t.height, t.scale, t.mobile) == (width, height, scale, mobile);
                    (t.width, t.height, t.scale, t.mobile) = (width, height, scale, mobile);
                    same
                });
                if let ((Some(cdp), Some(s)), Some(false)) = (&live, same) {
                    let _ = cdp
                        .call(
                            Some(s),
                            "Emulation.setDeviceMetricsOverride",
                            json!({"width": width, "height": height, "deviceScaleFactor": scale, "mobile": mobile}),
                        )
                        .await;
                }
            }
            _ => {
                let (Some(cdp), Some(session)) = live else {
                    return json!({"ok": false, "error": "The browser is not running."});
                };
                let s = Some(session.as_str());
                match act {
                    "navigate" => {
                        self.navigate(pane, req["url"].as_str().unwrap_or_default())
                            .await
                    }
                    "back" => self.history(pane, -1).await,
                    "forward" => self.history(pane, 1).await,
                    "reload" => {
                        cdp.send(s, "Page.reload", json!({}));
                    }
                    "stop" => {
                        cdp.send(s, "Page.stopLoading", json!({}));
                    }
                    "input" => {
                        for e in req["events"].as_array().into_iter().flatten().take(256) {
                            match e["t"].as_str() {
                                Some("mouse") => cdp.send(s, "Input.dispatchMouseEvent", mouse(e)),
                                Some("key") => cdp.send(s, "Input.dispatchKeyEvent", key(e)),
                                Some("text") => {
                                    cdp.send(s, "Input.insertText", json!({"text": e["text"]}))
                                }
                                _ => 0,
                            };
                        }
                        // What was done may change the page's title or where
                        // it is, with nothing drawn to say so.
                        let (svc, pane) = (self.clone(), pane.to_string());
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(150)).await;
                            svc.look(&pane, false);
                        });
                    }
                    "files" => {
                        let node = self
                            .with(pane, |t| t.chooser.take().map(|(_, node, _)| node))
                            .flatten();
                        let Some(node) = node else {
                            return json!({"ok": false, "error": "The page is not asking for a file any more."});
                        };
                        if let Err(e) = cdp
                            .call(
                                s,
                                "DOM.setFileInputFiles",
                                json!({"files": req["paths"], "backendNodeId": node}),
                            )
                            .await
                        {
                            return json!({"ok": false, "error": format!("The page did not take the file: {e}")});
                        }
                    }
                    "nofiles" => {
                        self.with(pane, |t| t.chooser = None);
                    }
                    "seen" => {
                        self.with(pane, |t| t.saved = None);
                    }
                    "dialog" => {
                        let mut how = json!({"accept": req["accept"] == true});
                        if let Some(text) = req["text"].as_str() {
                            how["promptText"] = json!(text);
                        }
                        let _ = cdp.call(s, "Page.handleJavaScriptDialog", how).await;
                        self.with(pane, |t| t.dialog = None);
                    }
                    "prepare_cut" => {
                        if let Some((_, old)) = self.with(pane, |t| t.cut.take()).flatten() {
                            cdp.send(s, "Runtime.releaseObject", json!({"objectId":old}));
                        }
                        let selected = cdp
                            .call(s, "Runtime.evaluate", json!({"expression":CUT_SELECTION}))
                            .await
                            .ok();
                        let Some(id) = selected
                            .as_ref()
                            .and_then(|v| v["result"]["objectId"].as_str())
                        else {
                            return json!({"ok":false,"error":"Select editable text before cutting."});
                        };
                        let value=cdp.call(s,"Runtime.callFunctionOn",json!({"objectId":id,"functionDeclaration":"function(){return this.text}","returnByValue":true})).await.ok();
                        let Some(text) = value
                            .as_ref()
                            .and_then(|v| v["result"]["value"].as_str())
                            .filter(|s| !s.is_empty() && s.chars().count() <= 1 << 20)
                        else {
                            cdp.send(s, "Runtime.releaseObject", json!({"objectId":id}));
                            return json!({"ok":false,"error":"Cannot cut this selection. Try a smaller selection."});
                        };
                        let ticket = crate::paths::new_id("cut");
                        let old = self
                            .with(pane, |t| t.cut.replace((ticket.clone(), id.into())))
                            .flatten();
                        if let Some((_, old)) = old {
                            cdp.send(s, "Runtime.releaseObject", json!({"objectId":old}));
                        }
                        return json!({"ok":true,"text":text,"ticket":ticket});
                    }
                    "finish_cut" => {
                        let id = self
                            .with(pane, |t| {
                                if t.cut
                                    .as_ref()
                                    .is_some_and(|(ticket, _)| req["ticket"] == *ticket)
                                {
                                    t.cut.take()
                                } else {
                                    None
                                }
                            })
                            .flatten();
                        let Some((_, id)) = id else {
                            return json!({"ok":false});
                        };
                        let removed = if req["copied"] == true {
                            cdp.call(s,"Runtime.callFunctionOn",json!({"objectId":id,"functionDeclaration":"function(){return this.remove()}","returnByValue":true,"userGesture":true})).await.is_ok_and(|v| v["result"]["value"]==true)
                        } else {
                            false
                        };
                        cdp.send(s, "Runtime.releaseObject", json!({"objectId":id}));
                        self.look(pane, false);
                        return json!({"ok":removed});
                    }
                    "copy" => {
                        let got = cdp
                            .call(
                                s,
                                "Runtime.evaluate",
                                json!({"expression": SELECTED, "returnByValue": true}),
                            )
                            .await;
                        let text = got
                            .ok()
                            .and_then(|v| v["result"]["value"].as_str().map(str::to_string))
                            .unwrap_or_default();
                        let text: String = text.chars().take(1 << 20).collect();
                        return json!({"ok": true, "text": text});
                    }
                    // What the page is told of the browser (a test's question).
                    "self" => {
                        let text = cdp
                            .call(s, "Runtime.evaluate", json!({"expression": "[navigator.webdriver, navigator.userAgent, (navigator.userAgentData ? navigator.userAgentData.brands.map(b => b.brand).join(',') : 'Google Chrome (no hints on this page)')].join('|')", "returnByValue": true}))
                            .await
                            .ok()
                            .and_then(|v| v["result"]["value"].as_str().map(str::to_string));
                        return json!({"ok": true, "text": text});
                    }
                    other => return json!({"ok": false, "error": format!("unknown: {other}")}),
                }
            }
        }
        json!({"ok": true})
    }

    /// What the pane shows, waiting a moment for something new.
    async fn frame(self: &Svc, pane: &str, req: &Value) -> Value {
        let after = req["after"].as_u64().unwrap_or(0);
        let have = req["have"].as_u64().unwrap_or(0);
        let wait = Duration::from_millis(req["wait_ms"].as_u64().unwrap_or(0).min(MAX_WAIT_MS));
        let until = tokio::time::Instant::now() + wait;
        let mut changed = self.changed.subscribe();
        loop {
            let new = self
                .tabs
                .lock()
                .unwrap()
                .get(pane)
                .is_none_or(|t| t.rev != after);
            if new
                || tokio::time::timeout_at(until, changed.changed())
                    .await
                    .is_err()
            {
                break;
            }
        }
        let mut ack = None;
        let out = {
            let mut tabs = self.tabs.lock().unwrap();
            let Some(t) = tabs.get_mut(pane) else {
                return json!({"error": "The browser is starting.", "starting": true});
            };
            let mut out = t.state();
            out["sound"] = json!(self.sound.load(Ordering::Relaxed));
            // A deck that shows the pane's stream takes no pictures, and
            // Chrome, not told they were taken, makes no more.
            if req["still"] != true {
                if t.seq != have {
                    if let Some(frame) = &t.frame {
                        out["jpeg"] = json!(&**frame);
                    }
                }
                if let Some(n) = t.unacked.take() {
                    ack = Some((t.session.clone(), n));
                }
            }
            out
        };
        if let (Some((session, n)), Some(cdp)) = (ack, self.chrome()) {
            cdp.send(
                Some(&session),
                "Page.screencastFrameAck",
                json!({"sessionId": n}),
            );
        }
        out
    }
}

/// What is selected in the page, as text: in a box being typed in, or on
/// the page. Only when the owner asks to copy.
// Compare and delete in one turn of the page. Neither the text nor the
// selection is interpolated into JavaScript or copied back from the client.
const CUT_SELECTION: &str = r#"(() => {
  const a = document.activeElement;
  if (!a || a.disabled || a.readOnly) return null;
  if (/^(INPUT|TEXTAREA)$/.test(a.tagName)) {
    const start = a.selectionStart, end = a.selectionEnd, value = a.value;
    if (!(end > start)) return null;
    return {text:value.slice(start,end), remove:()=>document.activeElement===a &&
      !a.readOnly && !a.disabled && a.value===value && a.selectionStart===start &&
      a.selectionEnd===end && document.execCommand('delete')};
  }
  const s = getSelection();
  if (!a.isContentEditable || !s.rangeCount || s.isCollapsed) return null;
  const {anchorNode,focusNode,anchorOffset,focusOffset} = s, text = String(s);
  if (!a.contains(anchorNode) || !a.contains(focusNode)) return null;
  return {text, remove:()=>document.activeElement===a && a.isContentEditable &&
    s.anchorNode===anchorNode && s.focusNode===focusNode && s.anchorOffset===anchorOffset &&
    s.focusOffset===focusOffset && String(s)===text && document.execCommand('delete')};
})()"#;

const SELECTED: &str = "(() => { const a = document.activeElement; if (a && (a.tagName === 'TEXTAREA' || a.tagName === 'INPUT') && typeof a.selectionStart === 'number' && a.selectionEnd > a.selectionStart) return String(a.value).slice(a.selectionStart, a.selectionEnd); return String(window.getSelection() || ''); })()";

fn mouse(e: &Value) -> Value {
    let kind = match e["type"].as_str() {
        Some("down") => "mousePressed",
        Some("up") => "mouseReleased",
        Some("wheel") => "mouseWheel",
        _ => "mouseMoved",
    };
    let button = match e["button"].as_i64() {
        Some(0) => "left",
        Some(1) => "middle",
        Some(2) => "right",
        Some(3) => "back",
        Some(4) => "forward",
        _ => "none",
    };
    json!({
        "type": kind, "x": e["x"].as_f64().unwrap_or(0.0), "y": e["y"].as_f64().unwrap_or(0.0),
        "button": button, "buttons": e["buttons"].as_i64().unwrap_or(0),
        "clickCount": e["clicks"].as_i64().unwrap_or(0), "modifiers": e["mods"].as_i64().unwrap_or(0),
        "deltaX": e["dx"].as_f64().unwrap_or(0.0), "deltaY": e["dy"].as_f64().unwrap_or(0.0),
    })
}

fn key(e: &Value) -> Value {
    let text = e["text"].as_str().unwrap_or_default();
    let kind = match (e["type"].as_str(), text.is_empty()) {
        (Some("up"), _) => "keyUp",
        (_, true) => "rawKeyDown",
        (_, false) => "keyDown",
    };
    let mut out = json!({
        "type": kind, "key": e["key"], "code": e["code"],
        "windowsVirtualKeyCode": e["vk"].as_i64().unwrap_or(0),
        "nativeVirtualKeyCode": e["vk"].as_i64().unwrap_or(0),
        "modifiers": e["mods"].as_i64().unwrap_or(0),
        "autoRepeat": e["repeat"] == true,
        "location": e["location"].as_i64().unwrap_or(0),
    });
    if kind == "keyDown" {
        out["text"] = json!(text);
        out["unmodifiedText"] = json!(text);
    }
    if let Some(commands) = e["commands"].as_array().filter(|c| !c.is_empty()) {
        out["commands"] = json!(commands);
    }
    out
}

/// What was typed in the address box, as an address: an address as it is,
/// a host with `https://` (or `http://` for this machine and bare numbers),
/// and anything else as a search.
pub fn address(typed: &str) -> String {
    let t = typed.trim();
    if t.is_empty() {
        return "about:blank".into();
    }
    let scheme = t
        .split_once(':')
        .map(|(s, rest)| (s.to_ascii_lowercase(), rest));
    if let Some((s, rest)) = &scheme {
        let known = [
            "http",
            "https",
            "file",
            "about",
            "chrome",
            "data",
            "view-source",
            "blob",
        ];
        if known.contains(&s.as_str())
            && (rest.starts_with("//") || !matches!(s.as_str(), "http" | "https" | "file"))
        {
            return t.to_string();
        }
    }
    let host = t.split(['/', '?', '#']).next().unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(n, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            n
        } else {
            host
        }
    });
    let spaces = t.contains(char::is_whitespace);
    let local = name == "localhost"
        || name.ends_with(".localhost")
        || name.parse::<std::net::IpAddr>().is_ok()
        || name.starts_with('[');
    if !spaces && local {
        return format!("http://{t}");
    }
    // A name with a dot, or a bare name with a port (a machine of the
    // owner's network): a host.
    if !spaces
        && !name.is_empty()
        && (name.contains('.') || host != name)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        // A machine of the owner's own network, or a port named on one:
        // what answers there is seldom `https`.
        let plain = !name.contains('.')
            || name.ends_with(".local")
            || (host != name && name.ends_with(".ts.net"));
        return format!("{}://{t}", if plain { "http" } else { "https" });
    }
    let mut q = String::new();
    for b in t.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                q.push(b as char)
            }
            b' ' => q.push('+'),
            _ => q.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.google.com/search?q={q}")
}

/// `spandeck browser-service`: the station's browser, for as long as a
/// pane has a page of it.
/// The addresses a deck may reach this station at: this machine itself (a
/// deck in a browser here), and the one each way out leaves from, the
/// Tailscale network's first. Nothing is sent to find them.
fn own_addresses() -> Vec<String> {
    let mut all = vec!["127.0.0.1".to_string()];
    for to in ["100.100.100.100:9", "192.0.2.1:9"] {
        let found = std::net::UdpSocket::bind("0.0.0.0:0")
            .and_then(|s| s.connect(to).and_then(|()| s.local_addr()))
            .map(|a| a.ip().to_string());
        if let Ok(ip) = found {
            if ip != "0.0.0.0" && !all.contains(&ip) {
                all.push(ip);
            }
        }
    }
    all
}

/// The station's half of a connection, with addresses a deck can reach.
/// Chrome names the place it listens with a made-up name that only this
/// machine can look up; it listens on every address of the machine, so
/// each of `addresses` is put where that name was.
fn reachable(answer: &str, addresses: &[String]) -> String {
    let mut out = String::with_capacity(answer.len() + 256);
    for line in answer.split_inclusive('\n') {
        let parts: Vec<&str> = line.split(' ').collect();
        let hidden = line.starts_with("a=candidate:")
            && parts.len() > 7
            && parts[4].ends_with(".local")
            && parts[7].trim_end() == "host";
        if !hidden {
            out.push_str(line);
            continue;
        }
        for ip in addresses {
            let mut with = parts.clone();
            with[4] = ip;
            out.push_str(&with.join(" "));
        }
    }
    out
}

/// What a Chrome says of itself beside its name (its "client hints"), made
/// to agree with the name it gives: its version, and the machine's kind.
/// Left to itself a Chrome with no window gives "HeadlessChrome" here.
fn agent_hints(agent: &str) -> Value {
    let full = agent
        .split("Chrome/")
        .nth(1)
        .and_then(|v| v.split_whitespace().next())
        .unwrap_or("0.0.0.0");
    let major = full.split('.').next().unwrap_or("0");
    let brands = |v: &str| {
        json!([
            {"brand": "Chromium", "version": v},
            {"brand": "Google Chrome", "version": v},
            {"brand": "Not=A?Brand", "version": if v == major { "24" } else { "24.0.0.0" }},
        ])
    };
    json!({
        "brands": brands(major),
        "fullVersionList": brands(full),
        "fullVersion": full,
        "platform": match std::env::consts::OS { "macos" => "macOS", "windows" => "Windows", _ => "Linux" },
        "platformVersion": "",
        "architecture": if std::env::consts::ARCH == "aarch64" { "arm" } else { "x86" },
        "bitness": "64",
        "model": "",
        "mobile": false,
    })
}

/// The program this service is, as it was on disk when the service started.
static BORN: std::sync::OnceLock<Option<(PathBuf, u64, std::time::SystemTime)>> =
    std::sync::OnceLock::new();

fn on_disk(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// Has spandeck been replaced on disk since this service started? (The
/// owner's report, 16 Dec 2026: a browser pane opened after an upgrade was
/// answered by the service of before it, which had none of what the upgrade
/// brought, because a pane from before was still open.)
fn replaced() -> bool {
    match BORN.get() {
        Some(Some((path, len, at))) => on_disk(path).is_some_and(|now| now != (*len, *at)),
        _ => false,
    }
}

pub fn service_main() -> i32 {
    BORN.get_or_init(|| {
        let path = std::env::current_exe().ok()?;
        let (len, at) = on_disk(&path)?;
        Some((path, len, at))
    });
    let (Some(sock), Some(dir)) = (std::env::var_os(ENV_SOCK), std::env::var_os(ENV_DIR)) else {
        eprintln!("spandeck: this is started by a browser pane, not by hand");
        return 2;
    };
    let (sock, dir) = (PathBuf::from(sock), PathBuf::from(dir));
    let _ = std::fs::create_dir_all(&dir);
    let _ = sys::private_dir(&dir);
    // One service for a station: whoever holds this file's lock.
    let Ok(lock) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))
    else {
        return 1;
    };
    if lock.try_lock().is_err() {
        return 0;
    }
    let home = crate::paths::home_dir();
    let downloads = std::env::var_os(ENV_DOWNLOADS)
        .map(PathBuf::from)
        .unwrap_or_else(|| home.clone());
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    else {
        return 1;
    };
    rt.block_on(async move {
        let Ok(mut listener) = sys::local::Listener::bind(&sock) else {
            return 1;
        };
        let (events, mut rx) = mpsc::unbounded_channel();
        let svc: Svc = Arc::new(Service {
            home,
            dir,
            downloads,
            tabs: Mutex::new(HashMap::new()),
            cdp: Mutex::new(None),
            why: Mutex::new(None),
            fix: Mutex::new(None),
            fix_cmd: Mutex::new(None),
            setup: Mutex::new(None),
            agent: Mutex::new(String::new()),
            events,
            changed: watch::channel(0).0,
            downloads_named: Mutex::new(HashMap::new()),
            popups: Mutex::new(HashMap::new()),
            last_gone: Mutex::new(Instant::now()),
            starting: tokio::sync::Mutex::new(()),
            sound: AtomicBool::new(false),
        });
        let s = svc.clone();
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                s.on_event(ev).await;
            }
        });
        // Ended when no pane has had a page for a while.
        let s = svc.clone();
        tokio::spawn(async move {
            let mut empty_since = Instant::now();
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !s.tabs.lock().unwrap().is_empty() {
                    empty_since = Instant::now();
                } else if empty_since.elapsed() > IDLE {
                    *s.cdp.lock().unwrap() = None;
                    std::process::exit(0);
                }
            }
        });
        loop {
            let Ok(stream) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            };
            let svc = svc.clone();
            tokio::spawn(async move {
                let (r, mut w) = tokio::io::split(stream);
                let mut lines = BufReader::new(r).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Ok(req) = serde_json::from_str::<Value>(&line) else {
                        break;
                    };
                    if let Some(pane) = req["hold"].as_str() {
                        hold(
                            &svc,
                            pane,
                            req["url"].as_str(),
                            req["private"] == true,
                            &mut lines,
                            &mut w,
                        )
                        .await;
                        break;
                    }
                    let mut out = serde_json::to_vec(&svc.answer(&req).await).unwrap_or_default();
                    out.push(b'\n');
                    if w.write_all(&out).await.is_err() {
                        break;
                    }
                }
            });
        }
    })
}

/// A pane's program holds its page: the page is there for as long as this
/// connection is, and the program is told where the page is, so that it
/// can ask for the same page again from a service that was started again.
async fn hold<R, W>(
    svc: &Svc,
    pane: &str,
    url: Option<&str>,
    private: bool,
    lines: &mut tokio::io::Lines<BufReader<R>>,
    w: &mut W,
) where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let first = {
        let mut tabs = svc.tabs.lock().unwrap();
        let t = tabs.entry(pane.to_string()).or_insert_with(|| Tab {
            private,
            width: 1280,
            height: 800,
            scale: 1.0,
            rev: 1,
            ..Tab::default()
        });
        t.holds += 1;
        t.holds == 1 && t.session.is_empty()
    };
    if first {
        let (svc, pane, url) = (svc.clone(), pane.to_string(), url.map(str::to_string));
        tokio::spawn(async move { svc.open(&pane, url).await });
    }
    let mut changed = svc.changed.subscribe();
    let mut told = String::new();
    loop {
        tokio::select! {
            line = lines.next_line() => if !matches!(line, Ok(Some(_))) { break },
            _ = changed.changed() => {
                let now = svc.tabs.lock().unwrap().get(pane).map(|t| t.url.clone()).unwrap_or_default();
                if !private && now != told {
                    told = now;
                    let mut out = serde_json::to_vec(&json!({"url": told})).unwrap_or_default();
                    out.push(b'\n');
                    if w.write_all(&out).await.is_err() { break }
                }
            }
        }
    }
    let closed = {
        let mut tabs = svc.tabs.lock().unwrap();
        match tabs.get_mut(pane) {
            Some(t) if t.holds > 1 => {
                t.holds -= 1;
                None
            }
            Some(_) => tabs.remove(pane).map(|t| (t.target, t.sound, t.context)),
            None => None,
        }
    };
    if let (Some((target, sound, context)), Some(cdp)) = (closed, svc.chrome()) {
        if let Some(id) = context {
            cdp.send(
                None,
                "Target.disposeBrowserContext",
                json!({"browserContextId":id}),
            );
        }
        for target in [Some(target), sound.map(|s| s.0)].into_iter().flatten() {
            if !target.is_empty() {
                cdp.send(None, "Target.closeTarget", json!({"targetId": target}));
            }
        }
    }
    svc.bump();
}

// ------------------------------------------------------ the pane's program

/// `spandeck browser-host`: what runs in a browser pane.
pub fn host_main() -> i32 {
    let (Some(sock), Some(pane)) = (
        std::env::var_os(ENV_SOCK),
        std::env::var("SPANDECK_PANE").ok(),
    ) else {
        eprintln!("spandeck: this is the program of a browser pane; start one from the Control Deck (New pane, Web browser)");
        return 2;
    };
    let sock = PathBuf::from(sock);
    let station = std::env::var("SPANDECK_STATION").unwrap_or_default();
    // Where the pane's page was, kept beside the browser's own profile (which
    // holds its history anyway): a pane started again opens there.
    let private = std::env::var_os(crate::signin::PRIVATE).is_some();
    let kept = std::env::var_os(ENV_DIR)
        .filter(|_| !private)
        .map(|d| PathBuf::from(d).join("pages").join(&pane));
    let mut url = std::env::var(ENV_URL).ok().or_else(|| {
        kept.as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
    });
    // The pane's terminal says what the pane is, and nothing of where the
    // owner has been: an agent may read it.
    print!("\x1b[2J\x1b[H\x1b[?25lThis pane is a web browser{}.\r\nIt is shown, and used, in the Control Deck.\r\n", if station.is_empty() { String::new() } else { format!(" on {station}") });
    let _ = std::io::stdout().flush();
    let mut tries = 0u32;
    loop {
        let conn = sys::local::connect(&sock).or_else(|_| {
            // By the name the station gave, which is still the program
            // after an upgrade put a new file there; this one's own file
            // may be gone by then.
            let exe = std::env::var_os("SPANDECK_BIN")
                .map(PathBuf::from)
                .filter(|p| p.is_file())
                .map(Ok)
                .unwrap_or_else(std::env::current_exe);
            if let Ok(exe) = exe {
                let mut cmd = std::process::Command::new(exe);
                cmd.arg(SERVICE_ARG);
                for gone in [
                    "SPANDECK_PANE",
                    "SPANDECK_TOKEN",
                    "SPANDECK_PROJECT",
                    ENV_URL,
                ] {
                    cmd.env_remove(gone);
                }
                let _ = sys::spawn_detached(&mut cmd);
            }
            (0..50)
                .find_map(|_| {
                    std::thread::sleep(Duration::from_millis(100));
                    sys::local::connect(&sock).ok()
                })
                .ok_or(())
        });
        let Ok(mut conn) = conn else {
            tries += 1;
            if tries == 3 {
                print!("\r\nThe browser's service could not be started on this station.\r\n");
                let _ = std::io::stdout().flush();
            }
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        tries = 0;
        let mut line = serde_json::to_vec(&json!({"hold": pane, "url": url, "private": private}))
            .unwrap_or_default();
        line.push(b'\n');
        if conn.write_all(&line).is_ok() {
            // Told where the page is, until the service is gone.
            for told in std::io::BufReader::new(&mut conn).lines() {
                let Ok(told) = told else { break };
                if let Some(at) = serde_json::from_str::<Value>(&told)
                    .ok()
                    .and_then(|v| v["url"].as_str().map(str::to_string))
                {
                    if !private && !at.is_empty() && at != "about:blank" {
                        if let Some(f) = &kept {
                            let _ = f.parent().map(std::fs::create_dir_all);
                            let _ = sys::write_private(f, at.as_bytes());
                        }
                        url = Some(at);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    /// The address box takes what a browser's takes: an address, a host,
    /// this machine's own ports, and words to search for. A dev server on
    /// the station is `http`, and is never sent to a search.
    /// The stream reaches a deck on another machine only if the station
    /// says where it is: Chrome says a name nobody else can look up (seen
    /// between two machines, 17 Dec 2026).
    #[test]
    fn the_stations_half_of_a_stream_names_addresses_a_deck_can_reach() {
        let answer = "v=0\r\na=candidate:1 1 udp 2113937151 0a1b2c3d-1111-2222-3333-444455556666.local 50000 typ host generation 0\r\na=candidate:2 1 udp 1 203.0.113.9 6 typ srflx raddr 0.0.0.0 rport 0\r\na=end-of-candidates\r\n";
        let out = super::reachable(answer, &["127.0.0.1".into(), "100.64.0.7".into()]);
        assert_eq!(
            out,
            "v=0\r\na=candidate:1 1 udp 2113937151 127.0.0.1 50000 typ host generation 0\r\na=candidate:1 1 udp 2113937151 100.64.0.7 50000 typ host generation 0\r\na=candidate:2 1 udp 1 203.0.113.9 6 typ srflx raddr 0.0.0.0 rport 0\r\na=end-of-candidates\r\n"
        );
    }

    #[test]
    fn what_is_typed_in_the_address_box_is_an_address_a_host_or_a_search() {
        for (typed, url) in [
            ("https://example.com/a?b#c", "https://example.com/a?b#c"),
            ("example.com/docs", "https://example.com/docs"),
            ("localhost:3000", "http://localhost:3000"),
            ("127.0.0.1:8000/admin", "http://127.0.0.1:8000/admin"),
            ("spark2:8080", "http://spark2:8080"),
            ("box.local", "http://box.local"),
            ("about:blank", "about:blank"),
            ("file:///tmp/a.html", "file:///tmp/a.html"),
            (
                "rust borrow checker",
                "https://www.google.com/search?q=rust+borrow+checker",
            ),
            (
                "what is 2+2?",
                "https://www.google.com/search?q=what+is+2%2B2%3F",
            ),
            ("note: this", "https://www.google.com/search?q=note%3A+this"),
            ("", "about:blank"),
        ] {
            assert_eq!(address(typed), url, "{typed}");
        }
    }
}
