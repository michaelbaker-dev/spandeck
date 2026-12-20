//! An owner can publish selected OpenCode models from a loopback server.
//! Only the serving machine grants access to a port and exact model IDs.
//! A pane uses a scoped credential on its own station. The station carries
//! inference over the same signed bulk calls as file transfers.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::daemon::{invalid, Daemon, Result};
use crate::localmodels::id_ok;

pub(crate) type Streams = std::sync::Mutex<HashMap<(String, String), (Instant, reqwest::Response)>>;

fn label(s: &Value, fallback: &str) -> String {
    s.as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && !s.contains(['{', '}', '$'])
                && !s.chars().any(char::is_control)
        })
        .unwrap_or(fallback)
        .to_string()
}

fn slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn effort(v: &Value) -> Option<Value> {
    let s = v["reasoningEffort"].as_str()?;
    matches!(s, "none" | "minimal" | "low" | "medium" | "high" | "xhigh")
        .then(|| json!({"reasoningEffort":s}))
}

// Allowlist both at publication and at consumption. Never pass a peer's
// npm, URL, headers, instructions, plugin, arbitrary options or file macros.
fn model(alias: &str, m: &Value) -> Option<Value> {
    let id = m["id"].as_str().unwrap_or(alias);
    if !id_ok(id) || !id_ok(alias) || !m.is_object() {
        return None;
    }
    let image = m["modalities"]["input"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == "image"));
    let mut out = json!({"name":label(&m["name"],alias),"id":id,
        "modalities":{"input":["text"],"output":["text"]},"attachment":image});
    if image {
        out["modalities"]["input"] = json!(["text", "image"]);
    }
    if let Some(tools) = m["tool_call"].as_bool() {
        out["tool_call"] = json!(tools);
    }
    for key in ["context", "input", "output"] {
        if let Some(n) = m["limit"][key]
            .as_u64()
            .filter(|n| (1..=20_000_000).contains(n))
        {
            out["limit"][key] = json!(n);
        }
    }
    if let Some(opts) = effort(&m["options"]) {
        out["options"] = opts;
    }
    for v in ["low", "medium", "high", "xhigh"] {
        if let Some(opts) = effort(&m["variants"][v]) {
            out["variants"][v] = opts;
        }
    }
    Some(out)
}

fn provider_id(station: &str, key: &str) -> String {
    format!("fleet-{station}-{key}")
}

/// The catalog stores a provider key, OpenCode expects its fleet-wide ID.
pub(crate) fn preferred_model(c: &Value) -> Option<String> {
    let station = c["station"].as_str()?;
    let (key, alias) = c["default"].as_str()?.split_once('/')?;
    Some(format!("{}/{alias}", provider_id(station, key)))
}

pub(crate) fn access(token: &str, provider: &str) -> String {
    STANDARD.encode(Sha256::digest(format!("spandeck-model/{provider}/{token}")))
}

/// Import only model metadata. Each station persists this in Agent Setup.
/// No live discovery is needed to build a pane's configuration on restart.
pub(crate) fn catalog(input: &Value) -> Option<Value> {
    let station = input["station"].as_str().filter(|s| slug(s))?;
    let preferred = input["default"].as_str()?;
    let mut out = json!({"station":station,"default":preferred,"providers":{}});
    let mut found = false;
    for (key, p) in input["providers"].as_object()? {
        if !slug(key) {
            return None;
        }
        let mut models = json!({});
        for (alias, m) in p["models"].as_object()? {
            let m = model(alias, m)?;
            let full = format!("{}/{alias}", provider_id(station, key));
            if !id_ok(&full) {
                return None;
            }
            if preferred == format!("{key}/{alias}") {
                found = true;
            }
            models[alias] = m;
        }
        out["providers"][key] = json!({"name":label(&p["name"],key),"models":models});
    }
    // The complete provider config must fit alongside the rest of the
    // pane environment, including on Windows.
    (found && out.to_string().len() <= 16 * 1024).then_some(out)
}

fn read_file(p: &std::path::Path) -> Result<Value> {
    if std::fs::metadata(p)?.len() > 1024 * 1024 {
        return Err(invalid("model configuration too large"));
    }
    serde_json::from_slice(&std::fs::read(p)?).map_err(|_| invalid("invalid model configuration"))
}

