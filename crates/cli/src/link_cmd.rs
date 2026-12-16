//! `spandeck link`: stations with no Tailscale, reached over a command of
//! the owner's own, usually their `ssh` (core: link/mod.rs). Every call
//! here is one only this machine's own command line may make.

use clap::Subcommand;
use serde_json::{json, Value};
use spandeck_core::client::Client;

#[derive(Subcommand)]
pub enum LinkCmd {
    /// Every link of this station: its port here, how it stands, the far
    /// station and its version, the round trip, and since when.
    List,
    /// Open a link again, or try it now (after `down`, or after signing
    /// in to ssh by hand).
    Up { name: String },
    /// Hold a link closed until `up`. The configuration is not changed.
    Down { name: String },
    /// Sign this machine's browser in to the far station, and print the
    /// address of its Control Deck here.
    Open { name: String },
    /// Sign a link in with your password, when ssh wants one. It is
    /// asked for here without being shown, used for one connection, and
    /// kept nowhere. That connection is spandeck's own and serves the
    /// link until it is really gone (sleep, a network change, a reboot).
    /// A wrong password is said and never tried again by itself.
    Signin { name: String },
    /// Have the station at the far end of a link ask to join this
    /// station's fleet. It sends the usual request, over the link, and
    /// shows a code: approve it under Access in the Control Deck (or
    /// `spandeck approve <code>`) and the two are one fleet. Nothing
    /// joins by itself, and a link never joins two fleets into one.
    Join { name: String },
    /// Put spandeck on a machine you reach with your own ssh, and add the
    /// link to it: `spandeck link add me@devbox`. Run it in a terminal:
    /// ssh asks you what it has to ask. It looks at the far machine,
    /// sends spandeck there where there is none (nothing is downloaded
    /// there), sets up start at login where that works without an
    /// administrator, adds the `[[link]]` to this machine's config and
    /// prints the address of the far station's Control Deck here. Run
    /// again (`spandeck link add --name devbox`), it looks again and
    /// offers a newer release.
    Add {
        /// The link's name. Default: the host's, from the destination.
        #[arg(long)]
        name: Option<String>,
        /// Copy the proxy and certificate variables of your login shell
        /// on the far machine to `[pane_env]` in its config, without
        /// being asked.
        #[arg(long, conflicts_with = "no_pane_env")]
        pane_env: bool,
        /// Do not, without being asked.
        #[arg(long)]
        no_pane_env: bool,
        /// Where ssh connects, as you would say it to ssh: the
        /// destination, and before it any of ssh's own options
        /// (`-p 2222 -J me@bastion me@devbox`). The options above come
        /// before these.
        #[arg(
            trailing_var_arg = true,
            allow_hyphen_values = true,
            value_name = "SSH"
        )]
        ssh: Vec<String>,
    },
    /// Take a link out of this machine's config, with what was kept for
    /// it. The far machine is not touched unless `--uninstall` is given.
    Remove {
        name: String,
        /// First stop spandeck on the far machine and take the program
        /// and its start at login away, over your ssh. Its settings and
        /// its state (history, archive, log) are kept.
        #[arg(long)]
        uninstall: bool,
        /// With `--uninstall`: delete the settings and the state too.
        #[arg(long, requires = "uninstall")]
        erase: bool,
    },
    /// The far side of `link add`: the names of the proxy and certificate
    /// variables of this user's login shell that `[pane_env]` does not
    /// have. Not typed by hand.
    #[command(hide = true)]
    LoginEnv {
        /// Write them to `[pane_env]` in this station's config.
        #[arg(long)]
        keep: bool,
        /// Run inside the login shell.
        #[arg(long)]
        inner: bool,
        /// Inside the shell: every variable, for the station that asked.
        #[arg(long, requires = "inner")]
        all: bool,
    },
}

/// What `spandeck link open` says: the address, and what it is good for.
pub fn open_words(name: &str, v: &Value) -> String {
    let station = match line(&v["station"]) {
        s if s.is_empty() => name.to_string(),
        s => s,
    };
    format!(
        "{}\n\nOpen it in a browser on this machine within two minutes. It signs that browser in to {station}, once: the address is of no use afterwards.\n{station} lists the browser under Access{}, where it can be signed out.",
        line(&v["url"]),
        if v["again"] == json!(true) { " (the same entry as before)" } else { "" },
    )
}

