//! The station check as a text its owner reads and then shares, in a
//! public issue for one (17 Dec 2026; ENHANCEMENTS.md, F-10).
//!
//! What `spandeck doctor` says holds names, folders, addresses and lines
//! that programs printed. None of it is taken out of that text here:
//! taking out is a list of what to look for, and whatever the list forgot
//! is published. This text is instead put together from the other end, of
//! three things only:
//!
//! - words that are in this program (`&'static str`): a check's name, and
//!   a reason chosen by the check from the ones written beside it;
//! - numbers the station counted or measured;
//! - a `Figure`, which can be made from a number, from a version that has
//!   the shape of one, or from a path of which only the folders on a fixed
//!   list are named. It cannot be made from any other text: its field is
//!   private to this file.
//!
//! So a check's `detail`, which is free text, has no way into the export:
//! `text` does not read it.

use std::path::{Component, Path};

use serde_json::{json, Value};

/// What a station says it can do (`station.info`, `caps`): it answers
/// `station.doctor.export`.
pub const CAP: &str = "doctor_export";

/// A fact that is not a word of this program and may still be said in
/// public. There is no way to make one from text as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Figure(String);

/// The endings of a version that are kept: any other is a word somebody
/// chose (a branch, a machine, a name).
const SUFFIXES: &[&str] = &["alpha", "beta", "rc", "pre", "preview", "dev", "nightly"];

/// Folders that are named when a path is shown. They say how a machine is
/// laid out and nothing of whose it is. Every other folder is `…`.
const FOLDERS: &[&str] = &[
    "usr",
    "local",
    "bin",
    "sbin",
    "opt",
    "homebrew",
    "snap",
    "home",
    "Users",
    ".local",
    "state",
    "share",
    ".config",
    "config",
    "spandeck",
    "Library",
    "Application Support",
    "AppData",
    "Local",
    "Roaming",
    "Programs",
    ".cargo",
    ".npm-global",
    ".npm",
    "npm",
    ".nvm",
    ".volta",
    ".bun",
    "node_modules",
    ".bin",
    ".claude",
    ".codex",
    ".opencode",
    ".gemini",
    "antigravity",
];

/// Programs that are named at the end of a path.
const PROGRAMS: &[&str] = &[
    "claude",
    "claude.exe",
    "claude.cmd",
    "codex",
    "codex.exe",
    "codex.cmd",
    "opencode",
    "opencode.exe",
    "opencode.cmd",
    "agy",
    "agy.exe",
    "agy.cmd",
    "antigravity",
    "antigravity.exe",
    "git",
    "git.exe",
];

impl Figure {
    pub fn number(n: i64) -> Figure {
        Figure(n.to_string())
    }

