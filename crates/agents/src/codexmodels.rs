//! Codex's own list of models, as Codex keeps it on the station
//! (DECISIONS.md, "Codex's Model sheet listed no models", 17 Dec 2026).
//!
//! Codex writes what it was last told of its models to
//! `<its folder>/models_cache.json` (seen with codex-cli 0.178.0 on
//! 17 Dec 2026: `{"fetched_at", "etag", "client_version", "models": [{"slug",
//! "display_name", "description", "visibility", "priority",
//! "supported_reasoning_levels": [{"effort", "description"}], ...}]}`). The
//! deck's Model sheet offers those, so that a Codex pane has a list as a
//! Claude Code pane has.
//!
//! It is another program's file, with no promise about its form, so it is
//! read as data and trusted for nothing but names:
//!
//! - a model is offered only when its `slug` is a name that may be typed
//!   into a pane (`models::name_ok`, the check `pane.model` makes again),
//!   and its `visibility` is `"list"`;
//! - its `display_name` and `description` are cut to a line and kept as
//!   plain text; an effort level is one short lowercase word;
//! - nothing else of the file is read out of it: not its instructions for
//!   a model, not whose list it is, not its `etag`;
//! - a file that is missing, too large, not JSON or of another shape gives
//!   no list, and the sheet is then what it was before: "Other…".
//!
//! Nothing is written, here or anywhere, to Codex's folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer};

use crate::models::{level_ok, name_ok};

/// The file's name in Codex's folder.
pub const FILE: &str = "models_cache.json";
/// What the sheet says in place of "its models are listed by /model in its
/// terminal", when this list is shown.
pub const NOTE: &str = "For this session of Codex only. These are the models in Codex's own list, as it last saved it on this station. Any other name can be typed under Other.";

/// No more of the file than this is read: with 13 models it is under 1 MB
/// (most of it the instructions each model is given, which are not used).
const FILE_MAX: u64 = 4 << 20;
/// No more models than this are offered.
const LIST_MAX: usize = 40;
const NAME_MAX: usize = 60;
const SAYS_MAX: usize = 160;
const LEVELS_MAX: usize = 8;

/// One model of Codex's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// What is typed after `/model`: its `slug`.
    pub id: String,
    /// Its `display_name`, or the slug where it has none.
    pub name: String,
    /// Its `description`: one line, or empty.
    pub says: String,
    /// The effort levels the list says it takes, in the list's order;
    /// empty where it says none that can be typed.
    pub efforts: Vec<String>,
}

/// Where Codex keeps its list, for the home the station finds its
/// conversations under.
pub fn file(home: &Path) -> PathBuf {
    crate::sessions::codex_home(home).join(FILE)
}

