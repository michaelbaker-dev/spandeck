//! Local models: the model servers on this station's own machine, and an
//! OpenCode pane configured for them by itself (issue #3, the owner,
//! 5 Dec 2026: "can spandeck see what endpoints exists so it can configure
//! opencode panel to the right machine? ... think about this so its
//! automatic").
//!
//! A station asks its own machine, once a minute, on the ports model
//! servers use and at any address its config names: `GET <base>/models`,
//! the list every OpenAI-compatible server gives (LM Studio, vLLM, oMLX,
//! Ollama, llama.cpp). LM Studio and vLLM also say each model's context
//! window, which is taken where it is said and never guessed. The same
//! port is asked independently at the station's own Tailscale address.
//! Only models advertised there can be used from other stations.
//!
//! Nothing but this machine is asked unless the owner names an address,
//! nothing is asked through a proxy, no key is stored or sent, and a
//! model server's settings are never changed. What a server says (ids,
//! names) is data: cleaned, cut short, and an id is used only if it is
//! made of what model ids are made of.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::daemon::Daemon;
use crate::paths::now_ms;

/// `[local_models]` in a station's config.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalModelsConfig {
    /// Ask the usual ports on this machine. False: only `endpoints`.
    pub discover: bool,
    /// Other addresses to ask, each the base of an OpenAI-compatible API
    /// (`http://127.0.0.1:9000/v1`).
    pub endpoints: Vec<String>,
    /// Work out the largest window each LM Studio model can be loaded
    /// with in the memory that is free, and load the model an OpenCode
    /// pane starts with at that size. False: neither.
    pub fit: bool,
}

impl Default for LocalModelsConfig {
    fn default() -> Self {
        LocalModelsConfig {
            discover: true,
            endpoints: vec![],
            fit: true,
        }
    }
}

/// The largest window found to fit for one model, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub context: u64,
    /// What LM Studio estimated it needs at that window, in bytes.
    pub needs: u64,
    /// The memory that was free when it was worked out.
    pub free: u64,
    pub at_ms: u64,
    /// LM Studio's estimate could not be had (its command failed, or
    /// said something else): nothing is known, and nothing is said.
    pub unknown: bool,
}

/// How long a fit is kept before it is worked out again.
const FIT_KEEP_MS: u64 = 30 * 60 * 1000;
/// Of the memory that is free, how much a model may be given: the rest
/// is for what the machine does besides.
const FIT_SHARE: f64 = 0.92;
/// The smallest window worth loading a model for an agent with.
const FIT_LEAST: u64 = 8192;

/// What `lms load --estimate-only` printed: the memory the model needs
/// at that window, in bytes, and whether LM Studio's own guardrails let
/// it be loaded. `None`: not an estimate.
pub fn parse_estimate(text: &str) -> Option<(u64, bool)> {
    let line = |name: &str| {
        text.lines()
            .map(str::trim)
            .find_map(|l| l.strip_prefix(name).map(str::trim))
    };
    let said = line("Estimated Total Memory:")?;
    let mut parts = said.split_whitespace();
    let number: f64 = parts.next()?.replace(',', "").parse().ok()?;
    let unit: f64 = match parts.next()? {
        "GiB" | "GB" => 1024.0 * 1024.0 * 1024.0,
        "MiB" | "MB" => 1024.0 * 1024.0,
        "KiB" | "KB" => 1024.0,
        _ => return None,
    };
    let may = line("Estimate:").is_some_and(|l| l.contains("may be loaded"));
    Some(((number * unit) as u64, may))
}

/// The largest window, from `max` down to `FIT_LEAST`, that `fits`. It
/// is asked a handful of times: the largest first, then by halves, then
/// between the last that did not fit and the first that did. Windows are
/// whole thousands of tokens (1024s).
pub async fn largest_that_fits<F, Fut>(max: u64, mut fits: F) -> Option<(u64, u64)>
where
    F: FnMut(u64) -> Fut,
    Fut: std::future::Future<Output = Option<u64>>,
{
    let round = |n: u64| (n / 1024).max(1) * 1024;
    let max = round(max);
    if let Some(needs) = fits(max).await {
        return Some((max, needs));
    }
    // By halves, to the first that fits.
    let (mut too_big, mut ok) = (max, None);
    let mut at = round(max / 2);
    while at >= FIT_LEAST {
        match fits(at).await {
            Some(needs) => {
                ok = Some((at, needs));
                break;
            }
            None => too_big = at,
        }
        at = round(at / 2);
    }
    let (mut best, mut needs) = ok?;
    // And three steps between the two, for what the halving left out.
    for _ in 0..3 {
        let mid = round((best + too_big) / 2);
        if mid <= best || mid >= too_big {
            break;
        }
        match fits(mid).await {
            Some(n) => (best, needs) = (mid, n),
            None => too_big = mid,
        }
    }
    Some((best, needs))
}

/// Is the memory free now about what it was (within a tenth)?
pub fn same_room(now: u64, then: u64) -> bool {
    now.abs_diff(then) <= then / 10
}

/// LM Studio's own command on this machine, where it is installed.
fn lms() -> Option<std::path::PathBuf> {
    let name = match spandeck_terminal::sys::WINDOWS {
        true => "lms.exe",
        false => "lms",
    };
    let at = crate::paths::home_dir()
        .join(".lmstudio")
        .join("bin")
        .join(name);
    at.exists().then_some(at)
}

/// Run LM Studio's command and take what it printed (it prints an
/// estimate on its standard error). Nothing is asked of a person: `-y`.
async fn lms_run(args: &[String], limit: Duration) -> Option<(bool, String)> {
    let mut cmd = std::process::Command::new(lms()?);
    cmd.args(args);
    spandeck_terminal::sys::no_window(&mut cmd);
    let mut cmd = tokio::process::Command::from(cmd);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let out = tokio::time::timeout(limit, cmd.output()).await.ok()?.ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // Colours and cursor moves are not part of what it said.
    let mut plain = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(c);
        }
    }
    Some((out.status.success(), plain))
}

