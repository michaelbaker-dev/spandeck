//! `spandeck doctor`: is this station set up to work?

use serde_json::{json, Value};
use spandeck_agents::{install, AgentKind};

use crate::agents::{Ended, Health};
use crate::daemon::Daemon;
use crate::db::Db;
use crate::doctor_export::{Check, Figure, Shared, Station};

impl Daemon {
    /// Has this user's crontab the line `spandeck link add` writes? Asked
    /// only on a station with no login service, and only read.
    fn starts_from_crontab(&self) -> bool {
        if spandeck_terminal::sys::WINDOWS {
            return false;
        }
        let listed = self.run_captured(
            &["crontab".to_string(), "-l".to_string()],
            std::time::Duration::from_secs(3),
        );
        matches!(listed.ended, Ended::Exited { ok: true })
            && listed.text.contains(crate::link::add::CRON_MARK)
    }

    /// The checks, for `station.doctor` and for the text to share.
    /// `reach` also asks whether a release can be downloaded here: only
    /// `spandeck doctor` at the command line says so, since it goes
    /// outside, and never a page or a test that asks for the checks.
    pub async fn doctor_asked(&self, reach: bool) -> crate::daemon::Result<Vec<Check>> {
        let d = self.clone();
        let mut checks = tokio::task::spawn_blocking(move || d.doctor_checks())
            .await
            .map_err(|e| crate::daemon::invalid(e.to_string()))?;
        if reach {
            checks.push(self.release_host_check().await);
        }
        Ok(checks)
    }

    /// What the text to share says of the station itself
    /// (doctor_export.rs): versions, the kind of machine, and the shape of
    /// its two folders.
    pub fn doctor_export_station(&self) -> Station {
        Station {
            version: crate::daemon::VERSION,
            protocol: crate::daemon::PROTOCOL,
            schema: self.db.schema_version(),
            newest_schema: Db::LATEST_SCHEMA,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            made_ms: crate::paths::now_ms(),
            state_dir: Figure::place(&self.paths.state_dir, &self.home),
            config_dir: Figure::place(&self.paths.config_dir, &self.home),
        }
    }