/// The list in that file; empty when there is none that can be used.
pub fn read(path: &Path) -> Vec<Listed> {
    use std::io::Read;
    // A file, and of a size a list of models has: nothing else is opened.
    let Ok(meta) = std::fs::metadata(path) else {
        return vec![];
    };
    if !meta.is_file() || meta.len() > FILE_MAX {
        return vec![];
    }
    let Ok(file) = std::fs::File::open(path) else {
        return vec![];
    };
    // (It may have grown since it was measured.)
    let mut bytes = Vec::new();
    if file.take(FILE_MAX + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > FILE_MAX {
        return vec![];
    }
    parse(&bytes)
}

/// A field of the kind expected, or nothing: one model's odd field does not
/// cost the others their place in the list.
fn lenient<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// The file, as far as it is read. Every other key is passed over unread.
#[derive(Deserialize)]
struct Cache {
    models: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    #[serde(default, deserialize_with = "lenient")]
    slug: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    display_name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    description: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    visibility: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    priority: Option<i64>,
    #[serde(default, deserialize_with = "lenient")]
    supported_reasoning_levels: Option<Vec<Level>>,
}

#[derive(Deserialize)]
struct Level {
    #[serde(default, deserialize_with = "lenient")]
    effort: Option<String>,
}

/// The list in the file's bytes: the models Codex itself lists
/// (`visibility: "list"`), the lower `priority` first and otherwise as the
/// file has them.
pub fn parse(bytes: &[u8]) -> Vec<Listed> {
    let Ok(cache) = serde_json::from_slice::<Cache>(bytes) else {
        return vec![];
    };
    let mut seen = HashSet::new();
    let mut rows: Vec<(i64, Listed)> = vec![];
    for m in cache.models {
        if m.visibility.as_deref() != Some("list") {
            continue;
        }
        let Some(id) = m.slug.filter(|s| name_ok(s)) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let name = plain(m.display_name.as_deref().unwrap_or(""), NAME_MAX);
        let mut efforts: Vec<String> = vec![];
        for level in m.supported_reasoning_levels.unwrap_or_default() {
            match level.effort {
                Some(l) if level_ok(&l) && !efforts.contains(&l) && efforts.len() < LEVELS_MAX => {
                    efforts.push(l)
                }
                _ => {}
            }
        }
        rows.push((
            // One with no place of its own comes after those that have one.
            m.priority.unwrap_or(i64::MAX),
            Listed {
                name: if name.is_empty() { id.clone() } else { name },
                says: plain(m.description.as_deref().unwrap_or(""), SAYS_MAX),
                efforts,
                id,
            },
        ));
    }
    // (Stable: equal places stay in the file's order.)
    rows.sort_by_key(|(place, _)| *place);
    rows.truncate(LIST_MAX);
    rows.into_iter().map(|(_, row)| row).collect()
}

/// A character that draws nothing and can change how the text beside it
/// reads: zero-width marks and the controls that turn text around.
fn unseen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// A line of plain text of at most `max` characters: no control character,
/// no line break, one space between words, and "…" where it was cut.
fn plain(text: &str, max: usize) -> String {
    let mut out = String::new();
    let (mut n, mut gap) = (0, false);
    for c in text.chars() {
        if unseen(c) {
            continue;
        }
        if c.is_whitespace() || c.is_control() {
            gap = n > 0;
            continue;
        }
        if n + usize::from(gap) >= max {
            out.push('…');
            break;
        }
        if gap {
            out.push(' ');
            n += 1;
            gap = false;
        }
        out.push(c);
        n += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A model as codex-cli 0.178.0 writes one: the key names are the
    /// real file's, every value is made up.
    fn model(
        slug: &str,
        name: &str,
        place: i64,
        visibility: &str,
        levels: &[&str],
    ) -> serde_json::Value {
        json!({
            "slug": slug, "display_name": name,
            "description": format!("What {name} is for."),
            "default_reasoning_level": "medium",
            "supported_reasoning_levels": levels.iter()
                .map(|l| json!({"effort": l, "description": format!("Thinks {l}")}))
                .collect::<Vec<_>>(),
            "shell_type": "shell_command", "visibility": visibility,
            "supported_in_api": true, "priority": place,
            "additional_speed_tiers": [], "service_tiers": [],
            "available_access_programs": {}, "availability_nux": null, "upgrade": null,
            "model_messages": {"instructions_template": "You are a made-up model. NOT-TAKEN"},
            "default_reasoning_summary": "auto", "support_verbosity": true,
            "default_verbosity": "low", "apply_patch_tool_type": "freeform",
            "truncation_policy": {"mode": "tokens", "limit": 10000},
            "context_window": 272000, "max_context_window": 272000,
            "comp_hash": "0000", "input_modalities": ["text"],
        })
    }

    fn cache(models: Vec<serde_json::Value>) -> Vec<u8> {
        json!({"fetched_at": "2026-12-17T00:00:00Z", "etag": "W/\"made-up\"",
            "client_version": "0.178.0", "identity": "NOT-TAKEN", "models": models})
        .to_string()
        .into_bytes()
    }

    /// The owner's report of 17 Dec 2026: a Codex pane's Model sheet
    /// listed no model, only "Other…", while Codex keeps its list in a
    /// file on the station. The models Codex itself lists are offered, in
    /// its own order, each with the effort levels it takes; and nothing
    /// else of the file comes out of it.
    #[test]
    fn codexs_own_list_is_read_from_its_file_in_its_own_order() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join(FILE);
        std::fs::write(
            &path,
            cache(vec![
                model(
                    "gpt-9.1-codex-mini",
                    "GPT-9.1 Codex Mini",
                    5,
                    "list",
                    &["medium", "high"],
                ),
                model("gpt-9.1-hidden", "Hidden", 0, "hide", &["low"]),
                model(
                    "gpt-9.2-codex",
                    "GPT-9.2 Codex",
                    1,
                    "list",
                    &["low", "medium", "high", "xhigh"],
                ),
                // The same place as the mini: after it, as in the file.
                model("gpt-9", "GPT-9", 5, "list", &[]),
                model("gpt-9.0-old", "Old", 2, "none", &["low"]),
            ]),
        )
        .unwrap();
        let list = read(&path);
        assert_eq!(
            list,
            [
                Listed {
                    id: "gpt-9.2-codex".into(),
                    name: "GPT-9.2 Codex".into(),
                    says: "What GPT-9.2 Codex is for.".into(),
                    efforts: vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()],
                },
                Listed {
                    id: "gpt-9.1-codex-mini".into(),
                    name: "GPT-9.1 Codex Mini".into(),
                    says: "What GPT-9.1 Codex Mini is for.".into(),
                    efforts: vec!["medium".into(), "high".into()],
                },
                Listed {
                    id: "gpt-9".into(),
                    name: "GPT-9".into(),
                    says: "What GPT-9 is for.".into(),
                    efforts: vec![],
                },
            ]
        );
        // Not its instructions, not whose list it is, not its etag.
        let all = format!("{list:?}");
        assert!(
            !all.contains("NOT-TAKEN") && !all.contains("made-up"),
            "{all}"
        );
        // The file is where the station finds Codex's conversations.
        assert_eq!(
            file(Path::new("/h")).parent(),
            crate::sessions::codex_sessions_dir(Path::new("/h")).parent()
        );
        // Reading it left Codex's folder as it was.
        let names: Vec<_> = std::fs::read_dir(home.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [FILE]);
    }

    /// The same finding: a file of another program's is data. One that is
    /// not there, is not a list, or is not what it was gives no list (the
    /// sheet is then as it was: "Other…"); a name that could not be typed
    /// into a pane is never offered; a name or a line that is shown is cut
    /// and is plain text.
    #[test]
    fn a_file_that_is_not_what_it_was_gives_no_list_and_nothing_unsafe() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let none: Vec<Listed> = vec![];
        // Missing; a folder of that name; empty; not JSON; cut short.
        assert_eq!(read(&dir.path().join("absent.json")), none);
        assert_eq!(read(dir.path()), none);
        assert_eq!(read(&at("empty", b"")), none);
        assert_eq!(read(&at("words", b"not json at all")), none);
        let whole = cache(vec![model("gpt-9", "GPT-9", 1, "list", &["low"])]);
        assert_eq!(read(&at("ok", &whole)).len(), 1);
        assert_eq!(read(&at("cut", &whole[..whole.len() / 2])), none);
        // Another shape: no `models`, or one that is not a list of models.
        for shape in [
            json!([]),
            json!("models"),
            json!({"fetched_at": "x"}),
            json!({"models": null}),
            json!({"models": {"gpt-9": {}}}),
            json!({"models": "gpt-9"}),
            json!({"models": ["gpt-9", 4]}),
            json!({"models": []}),
        ] {
            assert_eq!(parse(shape.to_string().as_bytes()), none, "{shape}");
        }
        // Too large to be a list of models: not read, however good.
        let mut big = whole.clone();
        big.resize(5 << 20, b' ');
        assert_eq!(parse(&big).len(), 1);
        assert_eq!(read(&at("big", &big)), none);

        // A name that is more than a name is not offered: what is typed
        // into the pane is `/model` and one word.
        let mut hostile: Vec<serde_json::Value> = [
            "gpt 9",
            "gpt-9\n/clear",
            "gpt-9\u{1b}[2J",
            "gpt-9; rm -rf /",
            "$(id)",
            "`id`",
            "--reasoning=high",
            "gpt-9 --reasoning=high",
            "",
            "gpt-9\u{202e}",
        ]
        .iter()
        .map(|slug| model(slug, "Looks fine", 1, "list", &["low"]))
        .collect();
        hostile.push(model(&"g".repeat(121), "Too long", 1, "list", &[]));
        assert_eq!(parse(&cache(hostile)), none);

        // Fields of another kind: the model without a usable name or
        // not listed is left out, and the others are still offered.
        let mut odd = model("gpt-9.3", "x", 3, "list", &[]);
        odd["display_name"] = json!(["a", "list"]);
        odd["description"] = json!(7);
        odd["priority"] = json!("first");
        odd["supported_reasoning_levels"] = json!("high");
        let mut numbered = model("x", "x", 1, "list", &[]);
        numbered["slug"] = json!(9);
        let mut unlisted = model("gpt-9.4", "x", 1, "list", &[]);
        unlisted["visibility"] = json!(true);
        let mut bare = json!({"slug": "gpt-9.5", "visibility": "list"});
        let again = bare.clone();
        let mut levels = model("gpt-9.6", "Levels", 2, "list", &[]);
        levels["supported_reasoning_levels"] = json!([
            {"effort": "low"}, {"effort": "low"}, {"effort": "high; /clear"},
            {"effort": "High"}, {"effort": 3}, {"description": "none"}, "xhigh",
            {"effort": "abcdefghijklmnopq"}, {"effort": "minimal"},
        ]);
        bare["priority"] = json!(1);
        let list = parse(&cache(vec![odd, numbered, unlisted, bare, again, levels]));
        assert_eq!(
            list.iter()
                .map(|m| (
                    m.id.as_str(),
                    m.name.as_str(),
                    m.says.as_str(),
                    m.efforts.len()
                ))
                .collect::<Vec<_>>(),
            // (A list of levels with a member that is not a level is not
            // understood: that model has none of its own.)
            [
                ("gpt-9.5", "gpt-9.5", "", 0),
                ("gpt-9.6", "Levels", "What Levels is for.", 0),
                ("gpt-9.3", "gpt-9.3", "", 0)
            ]
        );
        let mut levels = model("gpt-9.6", "Levels", 2, "list", &[]);
        levels["supported_reasoning_levels"] = json!([
            {"effort": "low"}, {"effort": "low"}, {"effort": "high; /clear"},
            {"effort": "High"}, {"effort": 3}, {"description": "none"},
            {"effort": "abcdefghijklmnopq"}, {"effort": "minimal"},
        ]);
        assert_eq!(parse(&cache(vec![levels]))[0].efforts, ["low", "minimal"]);

        // What is shown is a line of plain text, cut: no markup is taken
        // out (the deck inserts it as text), but no control character, no
        // line break and nothing that turns the text around is kept.
        let mut loud = model("gpt-9.7", "x", 1, "list", &[]);
        loud["display_name"] = json!(format!("  <b>GPT</b>\u{202e}\n\t9{}", "!".repeat(500)));
        loud["description"] = json!(format!(
            "line one\r\nline\u{7}two\u{200b} {}",
            "word ".repeat(2000)
        ));
        let list = parse(&cache(vec![loud]));
        assert!(
            list[0].name.starts_with("<b>GPT</b> 9!!!"),
            "{:?}",
            list[0].name
        );
        assert!(
            list[0].says.starts_with("line one line two word word"),
            "{:?}",
            list[0].says
        );
        assert_eq!(list[0].name.chars().count(), NAME_MAX + 1);
        assert!(list[0].says.chars().count() <= SAYS_MAX + 1);
        assert!(list[0].name.ends_with('…') && list[0].says.ends_with('…'));
        assert!(!format!("{list:?}").contains(['\u{202e}', '\u{200b}', '\u{7}']));

        // More models than a sheet can hold: the first forty by place.
        let many: Vec<_> = (0..500)
            .map(|i| model(&format!("gpt-{i}"), "Many", 500 - i, "list", &[]))
            .collect();
        let list = parse(&cache(many));
        assert_eq!(list.len(), LIST_MAX);
        assert_eq!(
            (list[0].id.as_str(), list[39].id.as_str()),
            ("gpt-499", "gpt-460")
        );
    }
}