/// The models in what `lms ls --json` printed that are not on this
/// machine: LM Studio lists, as its own, the models of every machine it is
/// linked to, and names the machine in `deviceIdentifier` (null for its
/// own). `None`: that is not such a list.
pub fn elsewhere_of(listed: &Value) -> Option<std::collections::HashSet<String>> {
    Some(
        listed
            .as_array()?
            .iter()
            .filter(|m| !m["deviceIdentifier"].is_null())
            .filter_map(|m| m["modelKey"].as_str().map(String::from))
            .collect(),
    )
}

/// Which of LM Studio's models are on another machine, asked of its own
/// command. `None`: it did not say.
async fn lms_elsewhere() -> Option<std::collections::HashSet<String>> {
    let args = ["ls".to_string(), "--json".to_string()];
    let (ok, text) = lms_run(&args, Duration::from_secs(20)).await?;
    let from = text.find('[').filter(|_| ok)?;
    let till = text.rfind(']')?;
    elsewhere_of(&serde_json::from_str(text.get(from..=till)?).ok()?)
}

/// The ports asked on this machine, and the server usually found there.
pub const PORTS: &[(u16, &str)] = &[
    (1234, "LM Studio"),
    (11434, "Ollama"),
    (8000, "a model server"),
    (8080, "a model server"),
];

const EVERY: Duration = Duration::from_secs(60);
const ASK: Duration = Duration::from_secs(2);
const MAX_MODELS: usize = 200;

/// Is this an id a model server gives a model? Letters, digits and the
/// few marks such names use; never a space, a quote or a control.
pub fn id_ok(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/' | ':' | '@' | '+')
        })
}

/// Text from a model server, for a person: printable, and short.
fn text(v: &Value, max: usize) -> String {
    crate::link::mux::clean(v.as_str().unwrap_or(""), max)
}

fn embedding(id: &str, kind: &str) -> bool {
    let id = id.to_lowercase();
    kind.starts_with("embed") || id.contains("embed") || id.contains("rerank")
}

/// The models in what `GET <base>/models` answered (`list`), with what
/// the server's own listing adds where there is one (`more`: LM Studio's
/// `/api/v0/models`). `None`: this is not such a list, so nothing that
/// answered there is a model server.
pub fn models_of(list: &Value, more: Option<&Value>) -> Option<Vec<Value>> {
    let data = list.get("data")?.as_array()?;
    let extra = |id: &str| {
        more.and_then(|m| m.get("data"))
            .and_then(|d| d.as_array())
            .and_then(|d| d.iter().find(|x| x["id"].as_str() == Some(id)))
    };
    let mut out = vec![];
    for m in data.iter().take(MAX_MODELS) {
        let Some(id) = m["id"].as_str().filter(|id| id_ok(id)) else {
            continue;
        };
        let x = extra(id);
        let kind = x
            .and_then(|x| x["type"].as_str())
            .or_else(|| m["model_type"].as_str())
            .unwrap_or_default();
        if embedding(id, kind) {
            continue;
        }
        // The window, where the server says it: LM Studio's own listing,
        // vLLM's `max_model_len`, and what some others put in the list.
        let window = |v: &Value| v.as_u64().filter(|n| (256..=20_000_000).contains(n));
        let context = x
            .and_then(|x| window(&x["max_context_length"]))
            .or_else(|| window(&m["max_model_len"]))
            .or_else(|| window(&m["context_length"]))
            .or_else(|| window(&m["context_window"]));
        let loaded = x.and_then(|x| x["state"].as_str()).map(|s| s == "loaded");
        // The window it is loaded with now, which is what it has, whatever
        // its largest is.
        let loaded_context = x
            .filter(|_| loaded == Some(true))
            .and_then(|x| window(&x["loaded_context_length"]));
        let tools = x
            .and_then(|x| x["capabilities"].as_array())
            .map(|c| c.iter().any(|c| c == "tool_use"));
        let mut model = json!({"id": id});
        if let Some(context) = context {
            model["context"] = json!(context);
        }
        if let Some(loaded) = loaded {
            model["loaded"] = json!(loaded);
        }
        if let Some(loaded_context) = loaded_context {
            model["loaded_context"] = json!(loaded_context);
        }
        if let Some(tools) = tools {
            model["tools"] = json!(tools);
        }
        if kind == "vlm" {
            model["vision"] = json!(true);
        }
        out.push(model);
    }
    Some(out)
}

/// A name a provider may have in an agent's settings: the station's, in
/// small letters, with what is no letter or digit made a dash.
pub fn provider_name(station: &str, server: &str, alone: bool) -> String {
    let plain = |s: &str| {
        let mut out = String::new();
        for c in s.chars() {
            match c {
                c if c.is_ascii_alphanumeric() => out.push(c.to_ascii_lowercase()),
                _ if !out.ends_with('-') => out.push('-'),
                _ => {}
            }
        }
        out.trim_matches('-').to_string()
    };
    match alone {
        true => plain(station),
        false => format!("{}-{}", plain(station), plain(server)),
    }
}

/// How much a model may answer with, given its window: a quarter of it,
/// and 32,768 tokens at most. (OpenCode wants both numbers.)
fn output_limit(context: u64) -> u64 {
    (context / 4).clamp(1024, 32_768)
}