    /// Every check. Each says what the owner reads (`detail`, free text)
    /// and, apart from it, what may be shared: a reason in this program's
    /// own words, and figures (doctor_export.rs). A new check must say
    /// both, and the second never by way of the first.
    pub fn doctor_checks(&self) -> Vec<Check> {
        let mut checks: Vec<Check> = vec![];
        let mut add = |name: &str, ok: bool, required: bool, detail: String, shared: Shared| {
            checks.push(Check {
                name: name.to_string(),
                ok,
                required,
                detail,
                shared,
            });
        };
        add(
            "daemon",
            true,
            true,
            format!(
                "spandeckd {} running as pid {}",
                crate::daemon::VERSION,
                std::process::id()
            ),
            Shared::new("daemon", "running"),
        );
        let schema = self.db.schema_version();
        add(
            "database",
            schema == Db::LATEST_SCHEMA,
            true,
            format!("schema {schema} of {}", Db::LATEST_SCHEMA),
            Shared::new(
                "database",
                if schema == Db::LATEST_SCHEMA {
                    "its schema is the newest"
                } else {
                    "its schema is not the one this version works with"
                },
            )
            .with("schema", Figure::number(schema.into()))
            .with("newest", Figure::number(Db::LATEST_SCHEMA.into())),
        );
        if codex_sandbox_blocked(&self.home) {
            add(
                "Codex sandbox",
                false,
                false,
                "Codex cannot run commands here: this system blocks the sandbox Codex uses. Run `spandeck doctor --fix` once (it asks for your password)".into(),
                Shared::new(
                    "Codex sandbox",
                    "this system blocks the sandbox Codex uses, and `spandeck doctor --fix` has not been run",
                ),
            );
        }
        let service = service_installed(&self.home);
        // Without the login service: a line in the user's crontab (what
        // `spandeck link add` puts there where a user's service cannot
        // outlive a logout), or a link that starts the station when the
        // near side connects. Which one is in force is said.
        // Asked only of a station a link has reached: no other station
        // runs anything new for this line.
        let linked = !service && self.db.kv_get("link.attached").is_some();
        let cron = linked && self.starts_from_crontab();
        let by_link = linked && !cron;
        add(
            "service",
            service || cron,
            false,
            if service {
                "spandeckd starts at login".into()
            } else if cron {
                "spandeckd starts when this machine starts, from a line in your crontab (`@reboot`)"
                    .into()
            } else if by_link {
                "spandeckd does not start by itself: after a reboot this station is down until a link connects, which starts it. Where the machine ends a user's programs at logout, it also ends when the last ssh session does. `spandeck link add`, run again where the link is from, sets up start at login where the machine allows it".into()
            } else {
                "spandeckd does not start at login: after a reboot this station stays down until someone starts it. Run `spandeck service --install`".into()
            },
            Shared::new(
                "service",
                if service {
                    "starts at login"
                } else if cron {
                    "starts when the machine starts, from the user's crontab"
                } else if by_link {
                    "does not start by itself: a link starts it when it connects"
                } else {
                    "does not start at login (`spandeck service --install` was not run)"
                },
            ),
        );
        // Who writes into the agents' own settings under the home folder.
        let owns = self.owns_agent_home();
        let without = self.antigravity_without_tools();
        add(
            "agent settings",
            without.is_none()
                || self
                    .agent_probe(AgentKind::Antigravity, std::time::Duration::from_secs(600))
                    .path
                    .is_none(),
            false,
            if owns {
                "this station keeps spandeck's part of the agent settings in your home folder (Antigravity's plugin, skills, `spandeck integration install`)".into()
            } else {
                format!(
                    "{}. Claude Code, Codex and OpenCode panes get spandeck's tools on their own command line all the same; Codex's hooks and skills from the agent setup are not installed by it; Antigravity panes {}",
                    self.not_owning_words(),
                    if without.is_some() {
                        "start WITHOUT spandeck's tools, because Antigravity loads them only from a plugin in your home folder and there is none"
                    } else {
                        "use the plugin the station of this account put there"
                    }
                )
            },
            Shared::new(
                "agent settings",
                if owns {
                    "this station keeps spandeck's part of the agent settings in the home folder"
                } else if without.is_some() {
                    "not this station's to write (it is not the one that starts at login from the usual folder), and no Antigravity plugin is there: Antigravity panes start without spandeck's tools"
                } else {
                    "not this station's to write (it is not the one that starts at login from the usual folder)"
                },
            ),
        );
        // Asked without a terminal and given three seconds: on a Mac a
        // program asked its version from the daemon once never returned, and
        // the station check hung with it. It is not killed, and not answering
        // is not the same as not being there.
        let git = self.run_captured(
            &["git".to_string(), "--version".to_string()],
            std::time::Duration::from_secs(3),
        );
        let (git_ok, git_detail, git_shared) = match git.ended {
            Ended::Exited { ok: true } => (
                true,
                git.text.lines().next().unwrap_or("").trim().to_string(),
                Shared::new("git", "installed, and it answers").with_some(
                    "version",
                    spandeck_agents::catalogue::parse_version(&git.text)
                        .and_then(|v| Figure::version(&v)),
                ),
            ),
            Ended::NotRun { missing: true } => (
                false,
                "git is not installed: worktrees, checkpoints and sign-offs need it".into(),
                Shared::new("git", "not installed"),
            ),
            Ended::NoAnswer => (
                true,
                "git is installed but did not answer `git --version` within 3 seconds, so whether it works is not known".into(),
                Shared::new("git", "installed, but it did not say its version within 3 seconds"),
            ),
            Ended::Exited { ok: false } | Ended::NotRun { .. } => (
                false,
                format!(
                    "git is installed but does not start: {}",
                    spandeck_agents::catalogue::error_line(&git.text).unwrap_or_default()
                ),
                Shared::new("git", "installed, but it does not start (its error is left out)"),
            ),
        };
        add("git", git_ok, true, git_detail, git_shared);

        let me = self.fleet.tailnet_self();
        // A machine with no Tailscale program at all, at a station that
        // does not look for stations through it (`discovery = false`) or
        // reaches them over links: nothing is wrong, and it is not said
        // as if something were.
        let links = self.has_links();
        let not_used =
            me.is_none() && (!self.cfg.discovery || links) && !crate::fleet::has_tailscale();
        add(
            "tailscale",
            me.is_some() || not_used,
            false,
            match &me {
                Some(m) => format!(
                    "logged in as {} ({})",
                    m.login,
                    m.ips.first().cloned().unwrap_or_default()
                ),
                None if not_used && links => {
                    "not installed, and not needed: this station reaches others over links (`spandeck link list`)"
                        .into()
                }
                None if not_used => {
                    "not installed, and not needed: discovery is off".into()
                }
                None => {
                    "Tailscale is not running or not logged in: this station cannot see the fleet"
                        .into()
                }
            },
            Shared::new(
                "tailscale",
                match &me {
                    Some(_) => "signed in (the account and the address are left out)",
                    None if not_used && links => {
                        "not installed, and not needed: this station reaches others over links"
                    }
                    None if not_used => "not installed, and not needed: discovery is off",
                    None => "not running, or not signed in",
                },
            ),
        );
        // This machine's Tailscale key: when it lapses the station drops off
        // the tailnet, and nothing else says so beforehand.
        if let Some(t) = self.tailnet.get() {
            let now = crate::paths::now_ms();
            if let Some(me) = t.devices.iter().find(|d| d.me) {
                let (ok, detail, shared) = match me.expires_ms {
                    None => (
                        true,
                        "this machine's key never expires".to_string(),
                        Shared::new("tailscale key", "this machine's key never expires"),
                    ),
                    Some(e) if me.expired || e <= now => (
                        false,
                        format!("this machine's key expired on {} (UTC): sign in to Tailscale again here", crate::tailnet::utc_date(e)),
                        Shared::new("tailscale key", "this machine's key has expired"),
                    ),
                    Some(e) => {
                        let days = crate::tailnet::days_left(e, now);
                        (
                            days > 14,
                            format!(
                                "this machine's key expires in {days} day{} (on {}, UTC){}",
                                if days == 1 { "" } else { "s" },
                                crate::tailnet::utc_date(e),
                                if days > 14 { "" } else { ": sign in to Tailscale again here, or choose \"Disable key expiry\" for it in Tailscale's admin console" }
                            ),
                            Shared::new("tailscale key", "this machine's key expires")
                                .with("days left", Figure::number(days)),
                        )
                    }
                };
                add("tailscale key", ok, false, detail, shared);
            }
        }
        // Stations whose clocks are far from this one's: past two minutes
        // their calls are refused, and they list each other as unreachable.
        for p in self.fleet.peers() {
            let Some(c) = self.perf.clock_of(&p.station) else {
                continue;
            };
            if c.diff_ms.unsigned_abs() < 30_000 {
                continue;
            }
            let words = crate::perf::clock_words(c.diff_ms);
            let which = if c.diff_ms > 0 { "ahead of" } else { "behind" };
            add(
                &format!("clock ({})", p.station),
                !c.refused(),
                false,
                if c.refused() {
                    format!("{}'s clock is {words} {which} this station's: calls between them are refused (the limit is 2 minutes), so each lists the other as unreachable. Set both clocks from the network", p.station)
                } else {
                    format!("{}'s clock is {words} {which} this station's: past 2 minutes, calls between them are refused", p.station)
                },
                // Which station is not said: its name is the owner's.
                Shared::new(
                    "clock (another station)",
                    if c.refused() {
                        "its clock is too far from this station's: calls between them are refused (the limit is 2 minutes)"
                    } else {
                        "its clock is far from this station's: past 2 minutes, calls between them are refused"
                    },
                )
                .with(
                    if c.diff_ms > 0 { "seconds ahead" } else { "seconds behind" },
                    Figure::number((c.diff_ms / 1000).abs()),
                ),
            );
        }
        let web = self.web_addrs.lock().unwrap().clone();
        add(
            "control deck",
            !web.is_empty(),
            false,
            if web.is_empty() {
                "the web listener is not running".into()
            } else {
                format!("serving on {}", web.join(", "))
            },
            if web.is_empty() {
                Shared::new("control deck", "the web listener is not running")
            } else {
                Shared::new("control deck", "serving, at addresses that are left out")
                    .with("count", Figure::number(web.len() as i64))
            },
        );
        // The deck over HTTPS (https.rs): whether, until when, and if
        // not, what turns it on. Never a fault of the station: everything
        // works over HTTP without it.
        let https = self.https_view();
        let text = |k: &str| https[k].as_str().unwrap_or_default().to_string();
        let days = https["days_left"].as_i64();
        // Its certificate is Tailscale's: on a machine that has no
        // Tailscale and does not need it (above), having none is no more
        // a fault than that.
        let no_need = not_used && !matches!(text("state").as_str(), "on" | "off" | "starting");
        add(
            "secure deck (HTTPS)",
            match text("state").as_str() {
                "on" => days.is_none_or(|d| d >= crate::https::WARN_BELOW_DAYS),
                "off" | "starting" => true,
                _ => no_need,
            },
            false,
            match text("state").as_str() {
                _ if no_need => "not on, and not needed: its certificate would be Tailscale's, which this machine does not have. The deck works over HTTP, and a browser on this machine counts `localhost` as secure".to_string(),
                "on" => format!(
                    "serving https://{}:{}{}{}",
                    text("name"),
                    https["port"],
                    match days {
                        Some(d) if d < 0 => "; its certificate has run out".to_string(),
                        Some(d) => format!("; its certificate is good for {d} more days"),
                        None => String::new(),
                    },
                    if text("why").is_empty() { String::new() } else { format!(" ({})", text("why")) },
                ),
                "off" => format!("off: {}", text("why")),
                "starting" => "being asked for".to_string(),
                "needs_operator" => format!("not on: {}. In the Control Deck, open this station's menu and choose \"Turn on secure access (HTTPS)\": it asks for your password on this machine once. The deck works over HTTP meanwhile", text("why")),
                _ => format!("not on: {}. The deck works over HTTP meanwhile", text("why")),
            },
            // The state is one of a fixed few (https.rs); why, as the
            // station was told it, is left out.
            Shared::new(
                "secure deck (HTTPS)",
                match text("state").as_str() {
                    _ if no_need => "not on, and not needed: this machine has no Tailscale",
                    "on" if days.is_some_and(|d| d < 0) => "on; its certificate has run out",
                    "on" => "on",
                    "off" => "turned off",
                    "starting" => "being asked for",
                    "needs_operator" => "not on: Tailscale gives this machine's certificate only to an administrator or to a user it was told to trust",
                    "not_enabled" => "not on: HTTPS certificates are not switched on for the Tailscale network",
                    "no_tailscale" => "not on: Tailscale is not answering on this machine",
                    "error" => "not on: asking for its certificate failed (the error is left out)",
                    _ => "not on",
                },
            )
            .with_some(
                "days left",
                days.filter(|d| *d >= 0 && text("state") == "on")
                    .map(Figure::number),
            ),
        );

        // `[pane_env]`: by name. With none, no line.
        if let Some((ok, words)) = self.pane_env_words() {
            add(
                "pane environment",
                ok,
                false,
                words,
                Shared::new(
                    "pane environment",
                    if ok {
                        "[pane_env] is set for panes (its names and values are left out)"
                    } else {
                        "some of [pane_env] could not be used and was left out of panes (its names and values are left out)"
                    },
                ),
            );
        }
        // What an agent has from the owner's shell (`shell_env`).
        if let Some((ok, words)) = self.shell_env_words() {
            add(
                "shell environment",
                ok,
                false,
                words,
                Shared::new(
                    "shell environment",
                    if ok {
                        "the shell answered: agents start with what it sets (which is left out)"
                    } else {
                        "the shell did not answer, or its answer could not be used: agents start with the station's own variables"
                    },
                ),
            );
        }

        for kind in spandeck_agents::catalogue::all().iter().map(|p| p.kind) {
            let program = self
                .agent_program(kind)
                .unwrap_or_else(|| kind.as_str().to_string());
            let probe = self.agent_probe(kind, std::time::Duration::from_secs(60));
            let at = probe
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            add(
                &format!("{} installed", kind.display()),
                matches!(probe.health, Health::Ok | Health::NoAnswer),
                false,
                match (probe.health, &probe.version) {
                    (Health::Ok, Some(v)) => format!("{v} at {at}"),
                    (Health::Ok, None) => {
                        format!("{at} (it answered, but its version could not be read)")
                    }
                    (Health::Missing, _) => format!(
                        "not installed (there is no `{program}` in the folders spandeck looks in); a pane started for it installs it first"
                    ),
                    (Health::Broken, _) => format!(
                        "installed at {at} but it does not start: {}. A pane started for it offers to reinstall it, or use Reinstall under Agent programs in the Control Deck",
                        probe.problem.clone().unwrap_or_default()
                    ),
                    (Health::NoAnswer, _) => format!(
                        "installed at {at}; it did not answer when asked its version within {} seconds, so whether it works is not known",
                        crate::agents::VERSION_LIMIT.as_secs()
                    ),
                },
                Shared::named(
                    kind.display(),
                    " installed",
                    match (probe.health, &probe.version) {
                        (Health::Ok, Some(_)) => "installed, and it answers",
                        (Health::Ok, None) => {
                            "installed, and it answers; its version could not be read"
                        }
                        (Health::Missing, _) => "not installed",
                        (Health::Broken, _) => {
                            "installed, but it does not start (its error is left out)"
                        }
                        (Health::NoAnswer, _) => {
                            "installed, but it did not say its version in time"
                        }
                    },
                )
                .with_some(
                    "version",
                    probe.version.as_deref().and_then(Figure::version),
                )
                .with_some(
                    "at",
                    probe.path.as_ref().map(|p| Figure::place(p, &self.home)),
                ),
            );
            // Antigravity has no hooks to install: what `integration
            // install` adds for it is allow rules for spandeck's mail
            // tools. Said, never counted as a fault: it is the owner's
            // choice whether Antigravity asks.
            if kind == AgentKind::Antigravity {
                if let Ok(st) = install::status(kind, &self.home) {
                    let rules = st.installed;
                    add(
                        "Antigravity mail tools",
                        true,
                        false,
                        st.note.unwrap_or_default(),
                        Shared::new(
                            "Antigravity mail tools",
                            if rules {
                                "allow rules for spandeck's mail tools are in Antigravity's settings"
                            } else {
                                "no allow rules for spandeck's mail tools: Antigravity asks before each call"
                            },
                        ),
                    );
                }
                continue;
            }
            if let Ok(st) = install::status(kind, &self.home) {
                let detail = match (st.installed, st.outdated, kind) {
                    (true, true, _) => format!("hooks installed but out of date (v{}): a rule check is cut off after 10 seconds. Run `spandeck integration install {}`{}", st.version.unwrap_or(0), kind.as_str(), if kind == AgentKind::Codex { ", then trust the hooks again in Codex with /hooks" } else { "" }),
                    (true, false, _) => format!("hooks installed (v{}){}{}", st.version.unwrap_or(0), st.note.map(|n| format!("; {n}")).unwrap_or_default(), if kind == AgentKind::Codex { self.hooks_trust_doctor_words() } else { String::new() }),
                    (false, _, AgentKind::Claude) => "not installed globally; panes spandeck starts are hooked at launch anyway".to_string(),
                    (false, _, _) if !owns => "not installed, and not this station's to install (see agent settings): Codex's state is read from its screen".to_string(),
                    (false, _, _) => "not installed: run `spandeck integration install codex`, then trust the hooks in Codex with /hooks".to_string(),
                };
                let shared = Shared::named(
                    kind.display(),
                    " hooks",
                    match (st.installed, st.outdated, kind) {
                        (true, true, _) => "installed, but out of date",
                        (true, false, _) => "installed",
                        (false, _, AgentKind::Claude) => {
                            "not installed globally; panes spandeck starts are hooked at launch"
                        }
                        (false, _, _) if !owns => {
                            "not installed, and not this station's to install (see agent settings)"
                        }
                        (false, _, _) => "not installed",
                    },
                )
                .with_some(
                    "hooks version",
                    st.version
                        .filter(|_| st.installed)
                        .map(|v| Figure::number(v.into())),
                );
                add(
                    &format!("{} hooks", kind.display()),
                    st.installed && !st.outdated
                        || ((kind == AgentKind::Claude || !owns) && !st.installed),
                    false,
                    detail,
                    shared,
                );
            }
        }
        // The vault, as the last check left it (`vault.check` asks again).
        let vault = self.vault_view();
        let url = vault["url"].as_str().unwrap_or("");
        let broken = vault["checks"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["ok"] == json!(false));
        let broken_words = broken.and_then(|c| c["detail"].as_str()).unwrap_or("");
        let (ok, detail, why) = match vault["health"].as_str().unwrap_or("") {
            "off" => (
                true,
                "turned off in the config".to_string(),
                "turned off in the config",
            ),
            "none" => (
                true,
                "no AgentVault found on your tailnet (spandeck works without one)".to_string(),
                "no AgentVault was found (spandeck works without one)",
            ),
            "ok" => (
                true,
                format!("connected to {url}; agents can use your keys through it"),
                "connected (where is left out)",
            ),
            "not_connected" => (
                false,
                format!("AgentVault found at {url}, and this station is not connected to it: connect it in the Control Deck, under Vault"),
                "an AgentVault was found, and this station is not connected to it",
            ),
            // Which link of the chain, by the id the vault's own check
            // gives it (vault.rs); what it said is left out.
            "problem" => (
                false,
                broken_words.to_string(),
                match broken.and_then(|c| c["id"].as_str()).unwrap_or("") {
                    "address" => "a problem: nothing answers at the vault's address, or the vault has moved",
                    "lock" => "a problem: the vault is locked",
                    "token" => "a problem: the vault does not take this station's token as it is",
                    "keys" => "a problem: the vault's list of keys could not be read",
                    "panes" => "a problem: panes lack what they need to reach the vault",
                    _ => "a problem (which is left out)",
                },
            ),
            _ => (true, "not checked yet".to_string(), "not checked yet"),
        };
        add("vault", ok, false, detail, Shared::new("vault", why));

        let keep = self
            .cfg
            .keep_awake_cmd
            .clone()
            .map(|c| c.first().cloned().unwrap_or_default())
            .unwrap_or_else(|| {
                spandeck_terminal::sys::keep_awake_cmd(&self.exe)
                    .first()
                    .cloned()
                    .unwrap_or_default()
            });
        // On Windows the default is spandeck itself, found by its path.
        let found = self.find_program(&keep).is_some();
        add(
            "keep-awake",
            found || !self.cfg.keep_awake,
            false,
            if found {
                format!("{keep} available")
            } else {
                format!("{keep} not found: the station may sleep while agents work")
            },
            Shared::new(
                "keep-awake",
                if found {
                    "its program is there"
                } else if self.cfg.keep_awake {
                    "its program was not found: the station may sleep while agents work"
                } else {
                    "its program was not found, and keeping awake is turned off"
                },
            ),
        );
        checks
    }
}