    /// A version, when the text is one: two to four numbers with dots
    /// between, and an ending only if it is one of `SUFFIXES` with a
    /// number. Four numbers that could be an address are not a version.
    /// Any other ending is left out, and said to be.
    pub fn version(text: &str) -> Option<Figure> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let cut = text.find(['-', '+']).unwrap_or(text.len());
        let (core, rest) = text.split_at(cut);
        let parts: Vec<&str> = core.split('.').collect();
        let numbers = (2..=4).contains(&parts.len())
            && parts
                .iter()
                .all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
        if !numbers {
            return None;
        }
        let address = parts.len() == 4
            && parts
                .iter()
                .all(|p| p.parse::<u32>().is_ok_and(|n| n <= 255));
        if address {
            return None;
        }
        let mut out = core.to_string();
        if let Some(rest) = rest.strip_prefix('-') {
            // `rc1`, `rc.1`, `beta`: the word from the list, then digits.
            let word = SUFFIXES.iter().find(|w| rest.starts_with(**w));
            let digits = word.map(|w| rest[w.len()..].trim_start_matches('.'));
            match (word, digits) {
                (Some(w), Some(d)) if d.len() <= 4 && d.bytes().all(|b| b.is_ascii_digit()) => {
                    out.push('-');
                    out.push_str(w);
                    if !d.is_empty() {
                        out.push('.');
                        out.push_str(d);
                    }
                }
                _ => out.push_str(" (its ending is left out)"),
            }
        } else if !rest.is_empty() {
            out.push_str(" (its ending is left out)");
        }
        Some(Figure(out))
    }

    /// Where something is, as a shape: `~` for the home folder, the
    /// folders of `FOLDERS` and the programs of `PROGRAMS` by name, and
    /// `…` for everything else, however many folders that is. What is
    /// written is the list's own word, never the path's.
    pub fn place(path: &Path, home: &Path) -> Figure {
        let (mut out, rest) = match path.strip_prefix(home) {
            Ok(rest) if !home.as_os_str().is_empty() => ("~".to_string(), rest),
            _ => (String::new(), path),
        };
        let names: Vec<&std::ffi::OsStr> = rest
            .components()
            .filter_map(|c| match c {
                Component::Normal(n) => Some(n),
                _ => None,
            })
            .collect();
        let mut gap = false;
        for (i, name) in names.iter().enumerate() {
            let last = i + 1 == names.len();
            let known = name.to_str().and_then(|n| {
                FOLDERS
                    .iter()
                    .chain(PROGRAMS.iter().filter(|_| last))
                    .find(|k| **k == n)
            });
            match known {
                Some(k) => {
                    out.push('/');
                    out.push_str(k);
                    gap = false;
                }
                None if !gap => {
                    out.push_str("/…");
                    gap = true;
                }
                None => {}
            }
        }
        if out.is_empty() {
            out.push('/');
        }
        Figure(out)
    }
}

/// What of one check may be said in public: its name and its reason, in
/// this program's own words, and figures.
#[derive(Debug, Clone)]
pub struct Shared {
    name: (&'static str, &'static str),
    why: &'static str,
    figures: Vec<(&'static str, Figure)>,
}

impl Shared {
    pub fn new(name: &'static str, why: &'static str) -> Shared {
        Shared::named(name, "", why)
    }

    /// A name in two parts: an agent program's, and what is asked of it.
    pub fn named(first: &'static str, second: &'static str, why: &'static str) -> Shared {
        Shared {
            name: (first, second),
            why,
            figures: vec![],
        }
    }

    pub fn with(mut self, label: &'static str, figure: Figure) -> Shared {
        self.figures.push((label, figure));
        self
    }

    pub fn with_some(self, label: &'static str, figure: Option<Figure>) -> Shared {
        match figure {
            Some(f) => self.with(label, f),
            None => self,
        }
    }
}

/// One line of the station check: what the station's owner is shown
/// (`name`, `detail`), and what may be shared (`shared`).
#[derive(Debug, Clone)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub required: bool,
    pub detail: String,
    pub shared: Shared,
}

impl Check {
    /// As `station.doctor` answers it. Nothing of `shared`: it says less.
    pub fn json(&self) -> Value {
        json!({"name": self.name, "ok": self.ok, "required": self.required, "detail": self.detail})
    }

    fn state(&self) -> &'static str {
        match (self.ok, self.required) {
            (true, _) => "ok",
            (false, true) => "FAIL",
            (false, false) => "warn",
        }
    }
}

/// Do the required checks pass? What `station.doctor` calls `ok`.
pub fn passes(checks: &[Check]) -> bool {
    checks.iter().all(|c| c.ok || !c.required)
}

/// What the text says of the station itself.
pub struct Station {
    pub version: &'static str,
    pub protocol: u32,
    pub schema: u32,
    pub newest_schema: u32,
    pub os: &'static str,
    pub arch: &'static str,
    /// The day the text was made (UTC), in this program's own form.
    pub made_ms: u64,
    pub state_dir: Figure,
    pub config_dir: Figure,
}

/// What is said at the top, so that whoever shares the text knows what is
/// in it and what is not.
const TOP: &str = "\
spandeck station check, scrubbed for sharing

