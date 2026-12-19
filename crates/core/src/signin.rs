//! A CLI's request to open its authorization page. An offer is data, never
//! authority to navigate. Only the owner can read it or start a browser.
use crate::daemon::{invalid, Caller, Daemon, Result, SpawnOpts};
use crate::paths::{new_id, now_ms, Paths};
use reqwest::Url;
use serde_json::{json, Value};
use spandeck_agents::AgentKind;
use spandeck_terminal::sys;

const LIFE: u64 = 600_000;
pub(crate) const PRIVATE: &str = "SPANDECK_PRIVATE_BROWSER";

pub(crate) struct Offer {
    pub id: String,
    url: String,
    until: u64,
}

impl Offer {
    pub fn live(&self) -> bool {
        self.until > now_ms()
    }
}

// Only a provider's authorization endpoint with its ordinary local return.
// In particular, a program cannot ask the station browser to visit an
// arbitrary address on the station's network.
fn provider(raw: &str) -> Option<AgentKind> {
    if raw.len() > 16384 || raw.chars().any(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let (agent, path) = match (url.host_str()?, url.path()) {
        ("claude.com" | "claude.ai", "/cai/oauth/authorize" | "/oauth/authorize")
        | ("console.anthropic.com" | "platform.claude.com", "/oauth/authorize") => {
            (AgentKind::Claude, "/callback")
        }
        ("auth.openai.com", "/oauth/authorize") => (AgentKind::Codex, "/auth/callback"),
        _ => return None,
    };
    let mut redirects = url.query_pairs().filter(|(k, _)| k == "redirect_uri");
    let callback = Url::parse(&redirects.next()?.1).ok()?;
    (redirects.next().is_none()
        && callback.scheme() == "http"
        && matches!(
            callback.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        )
        && callback.port().is_some_and(|port| port > 0)
        && callback.username().is_empty()
        && callback.password().is_none()
        && callback.path() == path)
        .then_some(agent)
}

impl Daemon {
    pub(crate) fn signin_env(&self, agent: AgentKind, env: &mut Vec<(String, String)>) {
        if !self.browser_can()
            || !matches!(agent, AgentKind::Claude | AgentKind::Codex)
            || env.iter().any(|(key, _)| key == "BROWSER")
            || std::env::var_os("BROWSER").is_some()
        {
            return;
        }
        // A path with no shell arguments works with the launchers of both CLIs.
        let link = self.paths.state_dir.join("spandeck-open");
        if std::fs::read_link(&link).ok().as_ref() != Some(&self.exe)
            && sys::symlink(&self.exe, &link).is_err()
        {
            return;
        }
        env.push(("BROWSER".into(), link.display().to_string()));
    }

    // Also runs after a live upgrade, even if the device disappeared
    // without closing its window. No timers or history per login attempt.
    pub(crate) fn expire_signins(&self) {
        let now = now_ms();
        for pane in self.list_panes() {
            let (ended, expired) = {
                let m = pane.meta.lock().unwrap();
                (
                    m.exit.is_some(),
                    m.browser
                        && now.saturating_sub(m.created_ms) >= LIFE
                        && m.spec.env.iter().any(|(k, _)| k == PRIVATE),
                )
            };
            if expired {
                let _ = self.close(&pane.id, "sign-in expired");
                continue;
            }
            let mut slot = pane.signin.lock().unwrap();
            if slot.as_ref().is_some_and(|o| ended || !o.live()) {
                *slot = None;
                drop(slot);
                self.emit("pane.updated", Some(&pane.id), None, json!({}));
            }
        }
    }

    pub(crate) fn signin_offer(&self, caller: &Caller, raw: &str) -> Result<Value> {
        let pane = self.pane(
            caller
                .pane
                .as_deref()
                .ok_or_else(|| invalid("A pane must request sign-in"))?,
        )?;
        let m = pane.meta();
        if m.exit.is_some() || provider(raw) != Some(m.agent) {
            return Err(invalid("Unsupported sign-in request"));
        }
        *pane.signin.lock().unwrap() = Some(Offer {
            id: new_id("login"),
            url: raw.into(),
            until: now_ms() + LIFE,
        });
        self.emit("pane.updated", Some(&pane.id), None, json!({}));
        Ok(json!({"ok":true}))
    }

    pub(crate) fn signin_request(&self, id: &str, ticket: &str, action: &str) -> Result<Value> {
        let pane = self.pane(id)?;
        let m = pane.meta();
        let mut slot = pane.signin.lock().unwrap();
        let Some(offer) = slot
            .as_ref()
            .filter(|o| o.live() && o.id == ticket && m.exit.is_none())
        else {
            return Err(invalid(
                "Sign-in expired. Start sign-in again in this agent.",
            ));
        };
        match action {
            "get" => Ok(json!({"url":offer.url})),
            "dismiss" => {
                *slot = None;
                drop(slot);
                self.emit("pane.updated", Some(id), None, json!({}));
                Ok(json!({"ok":true}))
            }
            "open" => {
                drop(slot);
                // Start blank. Never put a login URL into a saved spawn spec.
                let web = self.spawn_pane(SpawnOpts {
                    browser: true,
                    env: vec![(PRIVATE.into(), "1".into())],
                    ..Default::default()
                })?;
                Ok(json!({"id":web.id}))
            }
            _ => Err(invalid("Unknown sign-in action")),
        }
    }
}

/// Entry point for the browser launcher inherited by an agent. Do not write
/// a URL to stdout, stderr, the station log or a temporary file.
pub fn launch(raw: &str) -> bool {
    if provider(raw).is_some() {
        return crate::client::Client::from_env(&Paths::from_env())
            .and_then(|mut c| c.call("signin.offer", json!({"url":raw})))
            .is_ok();
    }
    // Preserve normal browser launches. Don't let xdg-open invoke us again.
    if !Url::parse(raw).is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "file")) {
        return false;
    }
    std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .env_remove("BROWSER")
    .arg(raw)
    .status()
    .is_ok_and(|s| s.success())
}