/// One line, without anything that moves the cursor: names and versions
/// come from the far side, and what a carrier printed is in `said`.
fn line(v: &Value) -> String {
    v.as_str()
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn ago(now: &Value, then: &Value) -> String {
    let (Some(now), Some(then)) = (now.as_u64(), then.as_u64()) else {
        return String::new();
    };
    let s = now.saturating_sub(then) / 1000;
    let clock = spandeck_core::restore::clock_utc(then);
    match s {
        0..=119 => format!("{clock} ({s} s ago)"),
        120..=7199 => format!("{clock} ({} min ago)", s / 60),
        7200..=172_799 => format!("{clock} ({} h ago)", s / 3600),
        _ => format!("{} days ago", s / 86400),
    }
}

fn row(l: &Value) -> String {
    let or_dash = |v: &Value| match line(v) {
        s if s.is_empty() => "-".to_string(),
        s => s,
    };
    let mut out = format!(
        "{:<16} {:<6} {:<14} {:<16} {:<9} {:<10} {}",
        line(&l["name"]),
        l["port"]
            .as_u64()
            .filter(|p| *p != 0)
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into()),
        line(&l["state"]),
        or_dash(&l["station"]),
        or_dash(&l["version"]),
        l["rtt_ms"]
            .as_u64()
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| "-".into()),
        ago(&l["now_ms"], &l["since_ms"]),
    );
    for more in [&l["said"], &l["port_trouble"]] {
        let more = line(more);
        if !more.is_empty() {
            out.push_str(&format!("\n    {more}"));
        }
    }
    out
}

/// One line from the terminal that is not shown as it is typed.
fn hidden_line(prompt: &str) -> anyhow::Result<String> {
    use std::io::Write;
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let mut hidden = spandeck_terminal::sys::stdin_hidden();
    let mut text = String::new();
    let read = std::io::stdin().read_line(&mut text);
    hidden.restore();
    eprintln!();
    read?;
    Ok(text.trim_end_matches(['\r', '\n']).to_string())
}

fn list(v: &Value) -> String {
    let rows = v.as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return "This station has no links. `spandeck link add me@host` makes one, over your own ssh.".into();
    }
    let mut out = vec![format!(
        "{:<16} {:<6} {:<14} {:<16} {:<9} {:<10} {}",
        "NAME", "PORT", "STATE", "STATION", "VERSION", "ROUND TRIP", "SINCE"
    )];
    out.extend(rows.iter().map(row));
    out.join("\n")
}

pub fn run(c: &mut Client, json_out: bool, cmd: Option<LinkCmd>) -> anyhow::Result<i32> {
    let show = |v: &Value, text: String| {
        if json_out {
            println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
        } else {
            println!("{text}");
        }
    };
    match cmd {
        None | Some(LinkCmd::List) => {
            let v = c.call("link.list", json!({}))?;
            show(&v, list(&v));
        }
        Some(LinkCmd::Up { name }) => {
            let v = c.call("link.up", json!({"name": name}))?;
            show(
                &v,
                format!("{name}: trying now. `spandeck link list` says how it stands."),
            );
        }
        Some(LinkCmd::Down { name }) => {
            let v = c.call("link.down", json!({"name": name}))?;
            show(
                &v,
                format!("{name}: held closed until `spandeck link up {name}`."),
            );
        }
        Some(LinkCmd::Open { name }) => {
            let v = c.call("link.open", json!({"name": name}))?;
            show(&v, open_words(&name, &v));
        }
        Some(LinkCmd::Signin { name }) => {
            // Asked for before anything is sent: what is wrong with the
            // name is said without a password having been typed.
            let links = c.call("link.list", json!({}))?;
            let known = links
                .as_array()
                .is_some_and(|l| l.iter().any(|l| l["name"] == json!(name)));
            if !known {
                anyhow::bail!(
                    "this station has no link named {name}: `spandeck link list` names them"
                );
            }
            let password = hidden_line(&format!("Password for the link {name}: "))?;
            if password.is_empty() {
                anyhow::bail!("no password was given: nothing was tried");
            }
            let v = c.call("link.unlock", json!({"name": name, "password": password}))?;
            show(
                &v,
                format!("{name}: signed in. The link is being opened through that connection; `spandeck link list` says how it stands."),
            );
        }
        Some(LinkCmd::Join { name }) => {
            let v = c.call("link.join", json!({"name": name}))?;
            let far = match line(&v["station"]) {
                s if s.is_empty() => name.clone(),
                s => s,
            };
            show(
                &v,
                format!(
                    "{far} asked to join this station's fleet, over the link {name}. It shows the code {}.\nApprove the request with that code under Access in the Control Deck, or with `spandeck approve {}`: {far} is then a station of this fleet, reached through this one.",
                    line(&v["code"]),
                    line(&v["code"]),
                ),
            );
        }
        // These do not wait for a station to answer: main.rs runs them.
        Some(LinkCmd::Add { .. } | LinkCmd::Remove { .. } | LinkCmd::LoginEnv { .. }) => {
            unreachable!()
        }
    }
    Ok(0)
}