This text was made to be read and then shared, for example in a public issue.
It is put together only from words that are in spandeck itself and from
numbers. Nothing is copied into it from this station's settings or files,
from what its programs print, or from its agents and sessions.

Left out, always:
- the names of this station, of other stations and of users
- the names of projects and panes
- the home folder and every other path: where a place is shown, the home
  folder is ~ and every folder that is not a usual one (bin, .local) is …
- IP addresses, Tailscale addresses and names, domain names and URLs
- tokens, keys and anything shaped like one
- the names and values of environment variables
- everything an agent, a session, a program or another station said, error
  messages included

Kept: spandeck's version, the kind of machine, the day, each check's name
and state, a reason from a fixed list, and numbers (counts, days, versions).
So a reason here is short: `spandeck doctor` on the station says the rest.

Read it before you share it.
";

/// The text. Of each check it reads `ok`, `required` and `shared`, and
/// never `name` or `detail`.
pub fn text(station: &Station, checks: &[Check]) -> String {
    let mut out = String::from(TOP);
    out.push('\n');
    out.push_str(&format!(
        "spandeck   {} (protocol {}; database schema {} of {})\n",
        station.version, station.protocol, station.schema, station.newest_schema
    ));
    out.push_str(&format!("machine    {}, {}\n", station.os, station.arch));
    out.push_str(&format!("state in   {}\n", station.state_dir.0));
    out.push_str(&format!("config in  {}\n", station.config_dir.0));
    out.push_str(&format!(
        "made on    {} (UTC)\n",
        crate::tailnet::utc_date(station.made_ms)
    ));
    let count = |state: &str| checks.iter().filter(|c| c.state() == state).count();
    out.push_str(&format!(
        "result     {} failed, {} warned, {} ok\n\n",
        count("FAIL"),
        count("warn"),
        count("ok")
    ));
    for c in checks {
        let s = &c.shared;
        let mut line = format!("{:<4} {}{}", c.state(), s.name.0, s.name.1);
        let pad = 30usize.saturating_sub(line.chars().count()).max(2);
        line.push_str(&" ".repeat(pad));
        line.push_str(s.why);
        if !s.figures.is_empty() {
            let figures: Vec<String> = s
                .figures
                .iter()
                .map(|(label, f)| format!("{label} {}", f.0))
                .collect();
            line.push_str(&format!(" ({})", figures.join("; ")));
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The export's promise (DECISIONS.md, The station check as a text to
    /// share): a version is said only when it has the shape of one. What a
    /// program prints for `--version` is that program's text, and a word
    /// in it can be anything: a name, an address, a key.
    #[test]
    fn a_version_is_numbers_and_nothing_a_program_chose_to_add() {
        let said = |t: &str| Figure::version(t).map(|f| f.0);
        assert_eq!(said("2.0.31").as_deref(), Some("2.0.31"));
        assert_eq!(said("v0.46.0-rc.2").as_deref(), Some("0.46.0-rc.2"));
        assert_eq!(said("1.2.3-beta").as_deref(), Some("1.2.3-beta"));
        // An ending that is somebody's word is left out, and said to be.
        for ending in ["-quimby-laptop", "+build.example.org", "-rc.2.quimby"] {
            let v = said(&format!("1.2.3{ending}")).unwrap();
            assert_eq!(v, "1.2.3 (its ending is left out)", "{ending}");
        }
        // Not a version: an address, a name, a key, a path.
        for not in [
            "100.64.0.7",
            "192.168.1.20",
            "quimby-laptop",
            "example.org",
            "1",
            "1.2.3.4.5",
            "1.x",
            "/home/quimby/bin",
            "",
        ] {
            assert_eq!(said(not), None, "{not}");
        }
        // Four numbers that cannot be an address are a version.
        assert_eq!(said("1.107.0.4410").as_deref(), Some("1.107.0.4410"));
    }

    /// The same promise for a path: its shape is kept (`~`, the usual
    /// folders), and every folder somebody named is `…`.
    #[test]
    fn a_path_keeps_its_shape_and_names_no_folder_of_the_owners() {
        let home = Path::new("/home/quimby");
        let at = |p: &str| Figure::place(Path::new(p), home).0;
        assert_eq!(
            at("/home/quimby/.local/state/spandeck"),
            "~/.local/state/spandeck"
        );
        assert_eq!(at("/home/quimby/.local/bin/claude"), "~/.local/bin/claude");
        assert_eq!(at("/home/quimby/work/acme-billing/state"), "~/…/state");
        assert_eq!(
            at("/home/quimby/.nvm/versions/v22.1.0/bin/codex"),
            "~/.nvm/…/bin/codex"
        );
        // Another user's home, and a folder named like a program.
        assert_eq!(at("/home/zork/bin/codex"), "/home/…/bin/codex");
        assert_eq!(at("/srv/claude/bin/tool"), "/…/bin/…");
        assert_eq!(at("/opt/homebrew/bin/git"), "/opt/homebrew/bin/git");
        assert_eq!(at("/"), "/");
        for p in [
            "/home/quimby/work/acme-billing/state",
            "/home/zork/bin/codex",
        ] {
            let shown = at(p);
            assert!(
                !shown.contains("quimby") && !shown.contains("zork") && !shown.contains("acme")
            );
        }
    }

    /// And for a check: its `name` and `detail` are the owner's to read,
    /// and may hold anything. The text has neither.
    #[test]
    fn the_text_has_a_checks_shared_words_and_never_its_detail() {
        let station = Station {
            version: "9.9.9",
            protocol: 2,
            schema: 7,
            newest_schema: 8,
            os: "linux",
            arch: "x86_64",
            made_ms: 1_797_465_600_000,
            state_dir: Figure::place(Path::new("/home/quimby/x/state"), Path::new("/home/quimby")),
            config_dir: Figure::place(Path::new("/etc/quimby"), Path::new("/home/quimby")),
        };
        let checks = [
            Check {
                name: "clock (quimby-laptop)".into(),
                ok: false,
                required: false,
                detail: "quimby-laptop's clock is 3 minutes ahead".into(),
                shared: Shared::new(
                    "clock (another station)",
                    "its clock is far from this one's",
                )
                .with("seconds ahead", Figure::number(180)),
            },
            Check {
                name: "git".into(),
                ok: false,
                required: true,
                detail: "git is installed but does not start: /home/quimby/bin/git: bad".into(),
                shared: Shared::new("git", "installed, but it does not start"),
            },
            Check {
                name: "Codex installed".into(),
                ok: true,
                required: false,
                detail: "0.46.0 at /home/quimby/bin/codex".into(),
                shared: Shared::named("Codex", " installed", "installed, and it answers")
                    .with_some("version", Figure::version("0.46.0")),
            },
        ];
        let text = text(&station, &checks);
        assert!(text.starts_with("spandeck station check, scrubbed for sharing\n"));
        assert!(
            text.contains("Left out, always:") && text.contains("Read it before you share it.")
        );
        let row = |name: &str, why: &str| format!("{name:<30}{why}");
        for line in [
            "spandeck   9.9.9 (protocol 2; database schema 7 of 8)".to_string(),
            "machine    linux, x86_64".to_string(),
            "state in   ~/…/state".to_string(),
            "config in  /…".to_string(),
            "result     1 failed, 1 warned, 1 ok".to_string(),
            row(
                "warn clock (another station)",
                "its clock is far from this one's (seconds ahead 180)",
            ),
            row("FAIL git", "installed, but it does not start"),
            row(
                "ok   Codex installed",
                "installed, and it answers (version 0.46.0)",
            ),
        ] {
            assert!(
                text.lines().any(|l| l == line),
                "no line {line:?} in:\n{text}"
            );
        }
        assert!(!text.contains("quimby"), "{text}");
        assert!(!passes(&checks));
    }
}