/// `station.doctor`'s answer: the checks as the owner reads them.
pub fn doctor_json(station: &str, checks: &[Check]) -> Value {
    json!({
        "ok": crate::doctor_export::passes(checks),
        "station": station,
        "checks": checks.iter().map(Check::json).collect::<Vec<_>>(),
    })
}

/// Whether this station is set to start spandeckd at login.
pub fn service_installed(home: &std::path::Path) -> bool {
    service_definition(std::path::Path::new("spandeck"), home)
        .0
        .exists()
}

/// How to undo `spandeck service --install` on this kind of machine.
pub struct ServiceRemoval {
    /// The definition `service --install` wrote. Deleted after `before`.
    pub file: std::path::PathBuf,
    /// Shell lines that turn the login service off while its file exists.
    pub before: Vec<String>,
    /// Shell lines for after the file is gone.
    pub after: Vec<String>,
    /// A line that may end the daemon itself, so it is run last, detached.
    pub last: Vec<String>,
}

/// Stop spandeckd starting at login: the reverse of `service_definition`.
/// Nothing here stops the daemon that is running, except `last` on macOS,
/// where taking the job out of launchd ends it. On Linux and Windows the
/// daemon then ends by itself with success, which neither restarts.
pub fn service_removal(home: &std::path::Path) -> ServiceRemoval {
    let (file, _, _) = service_definition(std::path::Path::new("spandeck"), home);
    let line = |s: &str| vec![s.to_string()];
    let (before, after, last) = if spandeck_terminal::sys::WINDOWS {
        (
            line(&format!("schtasks.exe /Delete /TN {WINDOWS_TASK} /F")),
            vec![],
            vec![],
        )
    } else if cfg!(target_os = "macos") {
        (
            vec![],
            vec![],
            line("launchctl bootout gui/$(id -u)/dev.spandeck.spandeckd"),
        )
    } else {
        (
            line("systemctl --user disable spandeckd"),
            line("systemctl --user daemon-reload"),
            vec![],
        )
    };
    ServiceRemoval {
        file,
        before,
        after,
        last,
    }
}