impl Daemon {
    /// One-time, local administrative import. Save with a separate
    /// stamp so offline stations catch up from any member of the fleet.
    pub(crate) fn import_opencode(&self) -> Result<()> {
        let path = self.paths.config_dir.join("opencode-import.json");
        if !path.exists() {
            return Ok(());
        }
        let c = catalog(&read_file(&path)?)
            .ok_or_else(|| invalid("invalid OpenCode catalog or default"))?;
        let _writer = crate::setup::SETUP_WRITER.lock().unwrap();
        let mut setup = match std::fs::read(self.paths.config_dir.join("agent-setup.json")) {
            Ok(bytes) => serde_json::from_slice::<crate::setup::AgentSetup>(&bytes)
                .map_err(|_| invalid("cannot merge into invalid agent setup"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => return Err(e.into()),
        };
        setup.opencode_updated_ms = self.sync_stamp("opencode", setup.catalog_stamp());
        setup.opencode_catalog = c;
        self.setup_apply(&setup, "OpenCode import")?;
        std::fs::remove_file(path)?;
        Ok(())
    }

    pub(crate) fn shared_providers(&self, providers: &mut Value, token: &str, c: &Value) {
        let (Some(station), Some(entries)) = (c["station"].as_str(), c["providers"].as_object())
        else {
            return;
        };
        let port = self
            .web_addrs
            .lock()
            .unwrap()
            .iter()
            .filter_map(|s| s.parse::<std::net::SocketAddr>().ok())
            .find(|a| a.ip() == std::net::Ipv4Addr::LOCALHOST)
            .map(|a| a.port())
            .unwrap_or(self.cfg.web_port);
        for (key, p) in entries {
            let id = provider_id(station, key);
            let provider = json!({"name":format!("{} · {station}",label(&p["name"],key)),
                "npm":"@ai-sdk/openai-compatible","models":p["models"],
                "options":{"baseURL":format!("http://127.0.0.1:{port}/api/models/{id}/v1"),
                    "apiKey":access(token,&id)}});
            providers[&id] = provider;
        }
    }

    pub(crate) fn model_destination(&self, provider: &str, id: &str) -> Result<(String, String)> {
        let c = self.setup().opencode_catalog;
        if let Some(station) = c["station"].as_str() {
            for (key, p) in c["providers"].as_object().into_iter().flatten() {
                if provider_id(station, key) == provider
                    && p["models"]
                        .as_object()
                        .is_some_and(|models| models.values().any(|m| m["id"] == id))
                {
                    let name = self.station_now(station);
                    if name != self.station
                        && !self.fleet.peer(&name).is_some_and(|p| p.state == "online")
                    {
                        return Err(invalid(format!("Model station {name} is offline. Your model is still selected. Reconnect or choose another model.")));
                    }
                    return Ok((name, key.clone()));
                }
            }
        }
        Err(invalid("model missing from saved OpenCode catalog"))
    }

    /// The fleet cannot authorize a port. Only this station's local
    /// allowlist can do that, checked on every request, even after sync.
    fn model_port(&self, key: &str, id: &str) -> Result<u16> {
        let grants = read_file(&self.paths.config_dir.join("opencode-share.json"))
            .map_err(|_| invalid("no shared models here"))?;
        let grant = &grants["providers"][key];
        if !grant["models"]
            .as_array()
            .is_some_and(|ids| ids.iter().any(|m| m == id))
        {
            return Err(invalid("model not shared"));
        }
        self.granted_port(grant)
    }

    fn granted_port(&self, grant: &Value) -> Result<u16> {
        grant["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p > 0 && *p != self.cfg.web_port)
            .ok_or_else(|| invalid("invalid model port"))
    }

    /// One bounded request per granted port. A peer chooses neither the
    /// target nor the model IDs and sees only the locally granted entries.
    pub(crate) async fn model_status(&self) -> Result<Value> {
        let path = self.paths.config_dir.join("opencode-share.json");
        if !path.try_exists()? {
            return Ok(json!({}));
        }
        let grants = read_file(&path)?;
        let mut ports = HashMap::<u16, Vec<(&str, &str)>>::new();
        for (key, grant) in grants["providers"].as_object().into_iter().flatten() {
            if !slug(key) {
                continue;
            }
            let Ok(port) = self.granted_port(grant) else {
                continue;
            };
            for id in grant["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|id| id_ok(id))
            {
                ports.entry(port).or_default().push((key, id));
            }
        }
        let http = crate::http::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| invalid("cannot check model server"))?;
        let mut status = json!({});
        let probes = ports.into_iter().map(|(port, ids)| {
            let http = &http;
            async move {
                let list = self
                    .local_models_ask(http, &format!("http://127.0.0.1:{port}/v1/models"))
                    .await
                    .and_then(|v| crate::localmodels::models_of(&v, None));
                (ids, list)
            }
        });
        for (ids, list) in crate::fleet::futures_join_all(probes).await {
            for (key, id) in ids {
                status[key][id] = match &list {
                    None => json!({"status":"server unavailable"}),
                    Some(models) => match models.iter().find(|m| m["id"] == id) {
                        Some(m) => json!({"status":"available","context":m["context"]}),
                        None => json!({"status":"model not listed"}),
                    },
                };
            }
        }
        Ok(status)
    }

    /// The owner's view is safe to show in the CLI without including any
    /// credentials or the rest of Agent setup.
    pub(crate) async fn saved_models(&self, setup: &crate::setup::AgentSetup) -> Value {
        let catalog = &setup.opencode_catalog;
        let Some(station) = catalog["station"].as_str() else {
            return json!({"models":[],"online":false});
        };
        let name = self.station_now(station);
        let online =
            name == self.station || self.fleet.peer(&name).is_some_and(|p| p.state == "online");
        let report = if name == self.station {
            self.model_status().await.ok()
        } else if online {
            self.fleet
                .call(&name, "models.status", json!({}))
                .await
                .ok()
        } else {
            None
        };
        let mut models = vec![];
        for (key, p) in catalog["providers"].as_object().into_iter().flatten() {
            for (alias, m) in p["models"].as_object().into_iter().flatten() {
                let id = m["id"].as_str().unwrap_or(alias);
                let entry = report.as_ref().map(|v| &v[key][id]).unwrap_or(&Value::Null);
                let context = entry["context"].as_u64();
                let status = match entry["status"].as_str() {
                    Some("available")
                        if context
                            .zip(m["limit"]["context"].as_u64())
                            .is_some_and(|(live, saved)| saved > live) =>
                    {
                        "saved context exceeds server limit"
                    }
                    Some("available") => "available",
                    Some("model not listed") => "model not listed",
                    Some("server unavailable") => "server unavailable",
                    _ if !online => "station offline",
                    _ if report.is_none() => "status unknown",
                    _ => "not shared",
                };
                models.push(json!({"id":format!("{}/{alias}",provider_id(station,key)), "name":m["name"],"model":id,
                    "limit":m["limit"],"server_context":context,"status":status,"vision":m["attachment"]}));
            }
        }
        json!({"station":name,"online":online,"models":models})
    }

    /// A peer supplies a provider name and a chat request. No path,
    /// destination, authorization or other headers come from the peer.
    pub(crate) async fn model_frame(&self, by: &str, params: Value) -> Result<Value> {
        let (id, mut response) = if let Some(next) = params["next"].as_str() {
            let key = (by.to_string(), next.to_string());
            let (_, r) = self
                .model_streams
                .lock()
                .unwrap()
                .remove(&key)
                .ok_or_else(|| invalid("model stream expired"))?;
            (next.to_string(), r)
        } else {
            let key = params["provider"]
                .as_str()
                .ok_or_else(|| invalid("missing provider"))?;
            let id = params["body"]["model"]
                .as_str()
                .ok_or_else(|| invalid("missing model"))?;
            let port = self.model_port(key, id)?;
            // Inference accepts embedded pictures, never a file path or
            // remote image URL for the serving machine to retrieve.
            for message in params["body"]["messages"].as_array().into_iter().flatten() {
                for part in message["content"].as_array().into_iter().flatten() {
                    if part["type"] == "image_url"
                        && !part["image_url"]["url"]
                            .as_str()
                            .is_some_and(|url| url.starts_with("data:image/"))
                    {
                        return Err(invalid("send an image attachment instead of an image URL"));
                    }
                }
            }
            let http = crate::http::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(1800))
                .build()
                .map_err(|_| invalid("model client unavailable"))?;
            let r = http
                .post(format!("http://127.0.0.1:{port}/v1/chat/completions"))
                .json(&params["body"])
                .send()
                .await
                .map_err(|_| invalid(format!("{key} did not answer on its serving station")))?;
            (crate::paths::random_token(), r)
        };
        let status = response.status().as_u16();
        let sse = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        let mut data = Vec::new();
        // Amortize the signed round trip across tokens. Never split or
        // decode a UTF-8 character, JSON value or SSE line here.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
        let mut until = deadline;
        let more = loop {
            match tokio::time::timeout_at(until, response.chunk()).await {
                Ok(Ok(Some(bytes))) => {
                    if data.is_empty() {
                        until = tokio::time::Instant::now() + Duration::from_millis(35);
                    }
                    data.extend_from_slice(&bytes);
                    if data.len() >= 128 * 1024 {
                        break true;
                    }
                }
                Ok(Ok(None)) => break false,
                Ok(Err(_)) => return Err(invalid("model connection interrupted")),
                Err(_) => break true,
            }
        };
        if more {
            let mut streams = self.model_streams.lock().unwrap();

            if streams.len() >= 32 {
                return Err(invalid("too many model streams"));
            }
            streams.insert((by.to_string(), id.clone()), (Instant::now(), response));
        }
        Ok(
            json!({"status":status,"sse":sse,"data":STANDARD.encode(data),"next":more.then_some(id)}),
        )
    }
}