/// The `provider` part of OpenCode's settings for a pane on `station`:
/// one provider for each model server it can reach. `own`: what this
/// station found (`local_models` of its own `station.info`); `others`:
/// each other station's name and the same of theirs. Only a server
/// answering on the tailnet is usable from another station.
pub fn opencode_providers(station: &str, own: &Value, others: &[(String, Value)]) -> Value {
    let mut providers = serde_json::Map::new();
    let mut add = |at: &str, found: &Value, mine: bool| {
        let servers: Vec<&Value> = found["servers"]
            .as_array()
            .map(|s| s.iter().collect())
            .unwrap_or_default();
        let usable: Vec<&Value> = servers
            .into_iter()
            .filter(|s| mine || s["fleet_url"].is_string())
            .collect();
        let alone = usable.len() == 1;
        for s in usable {
            let base = match mine {
                true => s["url"].as_str(),
                false => s["fleet_url"].as_str(),
            };
            let Some(base) = base.filter(|b| b.starts_with("http://") || b.starts_with("https://"))
            else {
                continue;
            };
            let server = text(&s["server"], 40);
            let mut models = serde_json::Map::new();
            for m in s["models"].as_array().into_iter().flatten() {
                let Some(id) = m["id"].as_str().filter(|id| id_ok(id)) else {
                    continue;
                };
                let mut model = json!({"name": id});
                if m["vision"] == true {
                    model["attachment"] = json!(true);
                    model["modalities"] = json!({"input":["text","image"],"output":["text"]});
                }
                // The window it has: the one it is loaded with; else the
                // largest that fits in the memory that is free; else its
                // largest. (What OpenCode is told must be what the server
                // gives, or a long conversation overruns it.)
                let window = m["loaded_context"]
                    .as_u64()
                    .or(m["fit"].as_u64())
                    .or(m["context"].as_u64());
                if let Some(context) = window {
                    model["limit"] = json!({"context": context, "output": output_limit(context)});
                }
                models.insert(id.to_string(), model);
            }
            if models.is_empty() {
                continue;
            }
            let mut name = provider_name(at, &server, alone);
            if name.is_empty() || providers.contains_key(&name) {
                name = format!("{name}-{}", providers.len() + 1);
            }
            providers.insert(
                name,
                json!({
                    "npm": "@ai-sdk/openai-compatible",
                    "name": format!("{at} ({server})"),
                    "options": {"baseURL": base},
                    "models": models,
                }),
            );
        }
    };
    add(station, own, true);
    for (name, found) in others {
        if name != station {
            add(name, found, false);
        }
    }
    Value::Object(providers)
}

/// Who loads a pane's starting model before the pane's first prompt.
#[derive(Debug, PartialEq, Eq)]
pub enum Load {
    /// This station, of its own LM Studio.
    Here(String),
    /// The station that has it: its name, and the model.
    There(String, String),
}

/// Which station has `model` (`<provider>/<id>`, a provider of
/// `opencode_providers`) in an LM Studio that spandeck loads for, when it
/// is not loaded there now. `None`: nothing is to be loaded (it is loaded,
/// it is a linked machine's, or its server fixes its window itself).
pub fn load_for(
    station: &str,
    own: &Value,
    others: &[(String, Value)],
    model: &str,
) -> Option<Load> {
    let (provider, id) = model.split_once('/')?;
    let providers = opencode_providers(station, own, others);
    let entry = providers.get(provider)?;
    let base = entry["options"]["baseURL"].as_str()?;
    let at = entry["name"].as_str()?.rsplit_once(" (")?.0;
    let mine = at == station;
    let found = match mine {
        true => own,
        false => &others.iter().find(|(name, _)| name == at)?.1,
    };
    let key = if mine { "url" } else { "fleet_url" };
    let server = found["servers"]
        .as_array()?
        .iter()
        .find(|s| s[key].as_str() == Some(base))?;
    if server["fitted"] != json!(true) {
        return None;
    }
    let m = server["models"]
        .as_array()?
        .iter()
        .find(|m| m["id"].as_str() == Some(id))?;
    if m["loaded"] == json!(true) || m["elsewhere"] == json!(true) {
        return None;
    }
    Some(match mine {
        true => Load::Here(id.to_string()),
        false => Load::There(at.to_string(), id.to_string()),
    })
}

/// `base` with one path under it, whatever slash it ends with.
fn under(base: &str, path: &str) -> String {
    format!("{}/{path}", base.trim_end_matches('/'))
}

/// The root of a server whose API is at `base` (`…/v1`): where LM Studio
/// keeps its own listing.
fn root_of(base: &str) -> &str {
    let base = base.trim_end_matches('/');
    base.strip_suffix("/v1").unwrap_or(base)
}

struct Listing {
    url: String,
    fleet_url: Option<String>,
    list: Value,
}

/// Two listeners on the same port can serve different models. Combine
/// only equivalent catalogs, ignoring order and volatile fields such as
/// the timestamp oMLX generates for each request.
fn listeners(local: Option<(String, Value)>, tail: Option<(String, Value)>) -> Vec<Listing> {
    let mut found = Vec::new();
    if let Some((url, list)) = local {
        found.push(Listing {
            url,
            list,
            fleet_url: None,
        });
    }
    if let Some((url, list)) = tail {
        let catalog = |v: &Value| {
            let mut models = models_of(v, None)?;
            models.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
            Some(models)
        };
        if let Some(same) = found
            .first_mut()
            .filter(|s| catalog(&list).is_some_and(|models| Some(models) == catalog(&s.list)))
        {
            same.fleet_url = Some(url);
        } else {
            found.push(Listing {
                url: url.clone(),
                list,
                fleet_url: Some(url),
            });
        }
    }
    found
}