/// The name of the Scheduled Task that starts spandeckd at log on (Windows).
pub const WINDOWS_TASK: &str = "spandeckd";

/// Windows: a per-user Scheduled Task that runs at log on. The file is the
/// PowerShell script that registers it; running it is the enable step.
/// A Windows Service is not used: it would run without the user's profile,
/// PATH and the agents' logins. The task runs `spandeckd.exe`, which starts
/// the daemon with no console window; without it (a build from source that
/// did not install it) the task runs `spandeck.exe daemon` in a window.
fn windows_task_definition(
    exe: &std::path::Path,
    home: &std::path::Path,
) -> (std::path::PathBuf, String, String) {
    let (_, config) = spandeck_terminal::sys::default_dirs(home);
    let path = config.join("start-at-login.ps1");
    let quote = |p: &std::path::Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
    let launcher = exe.with_file_name("spandeckd.exe");
    let action = if launcher.is_file() {
        format!("New-ScheduledTaskAction -Execute {}", quote(&launcher))
    } else {
        format!(
            "New-ScheduledTaskAction -Execute {} -Argument 'daemon'",
            quote(exe)
        )
    };
    let body = format!(
        r#"# Written by `spandeck service --install`. Registers the task that starts
# spandeckd when you log on. Run it again after moving spandeck.
$ErrorActionPreference = 'Stop'
$me = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
$action = {action}
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $me
# No time limit (the default stops a task after three days), start again if
# it fails, and do not stop for a laptop on battery.
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 5 -RestartInterval (New-TimeSpan -Minutes 1) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew
$principal = New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName '{WINDOWS_TASK}' -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Description 'spandeck daemon' -Force | Out-Null
Start-ScheduledTask -TaskName '{WINDOWS_TASK}'
"#
    );
    let enable = format!(
        "powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"",
        path.display()
    );
    (path, body, enable)
}