impl Daemon {
    /// Start looking for the model servers on this machine: now, and once
    /// a minute.
    pub(crate) fn local_models_start(&self) {
        let d = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            loop {
                d.local_models_look().await;
                tokio::time::sleep(EVERY).await;
            }
        });
    }

    /// What this station last found: for `station.info`.
    pub fn local_models(&self) -> Value {
        self.local_models.lock().unwrap().clone()
    }

    pub(crate) async fn local_models_ask(
        &self,
        http: &reqwest::Client,
        url: &str,
    ) -> Option<Value> {
        let mut got = http.get(url).timeout(ASK).send().await.ok()?;
        if !got.status().is_success() {
            return None;
        }
        // A megabyte is far more than any such list.
        let mut raw = vec![];
        while let Some(chunk) = got.chunk().await.ok()? {
            if raw.len() + chunk.len() > 1_000_000 {
                return None;
            }
            raw.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&raw).ok()
    }

    /// Ask every place a model server may be on this machine.
    pub(crate) async fn local_models_look(&self) {
        let cfg = &self.cfg.local_models;
        let mut places: Vec<(String, String, Option<u16>)> = vec![];
        if cfg.discover {
            for (port, server) in PORTS {
                // Not this station's own listener, and not a link's port.
                if *port == self.cfg.web_port {
                    continue;
                }
                places.push((
                    format!("http://127.0.0.1:{port}/v1"),
                    server.to_string(),
                    Some(*port),
                ));
            }
        }
        for url in cfg.endpoints.iter().take(16) {
            let url = url.trim().trim_end_matches('/').to_string();
            if (url.starts_with("http://") || url.starts_with("https://"))
                && !places.iter().any(|(u, _, _)| *u == url)
            {
                places.push((url, "a model server".to_string(), None));
            }
        }
        // The fleet's client: never through a proxy.
        let http = &self.fleet.http;
        let tailnet = {
            let d = self.clone();
            tokio::task::spawn_blocking(move || d.fleet.tailnet_self())
                .await
                .ok()
                .flatten()
                .and_then(|me| {
                    me.ips
                        .into_iter()
                        .find(|ip| ip.parse::<std::net::Ipv4Addr>().is_ok())
                })
        };
        let ask = |url: String| async move {
            let list = self.local_models_ask(http, &under(&url, "models")).await?;
            list["data"].as_array()?;
            Some((url, list))
        };
        let mut listings = vec![];
        for (url, server, port) in places {
            // A server may bind only to this machine's Tailscale address.
            // Never try another address for a user-configured endpoint.
            let (local, tail) = match (&tailnet, port) {
                (Some(ip), Some(port)) => {
                    tokio::join!(ask(url), ask(format!("http://{ip}:{port}/v1")))
                }
                _ => (ask(url).await, None),
            };
            for listing in listeners(local, tail) {
                listings.push((server.clone(), listing));
            }
        }
        let mut servers = vec![];
        for (
            mut server,
            Listing {
                url,
                fleet_url,
                list,
            },
        ) in listings
        {
            if servers
                .iter()
                .any(|s: &Value| s["url"] == url || s["fleet_url"] == url)
            {
                continue;
            }
            // LM Studio's own listing, where there is one.
            let more = self
                .local_models_ask(http, &under(root_of(&url), "api/v0/models"))
                .await;
            let Some(models) = models_of(&list, more.as_ref()) else {
                continue;
            };
            if more.is_some() {
                server = "LM Studio".to_string();
            } else if list["data"]
                .as_array()
                .is_some_and(|d| d.iter().any(|m| m["owned_by"] == "omlx"))
            {
                server = "oMLX".to_string();
            } else if list["data"]
                .as_array()
                .is_some_and(|d| d.iter().any(|m| m["max_model_len"].is_u64()))
            {
                server = "vLLM".to_string();
            }
            // LM Studio on this machine: the largest window each model
            // can be loaded with now, as far as it has been worked out.
            let mut models = models;
            let fitted = more.is_some() && url.starts_with("http://127.0.0.1:") && cfg.fit;
            if fitted {
                // A model LM Studio lists from a machine it is linked to
                // loads there: this machine's memory says nothing of it.
                // Where LM Studio does not say which those are, nothing
                // is worked out.
                let elsewhere = match lms() {
                    Some(_) => lms_elsewhere().await,
                    None => Some(Default::default()),
                };
                for m in models.iter_mut() {
                    let there = m["id"]
                        .as_str()
                        .is_some_and(|id| elsewhere.as_ref().is_none_or(|e| e.contains(id)));
                    if there {
                        m["elsewhere"] = json!(true);
                    }
                }
                self.local_models_fit_one(&models).await;
                let fits = self.local_fits.lock().unwrap();
                for m in models.iter_mut() {
                    let fit = m["id"].as_str().and_then(|id| fits.get(id)).copied();
                    let here = m["elsewhere"] != json!(true);
                    if let Some(fit) = fit.filter(|f| !f.unknown && here) {
                        m["fit"] = json!(fit.context);
                        m["fit_needs"] = json!(fit.needs);
                    }
                }
            }
            servers.push(json!({
                "url": url,
                "server": server,
                "fleet_url": fleet_url,
                "fitted": fitted,
                "models": models,
            }));
        }
        let found = json!({"servers": servers});
        let changed = {
            let mut held = self.local_models.lock().unwrap();
            let changed = held["servers"] != found["servers"];
            *held = json!({"servers": found["servers"], "checked_ms": now_ms()});
            changed
        };
        if changed {
            self.emit("fleet.updated", None, None, json!({}));
        }
    }

    /// The largest window `model` (an LM Studio model on this machine,
    /// whose largest is `max`) can be loaded with in the memory free now.
    /// A handful of LM Studio's own estimates; nothing is loaded.
    pub(crate) async fn local_model_fit(&self, model: &str, max: u64) -> Option<Fit> {
        if !id_ok(model) {
            return None;
        }
        let free = tokio::task::spawn_blocking(spandeck_terminal::sys::model_memory_free)
            .await
            .ok()
            .flatten()?;
        let room = (free as f64 * FIT_SHARE) as u64;
        // An estimate that cannot be had is not "does not fit".
        let failed = std::sync::atomic::AtomicBool::new(false);
        let failed = &failed;
        let found = largest_that_fits(max, |context| async move {
            if failed.load(std::sync::atomic::Ordering::SeqCst) {
                return None;
            }
            let args = [
                "load".to_string(),
                model.to_string(),
                "--estimate-only".to_string(),
                "--context-length".to_string(),
                context.to_string(),
                "-y".to_string(),
            ];
            let read = match lms_run(&args, Duration::from_secs(30)).await {
                Some((_, said)) => parse_estimate(&said),
                None => None,
            };
            let Some((needs, may)) = read else {
                failed.store(true, std::sync::atomic::Ordering::SeqCst);
                return None;
            };
            (may && needs <= room).then_some(needs)
        })
        .await;
        let unknown = failed.load(std::sync::atomic::Ordering::SeqCst);
        let fit = match found.filter(|_| !unknown) {
            Some((context, needs)) => Fit {
                context,
                needs,
                free,
                at_ms: now_ms(),
                unknown: false,
            },
            // It fits at no window worth having: said as none, and kept,
            // so that it is not asked again every minute.
            None => Fit {
                context: 0,
                needs: 0,
                free,
                at_ms: now_ms(),
                unknown,
            },
        };
        self.local_fits
            .lock()
            .unwrap()
            .insert(model.to_string(), fit);
        Some(fit)
    }

    /// Work out one model's fit at each look: the one that has none, or
    /// whose fit is oldest and past keeping. So a machine with twenty
    /// models has them all in twenty minutes, and none is estimated more
    /// than twice an hour.
    async fn local_models_fit_one(&self, models: &[Value]) {
        if lms().is_none() {
            return;
        }
        let now = now_ms();
        // A fit worked out with a different amount of memory free (a
        // model was loaded or let go since) is as good as none.
        let free = tokio::task::spawn_blocking(spandeck_terminal::sys::model_memory_free)
            .await
            .ok()
            .flatten();
        let stale = |f: &Fit| {
            now.saturating_sub(f.at_ms) > FIT_KEEP_MS
                || free.is_some_and(|free| !same_room(free, f.free))
        };
        let due = {
            let fits = self.local_fits.lock().unwrap();
            models
                .iter()
                .filter(|m| m["loaded"] != json!(true) && m["elsewhere"] != json!(true))
                .filter_map(|m| Some((m["id"].as_str()?, m["context"].as_u64()?)))
                .filter(|(id, _)| match fits.get(*id) {
                    Some(fit) => stale(fit),
                    None => true,
                })
                .map(|(id, max)| (id.to_string(), max, fits.get(id).map_or(0, |f| f.at_ms)))
                .min_by_key(|(_, _, at)| *at)
        };
        if let Some((id, max, _)) = due {
            self.local_model_fit(&id, max).await;
        }
    }

    /// This station's own LM Studio model of that id, as last listed.
    fn local_model(&self, model: &str) -> Option<Value> {
        let found = self.local_models();
        found["servers"]
            .as_array()?
            .iter()
            .filter(|s| s["fitted"] == json!(true))
            .flat_map(|s| s["models"].as_array().into_iter().flatten())
            .find(|m| m["id"].as_str() == Some(model))
            .cloned()
    }

    /// `models.load`: load a model of this machine's LM Studio at the
    /// largest window that fits in the memory free now. Asked of LM
    /// Studio's own command; a model that is loaded already is left as it
    /// is, and nothing is ever unloaded. Returns at once: loading takes
    /// as long as the model is large.
    pub(crate) async fn local_model_load(
        &self,
        model: &str,
        by: &str,
    ) -> crate::daemon::Result<Value> {
        use crate::daemon::invalid;
        if !self.cfg.local_models.fit {
            return Err(invalid(
                "loading models is switched off on this station (`fit = false` under [local_models])",
            ));
        }
        let Some(m) = self.local_model(model) else {
            return Err(invalid(format!(
                "{} has no LM Studio model called {model}: `spandeck models` lists what it has",
                self.station
            )));
        };
        if m["loaded"] == json!(true) {
            return Ok(
                json!({"model": model, "loaded": true, "context": m["loaded_context"], "already": true}),
            );
        }
        if m["elsewhere"] == json!(true) {
            return Err(invalid(format!(
                "{model} is on another machine that LM Studio on {} is linked to, so the memory free here says nothing of what fits: load it in LM Studio on that machine",
                self.station
            )));
        }
        if lms().is_none() {
            return Err(invalid(
                "LM Studio's own command (`lms`) is not on this machine, so spandeck cannot load a model: load it in LM Studio",
            ));
        }
        let max = m["context"].as_u64().unwrap_or(FIT_LEAST);
        let kept = self.local_fits.lock().unwrap().get(model).copied();
        let fit = match kept.filter(|f| now_ms().saturating_sub(f.at_ms) < 60_000) {
            Some(fit) => fit,
            None => self
                .local_model_fit(model, max)
                .await
                .ok_or_else(|| invalid("this machine does not say how much memory is free"))?,
        };
        if fit.unknown {
            return Err(invalid(format!(
                "LM Studio on {} did not say what {model} needs, so no window was chosen: load it in LM Studio",
                self.station
            )));
        }
        if fit.context == 0 {
            return Err(invalid(format!(
                "{model} does not fit in the memory free on {} now ({:.1} GiB), even with a window of {FIT_LEAST} tokens",
                self.station,
                fit.free as f64 / 1_073_741_824.0
            )));
        }
        self.record(
            "models.load",
            None,
            None,
            None,
            Some(by),
            json!({"model": model, "context": fit.context, "needs": fit.needs, "free": fit.free}),
        );
        let (d, id) = (self.clone(), model.to_string());
        tokio::spawn(async move {
            let args = [
                "load".to_string(),
                id.clone(),
                "--context-length".to_string(),
                fit.context.to_string(),
                "-y".to_string(),
            ];
            let done = lms_run(&args, Duration::from_secs(900)).await;
            let ok = done.as_ref().is_some_and(|(ok, _)| *ok);
            if !ok {
                let said = done.map(|(_, s)| crate::link::mux::clean(&s, 300));
                tracing::warn!(model = %id, ?said, "a model was not loaded");
            }
            d.record(
                "models.loaded",
                None,
                None,
                None,
                None,
                json!({"model": id, "context": fit.context, "ok": ok}),
            );
            d.local_models_look().await;
        });
        Ok(
            json!({"model": model, "loading": true, "context": fit.context,
            "needs": fit.needs, "free": fit.free}),
        )
    }

    /// A pane's own model (`--model <provider>/<model>` among its
    /// arguments, from the owner's choice for that pane): OpenCode has no
    /// such flag, so it is taken out and named in the settings the pane
    /// is started with. One of this machine's own that is not loaded is
    /// loaded at the largest window that fits.
    pub(crate) fn opencode_model_arg(
        &self,
        args: &mut Vec<String>,
        env: &mut [(String, String)],
    ) -> crate::daemon::Result<()> {
        use crate::daemon::invalid;
        let mut selected = None;
        while let Some(at) = args.iter().position(|a| a == "--model") {
            args.remove(at);
            if at == args.len() {
                return Err(invalid("missing OpenCode model"));
            }
            selected = Some(args.remove(at));
        }
        let Some((_, value)) = env.iter_mut().find(|(k, _)| k == "OPENCODE_CONFIG_CONTENT") else {
            return Err(invalid("missing OpenCode settings"));
        };
        let mut config: Value =
            serde_json::from_str(value).map_err(|_| invalid("invalid OpenCode settings"))?;
        // An explicit native provider can be defined in OpenCode's own
        // settings. Saved Spandeck choices and shared aliases must resolve here.
        let explicit = selected.is_some();
        let Some(model) = selected.or_else(|| config["model"].as_str().map(String::from)) else {
            return Ok(());
        };
        if !id_ok(&model)
            || !model.split_once('/').is_some_and(|(provider, id)| {
                (explicit
                    && !provider.starts_with("fleet-")
                    && !provider.is_empty()
                    && !id.is_empty()
                    && config["provider"].get(provider).is_none())
                    || config["provider"][provider]["models"].get(id).is_some()
            })
        {
            return Err(invalid(format!("OpenCode model {model} is unavailable. Reconnect its station or choose another model in Agent setup.")));
        }
        if model.starts_with("fleet-") {
            config["small_model"] = json!(model);
            config["enabled_providers"] = json!(config["provider"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>());
        }
        config["model"] = json!(model);
        *value = config.to_string();
        self.opencode_model_ready(&model, "a new OpenCode pane");
        Ok(())
    }

    /// The models a pane on this station may be started on, for the
    /// deck's chooser: `<provider>/<model>`, and what is known of each.
    pub(crate) fn opencode_model_choices(&self, catalog: &Value) -> Vec<Value> {
        let mut providers = self.opencode_local_providers();
        self.shared_providers(&mut providers, "", catalog);
        let mut out = vec![];
        for (provider, p) in providers.as_object().into_iter().flatten() {
            for (id, m) in p["models"].as_object().into_iter().flatten() {
                let says = match m["limit"]["context"].as_u64() {
                    Some(n) => format!("{} · a window of {n} tokens", text(&p["name"], 80)),
                    None => text(&p["name"], 80),
                };
                let vision = m["attachment"] == true;
                let says = if vision {
                    format!("{says} · images")
                } else {
                    says
                };
                out.push(json!({"id": format!("{provider}/{id}"), "name": text(&m["name"],128), "says": says, "vision":vision}));
            }
        }
        out
    }

    /// What each other station that is online found on its machine.
    fn local_models_of_others(&self) -> Vec<(String, Value)> {
        self.fleet
            .peers()
            .into_iter()
            .filter(|p| p.state == "online")
            .filter_map(|p| {
                let found = p.info.get("local_models")?.clone();
                Some((p.station, found))
            })
            .collect()
    }

    /// The model servers a pane on this station can use: its own, and
    /// those of other stations that answer on the tailnet.
    pub(crate) fn opencode_local_providers(&self) -> Value {
        opencode_providers(
            &self.station,
            &self.local_models(),
            &self.local_models_of_others(),
        )
    }

    /// A pane's starting model that is not loaded is loaded now at the
    /// largest window that fits, so that the first prompt finds it at
    /// that size and not at LM Studio's default: by this station when the
    /// model is its own, and by the station that has it when it is
    /// another's (`models.want`). What happened (7 Dec 2026): a model of
    /// another station's LM Studio was loaded by the first prompt at
    /// 4,096 tokens, while OpenCode had been told 262,144.
    pub(crate) fn opencode_model_ready(&self, model: &str, why: &'static str) {
        let others = self.local_models_of_others();
        let d = self.clone();
        match load_for(&self.station, &self.local_models(), &others, model) {
            Some(Load::Here(id)) if self.cfg.local_models.fit => {
                tokio::spawn(async move {
                    if let Err(e) = d.local_model_load(&id, why).await {
                        tracing::warn!(model = %id, error = %e, "the pane's model was not loaded");
                    }
                });
            }
            Some(Load::There(station, id)) => {
                tokio::spawn(async move {
                    let asked = d
                        .fleet
                        .call(&station, "models.want", json!({"model": id}))
                        .await;
                    if let Err(e) = asked {
                        tracing::warn!(model = %id, %station, error = %e, "the pane's model was not loaded");
                    }
                });
            }
            _ => {}
        }
    }

    /// `models.want`, a station's: a pane of its is starting with one of
    /// this machine's LM Studio models. Loaded as `models.load` loads it,
    /// and only where this station's LM Studio answers on the tailnet:
    /// what is served to the fleet is what the fleet may have ready.
    pub(crate) async fn local_model_want(
        &self,
        model: &str,
        by: &str,
    ) -> crate::daemon::Result<Value> {
        let found = self.local_models();
        let served = found["servers"].as_array().is_some_and(|servers| {
            servers
                .iter()
                .filter(|s| s["fitted"] == json!(true) && s["fleet_url"].is_string())
                .flat_map(|s| s["models"].as_array().into_iter().flatten())
                .any(|m| m["id"].as_str() == Some(model))
        });
        if !served {
            return Err(crate::daemon::invalid(format!(
                "{} serves no LM Studio model called {model} to other stations",
                self.station
            )));
        }
        self.local_model_load(model, &format!("a pane on {by}"))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #12. A real oMLX server bound only to its Tailscale IP
    /// was absent from the provider list even on its own machine.
    #[test]
    fn tailnet_models_do_not_require_or_publish_a_loopback_listener() {
        let tail = "http://100.64.0.9:8000/v1";
        let local = "http://127.0.0.1:8000/v1";
        let omlx = json!({"data":[{"id":"new-vlm","model_type":"vlm","max_model_len":65536,"owned_by":"omlx"}]});
        let private = json!({"data":[{"id":"local-only"}]});
        for local_list in [None, Some(private)] {
            let found = listeners(
                local_list.map(|l| (local.into(), l)),
                Some((tail.into(), omlx.clone())),
            );
            let servers: Vec<_> = found.into_iter().map(|s| json!({
                "url":s.url, "fleet_url":s.fleet_url, "models":models_of(&s.list, None).unwrap()
            })).collect();
            let providers = opencode_providers(
                "client",
                &json!({}),
                &[("studio".into(), json!({"servers":servers}))],
            );
            let provider = &providers["studio"];
            assert_eq!(provider["options"]["baseURL"], tail);
            assert_eq!(provider["models"].as_object().unwrap().len(), 1);
            let model = &provider["models"]["new-vlm"];
            assert_eq!(model["attachment"], true);
            assert_eq!(model["limit"]["context"], 65536);
        }
        // One server answering at both addresses is still one provider.
        let mut later = omlx.clone();
        later["data"][0]["created"] = json!(123);
        let both = listeners(Some((local.into(), omlx)), Some((tail.into(), later)));
        assert_eq!(both.len(), 1);
        assert_eq!(both[0].url, local);
        assert_eq!(both[0].fleet_url.as_deref(), Some(tail));
    }

    /// The owner's machine, 5 Dec 2026: LM Studio's two listings, as it
    /// gave them (shortened), and what a vLLM and a plain server give.
    /// Each model has its window where the server says it, an embedding
    /// model is no model to chat with, and what is not a list is nothing.
    #[test]
    fn what_a_model_server_lists_becomes_models_with_what_it_says_of_them() {
        let list = json!({"data": [
            {"id": "qwen/qwen3.6-35b-a3b", "object": "model"},
            {"id": "text-embedding-qwen3-embedding-8b", "object": "model"},
            {"id": "qwen3.8-27b", "object": "model"},
            {"id": "bad id\" , \"x", "object": "model"},
        ]});
        let more = json!({"data": [
            {"id": "qwen/qwen3.6-35b-a3b", "type": "vlm", "state": "not-loaded", "max_context_length": 262144, "capabilities": ["tool_use"]},
            {"id": "text-embedding-qwen3-embedding-8b", "type": "embeddings", "max_context_length": 40960},
            {"id": "qwen3.8-27b", "type": "llm", "state": "loaded", "max_context_length": 131072, "capabilities": []},
        ]});
        let models = models_of(&list, Some(&more)).unwrap();
        assert_eq!(
            models,
            vec![
                json!({"id": "qwen/qwen3.6-35b-a3b", "context": 262144, "loaded": false, "tools": true, "vision": true}),
                json!({"id": "qwen3.8-27b", "context": 131072, "loaded": true, "tools": false}),
            ]
        );
        // vLLM says the window in the list itself.
        let vllm = json!({"data": [{"id": "Qwen/Qwen3-Coder", "max_model_len": 65536}]});
        assert_eq!(
            models_of(&vllm, None).unwrap(),
            vec![json!({"id": "Qwen/Qwen3-Coder", "context": 65536})]
        );
        // A server that says nothing of it: unknown, and not guessed.
        let plain = json!({"data": [{"id": "llama3.3:70b"}]});
        assert_eq!(
            models_of(&plain, None).unwrap(),
            vec![json!({"id": "llama3.3:70b"})]
        );
        // Another program on that port.
        assert_eq!(models_of(&json!({"status": "ok"}), None), None);
        assert_eq!(models_of(&json!("<html>"), None), None);
    }

    /// The owner, 5 Dec 2026: "can we also set the context window for
    /// opencode, knowing how much memory is free so we can be smart about
    /// getting the largest context window?" LM Studio's estimate, as it
    /// printed it on the owner's machine, is read; its "may be loaded"
    /// alone is not enough (it said so of 66.90 GiB with 49 free), so the
    /// memory is compared too; and the largest window that fits is found
    /// in a handful of questions.
    #[tokio::test]
    async fn the_largest_window_that_fits_in_the_memory_free_is_found() {
        let said = "Model: qwen/qwen3.6-35b-a3b\nContext Length: 262,144\nEstimated GPU Memory:   29.66 GiB\nEstimated Total Memory: 29.66 GiB\n\nEstimate: This model may be loaded based on your resource guardrails settings.\n";
        let (needs, may) = parse_estimate(said).unwrap();
        assert!(
            may && (31_840_000_000..31_860_000_000).contains(&needs),
            "{needs}"
        );
        let no = "Estimated Total Memory: 446.86 GiB\nConfidence: LOW\nEstimate: This model will fail to load based on your resource guardrails settings.";
        assert!(matches!(parse_estimate(no), Some((_, false))));
        assert_eq!(parse_estimate("Error: model not found"), None);

        // A model that needs 20 GiB and 40 KiB a token, in 46 GiB of room:
        // the window is the largest whole number of 1024s that fits.
        let gib = 1024u64 * 1024 * 1024;
        let needs = |context: u64| 20 * gib + context * 40 * 1024;
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let room = 46 * gib;
        let fits = |context: u64| {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let n = needs(context);
            async move { (n <= room).then_some(n) }
        };
        let (context, n) = largest_that_fits(1_048_576, fits).await.unwrap();
        assert!(needs(context) <= room && n == needs(context));
        // Within an eighth of the best there is, in few questions.
        let best = (room - 20 * gib) / (40 * 1024);
        assert!(context as f64 >= best as f64 * 0.85, "{context} of {best}");
        assert!(asked.load(std::sync::atomic::Ordering::SeqCst) <= 8);
        // A fit is redone when the memory free has moved by more than a
        // tenth: a model was loaded, or let go.
        assert!(same_room(49 * gib, 50 * gib) && !same_room(40 * gib, 50 * gib));
        // All of it fits: one question.
        assert_eq!(
            largest_that_fits(131_072, |_| async { Some(1) }).await,
            Some((131_072, 1))
        );
        // Nothing fits, down to the least worth having.
        assert_eq!(largest_that_fits(262_144, |_| async { None }).await, None);
    }

    /// What OpenCode is told of a model's window is what the server
    /// gives: the window it is loaded with, else the largest that fits,
    /// else its largest.
    #[test]
    fn opencode_is_told_the_window_a_model_has() {
        let own = json!({"servers": [{"url": "http://127.0.0.1:1234/v1", "server": "LM Studio", "models": [
            {"id": "loaded", "context": 262144, "loaded": true, "loaded_context": 16384, "fit": 131072},
            {"id": "fitted", "context": 262144, "fit": 98304},
            {"id": "plain", "context": 65536},
        ]}]});
        let models = &opencode_providers("box", &own, &[])["box"]["models"];
        assert_eq!(models["loaded"]["limit"]["context"], json!(16384));
        assert_eq!(models["fitted"]["limit"]["context"], json!(98304));
        assert_eq!(models["plain"]["limit"]["context"], json!(65536));
    }

    /// "configure opencode panel to the right machine", and "pick multiple
    /// models on the same machine": a pane gets one provider for each
    /// server it can reach, named for the machine, with every model. Its
    /// own station's is at 127.0.0.1; another station's is there only
    /// when its server answers on the tailnet, at that address.
    #[test]
    fn a_pane_gets_a_provider_for_each_model_server_it_can_reach() {
        let own = json!({"servers": [{
            "url": "http://127.0.0.1:1234/v1", "server": "LM Studio", "fleet_url": null,
            "models": [{"id": "qwen3.8-27b", "context": 131072}, {"id": "gpt-oss-20b"}],
        }]});
        let reachable = json!({"servers": [
            {"url": "http://127.0.0.1:8000/v1", "server": "vLLM", "fleet_url": "http://100.64.0.9:8000/v1",
             "models": [{"id": "Qwen/Qwen3-Coder", "context": 65536}]},
            {"url": "http://127.0.0.1:11434/v1", "server": "Ollama", "fleet_url": null,
             "models": [{"id": "llama3.3:70b"}]},
        ]});
        let local_only = json!({"servers": [{
            "url": "http://127.0.0.1:1234/v1", "server": "LM Studio", "fleet_url": null,
            "models": [{"id": "hidden"}],
        }]});
        let providers = opencode_providers(
            "ALPHA",
            &own,
            &[("Beta One".into(), reachable), ("mac".into(), local_only)],
        );
        let names: Vec<&String> = providers.as_object().unwrap().keys().collect();
        assert_eq!(names, ["alpha", "beta-one"]);
        let mine = &providers["alpha"];
        assert_eq!(mine["npm"], json!("@ai-sdk/openai-compatible"));
        assert_eq!(
            mine["options"]["baseURL"],
            json!("http://127.0.0.1:1234/v1")
        );
        assert_eq!(
            mine["models"]["qwen3.8-27b"]["limit"],
            json!({"context": 131072, "output": 32768})
        );
        // No window known: no limit is made up.
        assert_eq!(
            mine["models"]["gpt-oss-20b"],
            json!({"name": "gpt-oss-20b"})
        );
        let theirs = &providers["beta-one"];
        assert_eq!(
            theirs["options"]["baseURL"],
            json!("http://100.64.0.9:8000/v1")
        );
        assert_eq!(theirs["models"].as_object().unwrap().len(), 1);
        // A station with two servers of its own: each has a name.
        let two = json!({"servers": [
            {"url": "http://127.0.0.1:1234/v1", "server": "LM Studio", "models": [{"id": "a"}]},
            {"url": "http://127.0.0.1:11434/v1", "server": "Ollama", "models": [{"id": "b"}]},
        ]});
        let providers = opencode_providers("box", &two, &[]);
        let names: Vec<&String> = providers.as_object().unwrap().keys().collect();
        assert_eq!(names, ["box-lm-studio", "box-ollama"]);
    }
    /// What happened (7 Dec 2026): a pane on one station was to start
    /// with a model of another station's LM Studio; nobody loaded it, and
    /// the first prompt had LM Studio load it at its default of 4,096
    /// tokens. The station that has the model is the one asked; a model
    /// of the same name on this machine is not loaded in its place.
    #[test]
    fn a_starting_model_is_loaded_by_the_station_that_has_it() {
        let lm = |fleet_url: Value, loaded: bool| {
            json!({"servers": [{
                "url": "http://127.0.0.1:1234/v1", "server": "LM Studio", "fitted": true,
                "fleet_url": fleet_url,
                "models": [{"id": "qwen/qwen3.6", "context": 262144, "loaded": loaded},
                           {"id": "linked", "elsewhere": true}],
            }]})
        };
        let own = lm(Value::Null, false);
        let theirs = lm(json!("http://100.64.0.9:1234/v1"), false);
        let others = [("Tower".to_string(), theirs)];
        assert_eq!(
            load_for("box", &own, &others, "tower/qwen/qwen3.6"),
            Some(Load::There("Tower".into(), "qwen/qwen3.6".into()))
        );
        assert_eq!(
            load_for("box", &own, &others, "box/qwen/qwen3.6"),
            Some(Load::Here("qwen/qwen3.6".into()))
        );
        // Loaded already, a linked machine's, or no such model: nothing.
        let loaded = [(
            "Tower".to_string(),
            lm(json!("http://100.64.0.9:1234/v1"), true),
        )];
        assert_eq!(load_for("box", &own, &loaded, "tower/qwen/qwen3.6"), None);
        assert_eq!(load_for("box", &own, &others, "tower/linked"), None);
        assert_eq!(load_for("box", &own, &others, "tower/none"), None);
        // A server that fixes its window itself is asked nothing.
        let vllm = [(
            "Tower".to_string(),
            json!({"servers": [{
                "url": "http://127.0.0.1:8000/v1", "server": "vLLM",
                "fleet_url": "http://100.64.0.9:8000/v1", "models": [{"id": "m"}],
            }]}),
        )];
        assert_eq!(load_for("box", &own, &vllm, "tower/m"), None);
    }
    /// What happened (6 Dec 2026): LM Studio on a Windows machine listed a
    /// linked Mac's models as its own, and a window was worked out for
    /// them from the Windows machine's free memory.
    #[test]
    fn a_model_of_a_linked_machine_is_not_one_of_this_machine() {
        let listed = json!([
            {"type": "llm", "modelKey": "google/gemma-4-26b-a4b", "deviceIdentifier": null},
            {"type": "llm", "modelKey": "llama-3.2-3b-instruct",
             "deviceIdentifier": "another-machine"},
        ]);
        let elsewhere = elsewhere_of(&listed).unwrap();
        assert!(elsewhere.contains("llama-3.2-3b-instruct"));
        assert!(!elsewhere.contains("google/gemma-4-26b-a4b"));
        assert_eq!(elsewhere_of(&json!({"error": "no"})), None);
    }
}