/// A systemd user unit (Linux), launchd agent (macOS) or Scheduled Task
/// (Windows) that starts spandeckd at login: where its definition is
/// written, the definition, and the command that turns it on.
pub fn service_definition(
    exe: &std::path::Path,
    home: &std::path::Path,
) -> (std::path::PathBuf, String, String) {
    if spandeck_terminal::sys::WINDOWS {
        return windows_task_definition(exe, home);
    }
    // A login service starts with a bare PATH. Give it the one the user has
    // now, so the daemon finds the agent programs (`claude`, `codex`) they do.
    let mut dirs: Vec<String> = vec![home.join(".local/bin").display().to_string()];
    if let Some(dir) = exe.parent().filter(|d| !d.as_os_str().is_empty()) {
        dirs.push(dir.display().to_string());
    }
    dirs.extend(
        std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .map(String::from),
    );
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| {
        d.starts_with('/') && !d.contains(['"', '<', '>', '&', '\n', '%']) && seen.insert(d.clone())
    });
    for d in ["/usr/local/bin", "/usr/bin", "/bin"] {
        if seen.insert(d.to_string()) {
            dirs.push(d.to_string());
        }
    }
    let search = dirs.join(":");
    let exe = exe.display();
    if cfg!(target_os = "macos") {
        let path = home.join("Library/LaunchAgents/dev.spandeck.spandeckd.plist");
        let body = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>dev.spandeck.spandeckd</string>
  <key>ProgramArguments</key><array><string>{exe}</string><string>daemon</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>{search}</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
</dict></plist>
"#
        );
        let enable = format!("launchctl bootstrap gui/$(id -u) {}", path.display());
        (path, body, enable)
    } else {
        let path = home.join(".config/systemd/user/spandeckd.service");
        let body = format!(
            "[Unit]\nDescription=spandeck daemon\nAfter=network-online.target\n\n[Service]\nEnvironment=\"PATH={search}\"\nExecStart={exe} daemon\nRestart=on-failure\nRestartSec=2\n# An upgrade replaces the process image in place; do not kill panes with it.\nKillMode=process\n\n[Install]\nWantedBy=default.target\n"
        );
        (path, body, "systemctl --user daemon-reload && systemctl --user enable --now spandeckd && loginctl enable-linger $USER".to_string())
    }
}

/// Where the profile that lets Codex's sandbox work is installed.
pub const CODEX_SANDBOX_PROFILE_PATH: &str = "/etc/apparmor.d/spandeck-codex-bwrap";

/// AppArmor profiles for bubblewrap, the program Codex builds its sandbox
/// with: the system's copy, which Codex uses when there is one, and Codex's own.
pub const CODEX_SANDBOX_PROFILE: &str = r#"# Installed by `spandeck doctor --fix`. Version 2.
# Codex runs each command in a sandbox built with bubblewrap. Ubuntu stops
# unprivileged programs from setting up such a sandbox unless a profile allows
# it. These allow it for bubblewrap only: the system's copy, which Codex uses
# when it is installed, and the copy that ships with Codex.
abi <abi/4.0>,
include <tunables/global>

profile spandeck-bwrap /usr/bin/bwrap flags=(unconfined) {
  userns,
}

profile spandeck-codex-bwrap /home/*/.codex/packages/*/releases/*/codex-resources/bwrap flags=(unconfined) {
  userns,
}
"#;

/// On Ubuntu 23.10 and later, Codex cannot run any command until its sandbox
/// program is allowed to use user namespaces. True when that is the case
/// here and the fix has not been installed. It needs root, once.
pub fn codex_sandbox_blocked(home: &std::path::Path) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let restricted =
        std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns")
            .is_ok_and(|v| v.trim() == "1");
    // An older version of the profile covered only Codex's own copy, which
    // Codex does not use when the system has one: that still counts as blocked.
    let installed = std::fs::read_to_string(CODEX_SANDBOX_PROFILE_PATH).unwrap_or_default();
    restricted && home.join(".codex/packages").is_dir() && installed != CODEX_SANDBOX_PROFILE
}
