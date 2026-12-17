//! Phase 1 acceptance: the core daemon.
mod common;
use common::*;
use serde_json::json;

#[test]
#[cfg_attr(windows, ignore = "runs a Unix shell script (/bin/sh)")]
fn spawn_type_read_and_resize_through_the_local_api() {
    let s = Station::start("alpha");
    let pane = s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "name": "sh", "cwd": s.root.join("home")}),
    );
    let id = pane["id"].as_str().unwrap();
    assert_eq!(pane["agent"], json!("shell"));
    s.call(
        "pane.send_text",
        json!({"pane": id, "text": "echo he''llo-$((40+2))"}),
    );
    s.wait_text(id, "hello-42");
    s.call("pane.resize", json!({"pane": id, "cols": 100, "rows": 30}));
    s.call("pane.send_text", json!({"pane": id, "text": "stty size"}));
    s.wait_text(id, "30 100");
    // Panes are addressed by id, by name, and as id@station.
    assert_eq!(s.pane("sh")["id"], json!(id));
    assert_eq!(s.pane(&format!("{id}@alpha"))["id"], json!(id));
    s.call("pane.kill", json!({"pane": id}));
    wait_for("exit", 10, || {
        (s.pane(id)["exited"] == json!(true)).then_some(())
    });
}

#[test]
fn the_api_refuses_a_missing_or_wrong_token() {
    let s = Station::start("alpha");
    let sock = s.paths().socket();
    let mut c = spandeck_core::client::Client::connect(&sock, "not-the-token").unwrap();
    let err = c.call("pane.list", json!({})).unwrap_err();
    assert_eq!(err.code, "denied");
}

/// Done when: a fake agent survives an upgrade by handoff.
#[test]
fn a_fake_agent_survives_an_upgrade_by_live_handoff() {
    let s = Station::start("alpha");
    let pane = s.fake(
        json!({"steps": [{"say": "before-upgrade marker"}]}),
        json!({}),
    );
    s.wait_text(&pane, "before-upgrade marker");
    let before = s.call("station.info", json!({}));
    let pane_pid = s.pane(&pane)["pid"].clone();

    s.call("station.upgrade", json!({"binary": SPANDECK}));
    let after = wait_for("the new image to answer", 15, || {
        let i = s.try_call("station.info", json!({})).ok()?;
        (i["started_ms"] != before["started_ms"]).then_some(i)
    });
    // Unix: the image was replaced in place. Windows: a new process, and
    // the panes stayed in the pane host.
    assert_eq!(after["pid"] == before["pid"], UPGRADE_KEEPS_PID);

    let p = s.pane(&pane);
    assert_eq!(p["exited"], json!(false));
    assert_eq!(p["pid"], pane_pid, "the agent process was never restarted");
    assert!(
        s.text(&pane).contains("before-upgrade marker"),
        "screen state was carried across"
    );
    // The terminal is live in both directions.
    s.call(
        "pane.send_text",
        json!({"pane": pane, "text": "still-here"}),
    );
    s.wait_text(&pane, "[fake] got: still-here");
    assert_eq!(s.log("station.upgraded")[0]["data"]["adopted"], json!(1));
}

/// Done when: a forced handoff failure ends with the agent resumed by session id.
#[test]
#[cfg_attr(
    windows,
    ignore = "uses a shell script as the new binary, or a tar.gz release"
)]
fn a_failed_handoff_falls_back_to_resume_by_session_id() {
    let s = Station::start("alpha");
    let pane = s.fake(json!({"steps": []}), json!({}));
    s.wait_text(&pane, "[fake] session");
    let session = wait_for_or(
        "session id",
        10,
        || format!("screen:\n{}\npane: {}", s.text(&pane), s.pane(&pane)),
        || s.pane(&pane)["session_id"].as_str().map(String::from),
    );

    // A "new binary" that loses the handoff state before starting.
    let bad = s.root.join("bad-upgrade.sh");
    std::fs::write(
        &bad,
        format!("#!/bin/sh\nif [ \"$1\" = handoff-check ]; then exec {SPANDECK} handoff-check; fi\nrm -f \"$3\"\nexec {SPANDECK} daemon\n"),
    )
    .unwrap();
    spandeck_terminal::sys::set_executable(&bad).unwrap();
    let before = s.call("station.info", json!({}));
    s.call("station.upgrade", json!({"binary": bad}));
    wait_for("the new image", 15, || {
        let i = s.try_call("station.info", json!({})).ok()?;
        (i["started_ms"] != before["started_ms"]).then_some(())
    });

    // Terminals were lost; the agent came back with its conversation.
    s.wait_text(&pane, &format!("[fake] RESUMED {session}"));
    let p = s.pane(&pane);
    assert_eq!(p["exited"], json!(false));
    assert_eq!(p["session_id"], json!(session));
    assert_eq!(s.log("pane.resumed").len(), 1);
}

#[test]
#[cfg_attr(windows, ignore = "runs a Unix shell script (/bin/sh)")]
fn after_a_daemon_crash_agents_resume_and_shells_do_not() {
    let mut s = Station::start("alpha");
    let agent = s.fake(json!({"steps": []}), json!({}));
    let shell = s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "cwd": s.root.join("home")}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let session = wait_for_or(
        "session id",
        10,
        || format!("screen:\n{}\npane: {}", s.text(&agent), s.pane(&agent)),
        || s.pane(&agent)["session_id"].as_str().map(String::from),
    );
    // Guarantee (Stop, pause): a paused agent takes no new work. The crash
    // must not lift that, nor drop what the owner set on the pane. It did:
    // the pane came back not paused and was nudged about its mail.
    s.call("pane.pause", json!({"pane": agent, "paused": true}));
    s.call(
        "pane.set",
        json!({"pane": agent, "muted": true, "watch": true}),
    );
    s.kill9();
    s.launch();
    s.wait_text(&agent, &format!("[fake] RESUMED {session}"));
    let back = s.pane(&agent);
    assert_eq!(
        (&back["paused"], &back["muted"], &back["watch"]),
        (&json!(true), &json!(true), &json!(true)),
        "still paused, muted and watched after the crash"
    );
    // A plain shell is not brought back, but it is not lost from the list
    // either (15 Nov 2026, "After a restart"): it is listed as ended, with
    // the reason, and the owner is told once what the restart left.
    let gone = s.pane(&shell);
    assert_eq!(
        (&gone["exited"], &gone["ended_by"], &gone["pid"]),
        (&json!(true), &json!("restart"), &json!(0)),
        "the shell is listed as ended with the restart: {gone}"
    );
    // The restored agent's first hook reached the daemon. It used not to:
    // panes are restored before the socket is served (49 of 50, measured).
    wait_for_or(
        "the restored agent's first hook",
        10,
        || s.text(&agent),
        || s.pane(&agent)["hooks_seen"].as_bool().filter(|seen| *seen),
    );
    assert!(!s.text(&agent).contains("hook error"), "{}", s.text(&agent));
    let told = s.log("station.recovered");
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (
            &told[0]["data"]["why"],
            &told[0]["data"]["resumed"],
            &told[0]["data"]["closed"]
        ),
        (&json!("crash"), &json!(1), &json!(1))
    );
    let notices = s.call("notify.list", json!({}));
    let about: Vec<&serde_json::Value> = notices
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == json!("station.recovered"))
        .collect();
    assert_eq!(about.len(), 1, "{notices}");
    assert!(
        about[0]["body"]
            .as_str()
            .unwrap()
            .starts_with("1 session was started again, 1 shell ended."),
        "{}",
        about[0]
    );
}

/// Guarantee (Upgrades): after an upgrade, a health check, and rollback to
/// the previous binary if it fails. The terminals survive both swaps.
#[test]
fn an_upgrade_that_fails_its_health_check_goes_back_and_keeps_every_terminal() {
    // The switch makes the new image report itself unhealthy. It is read
    // only by an image started by an upgrade, and only in debug builds.
    let s = Station::start_with("alpha", "", &[("SPANDECK_TEST_UNHEALTHY", "1")]);
    let pane = s.fake(
        json!({"steps": [{"say": "before-upgrade marker"}]}),
        json!({}),
    );
    s.wait_text(&pane, "before-upgrade marker");
    let before = s.call("station.info", json!({}));
    let pane_pid = s.pane(&pane)["pid"].clone();

    s.call("station.upgrade", json!({"binary": SPANDECK}));
    let said = wait_for("the station to say it went back", 20, || {
        s.try_call("log.query", json!({"kind": "station.rolled_back"}))
            .ok()
            .and_then(|l| l.get(0).cloned())
    });
    assert!(
        said["data"]["reason"]
            .as_str()
            .unwrap()
            .contains("test said so"),
        "{said}"
    );
    let after = s.call("station.info", json!({}));
    assert_eq!(after["pid"] == before["pid"], UPGRADE_KEEPS_PID);
    // The terminal went there and back: same child, old output, still usable.
    let p = s.pane(&pane);
    assert_eq!(p["pid"], pane_pid);
    assert!(s.text(&pane).contains("before-upgrade marker"));
    s.call(
        "pane.send_text",
        json!({"pane": pane, "text": "still here"}),
    );
    s.wait_text(&pane, "[fake] got: still here");
    // The owner is told.
    let notes = s.call("notify.list", json!({"limit": 20})).to_string();
    assert!(notes.contains("was undone"), "{notes}");
}

/// 0.2: a station updates itself to a published release, checked against its
/// checksum, and keeps every terminal. A download that does not match is
/// refused and changes nothing.
#[test]
#[cfg_attr(
    windows,
    ignore = "uses a shell script as the new binary, or a tar.gz release"
)]
fn a_station_updates_to_a_release_only_if_the_download_matches_its_checksum() {
    use common::fake_releases::{Releases, TAG};
    let (good, bad) = (Releases::start(true), Releases::start(false));
    let config = |r: &Releases| format!("[update]\nurl = \"{}\"\nin_place = false\n", r.url());

    let s = Station::start_with("alpha", &config(&bad), &[]);
    let pane = s.fake(
        json!({"steps": [{"say": "before-update marker"}]}),
        json!({}),
    );
    s.wait_text(&pane, "before-update marker");
    let before = s.call("station.info", json!({}));
    let err = s.try_call("station.update", json!({})).unwrap_err();
    assert!(err.message.contains("checksum"), "{}", err.message);
    assert!(s.log("station.upgrading").is_empty());
    assert_eq!(
        s.call("station.info", json!({}))["started_ms"],
        before["started_ms"]
    );
    drop(s);

    let s = Station::start_with("alpha", &config(&good), &[]);
    let pane = s.fake(
        json!({"steps": [{"say": "before-update marker"}]}),
        json!({}),
    );
    s.wait_text(&pane, "before-update marker");
    let before = s.call("station.info", json!({}));
    let pane_pid = s.pane(&pane)["pid"].clone();
    let out = s.call("station.update", json!({}));
    assert_eq!(out["release"], json!(TAG));
    let after = wait_for("the updated image to answer", 20, || {
        let i = s.try_call("station.info", json!({})).ok()?;
        (i["started_ms"] != before["started_ms"]).then_some(i)
    });
    assert_eq!(after["pid"] == before["pid"], UPGRADE_KEEPS_PID);
    assert_eq!(s.pane(&pane)["pid"], pane_pid);
    assert!(s.text(&pane).contains("before-update marker"));
    // It runs the downloaded file, not the one it was started from.
    let exe = std::fs::read_link(format!("/proc/{}/exe", after["pid"]))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "releases/".into());
    assert!(exe.contains("releases/"), "{exe}");
    // It still names the program it was started from: that is the path
    // agents are given and the one the next update replaces. (A station
    // updated twice kept an old program to start from at login: found on the
    // 0.4.0 roll-out.)
    assert_eq!(after["dirs"]["program"], before["dirs"]["program"]);
    assert!(s.log("station.rolled_back").is_empty());
}

/// Asked for after a Claude pane ended: restart an agent in its pane and go
/// back to its conversation, or start it afresh.
#[test]
fn a_pane_is_restarted_in_place_and_the_agent_resumes_its_conversation() {
    let s = Station::start("alpha");
    let pane = s.fake(json!({"steps": [{"exit": 3}]}), json!({"name": "dev"}));
    wait_for("the agent to end", 10, || {
        (!s.pane(&pane)["exited"].is_null() && s.pane(&pane)["exited"] != json!(false))
            .then_some(())
    });
    let session = s.pane(&pane)["session_id"].as_str().unwrap().to_string();

    // Resume: the same pane, a new program, the same conversation.
    let again = s.call("pane.restart", json!({"pane": pane}));
    assert_eq!(
        (again["id"].clone(), again["name"].clone()),
        (json!(pane), json!("dev"))
    );
    s.wait_text(&pane, &format!("[fake] RESUMED {session}"));
    assert_eq!(s.pane(&pane)["exited"], json!(false));
    assert_eq!(s.log("pane.restarted")[0]["data"]["resumed"], json!(true));

    // Afresh: a live agent is stopped and started with a new conversation.
    s.call("pane.restart", json!({"pane": pane, "fresh": true}));
    let fresh = wait_for("a new session", 10, || {
        s.pane(&pane)["session_id"]
            .as_str()
            .filter(|id| *id != session)
            .map(String::from)
    });
    assert_ne!(fresh, session);
    assert!(!s.text(&pane).contains("RESUMED"), "{}", s.text(&pane));
    assert_eq!(
        s.call("pane.list", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["name"] == json!("dev"))
            .count(),
        1
    );
}

/// 0.2: a restart keeps every terminal.
#[test]
fn a_restart_keeps_every_terminal() {
    let s = Station::start("alpha");
    let pane = s.fake(
        json!({"steps": [{"say": "before-restart marker"}]}),
        json!({}),
    );
    s.wait_text(&pane, "before-restart marker");
    let before = s.call("station.info", json!({}));
    let pane_pid = s.pane(&pane)["pid"].clone();
    s.call("station.restart", json!({}));
    let after = wait_for("the station to come back", 15, || {
        let i = s.try_call("station.info", json!({})).ok()?;
        (i["started_ms"] != before["started_ms"]).then_some(i)
    });
    assert_eq!(after["pid"] == before["pid"], UPGRADE_KEEPS_PID);
    assert_eq!(s.pane(&pane)["pid"], pane_pid);
    s.call(
        "pane.send_text",
        json!({"pane": pane, "text": "still here"}),
    );
    s.wait_text(&pane, "[fake] got: still here");
}

#[test]
fn an_upgrade_to_an_incompatible_binary_is_refused_and_changes_nothing() {
    let s = Station::start("alpha");
    let pane = s.fake(json!({"steps": []}), json!({}));
    s.wait_text(&pane, "[fake] session");
    // Any program that is not spandeck. macOS keeps `true` in /usr/bin;
    // Windows has no `true`, and `whoami` does as well.
    let not_spandeck = [
        "/bin/true",
        "/usr/bin/true",
        r"C:\Windows\System32\whoami.exe",
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists())
    .expect("a `true` binary");
    let err = s
        .try_call("station.upgrade", json!({"binary": not_spandeck}))
        .unwrap_err();
    assert!(err.message.contains("handoff check"), "{}", err.message);
    s.call("pane.send_text", json!({"pane": pane, "text": "fine"}));
    s.wait_text(&pane, "[fake] got: fine");
}

/// Keep-awake: the station does not sleep while any pane is working.
#[test]
fn the_station_is_held_awake_only_while_an_agent_works() {
    let s = Station::start("alpha");
    assert_eq!(
        s.call("station.info", json!({}))["keep_awake"],
        json!(false)
    );
    // The agent's turn ends when it is typed to: it is working for as long
    // as the restart below takes, on any machine.
    let pane = s.fake(
        json!({"steps": [{"prompt": "go"}], "on_input": [{"turn_end": "done"}]}),
        json!({}),
    );
    s.wait_state(&pane, "working");
    wait_for("keep-awake on", 5, || {
        (s.call("station.info", json!({}))["keep_awake"] == json!(true)).then_some(())
    });
    // A restart in place must not leave the old helper running beside the
    // new one: each upgrade leaked one (39 on a station after a day).
    #[cfg(unix)]
    {
        let before = s.call("station.info", json!({}));
        let pid = before["pid"].as_u64().unwrap();
        let helpers = || {
            let out = std::process::Command::new("pgrep")
                .args(["-P", &pid.to_string(), "-x", "sleep"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).lines().count()
        };
        assert_eq!(helpers(), 1);
        s.call("station.restart", json!({}));
        wait_for("keep-awake on again after the restart", 15, || {
            s.try_call("station.info", json!({}))
                .ok()
                .filter(|i| {
                    i["started_ms"] != before["started_ms"] && i["keep_awake"] == json!(true)
                })
                .map(|_| ())
        });
        assert_eq!(helpers(), 1, "one helper, not one per restart");
    }
    s.call("pane.send_text", json!({"pane": pane, "text": "enough"}));
    s.wait_state(&pane, "done");
    wait_for("keep-awake off", 5, || {
        (s.call("station.info", json!({}))["keep_awake"] == json!(false)).then_some(())
    });
}

#[test]
fn doctor_reports_on_the_station() {
    let s = Station::start("alpha");
    let d = s.call("station.doctor", json!({}));
    let names: Vec<&str> = d["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    for want in ["daemon", "database", "git", "tailscale", "keep-awake"] {
        assert!(names.contains(&want), "doctor is missing the {want} check");
    }
    assert_eq!(d["ok"], json!(true));
}

/// The station check as a text to share (DECISIONS.md, 17 Dec 2026): done
/// when a station whose name, folders, project, pane and a key are known
/// makes the text, and none of them is in it, while spandeck's version and
/// every check's name and state are. The check the owner reads does hold
/// them (asked first, so that this test would notice if it stopped doing
/// so and proved nothing). `spandeck doctor --export` prints the same text,
/// and an agent is refused it (AGENTS.md, rule 7).
#[test]
fn the_station_check_as_a_text_to_share_has_nothing_of_the_owners_in_it() {
    // Shaped like a key, and put together here: no file holds it whole.
    let key = format!(
        "{}{}0123456789",
        ["sk", "ant", "api03", ""].join("-"),
        "PLANTEDplanted".repeat(2)
    );
    let (station, project, pane_name) = ("quimby-bench", "acme-ledger", "ledger-scribe");
    // A release host that does not answer, so that the command line's
    // check has a line that warns, with an address in what the owner
    // reads. A variable for panes whose value holds the key, and one whose
    // name is the key: the check names what it left out.
    let extra = format!(
        "[update]\nurl = \"http://127.0.0.1:9\"\nin_place = false\n[pane_env]\nQUIMBY_PROXY = \"http://quimby:{key}@proxy.quimby.example:8080\"\n\"{key}\" = \"x\"\n"
    );
    let s = Station::start_with(station, &extra, &[]);
    let repo = s.git_repo(project);
    s.call("project.new", json!({"path": repo, "open": true}));
    // An agent's own words, in a note and at the end of its turn.
    let pane = s.fake(
        json!({"steps": [
            {"prompt": "what is the key"},
            {"rpc": {"method": "note.add", "params": {"kind": "decision", "text": format!("the key is {key}")}}},
            {"turn_end": format!("it is {key}, kept in {}", repo.display())}
        ]}),
        json!({"name": pane_name, "project": project, "cwd": repo}),
    );
    s.wait_state(&pane, "done");

    let root = s.root.display().to_string();
    let home = s.root.join("home").display().to_string();
    let plain = s.call("station.doctor", json!({"reach": true}));
    let checks = plain["checks"].as_array().unwrap();
    let said: Vec<&str> = checks
        .iter()
        .flat_map(|c| [c["name"].as_str().unwrap(), c["detail"].as_str().unwrap()])
        .collect();
    let said = said.join("\n");
    for (what, private) in [
        ("the station's name", station),
        ("its folders", root.as_str()),
        ("the key", key.as_str()),
        ("an address", "127.0.0.1:9"),
    ] {
        assert!(
            said.contains(private),
            "the check itself has {what}: {said}"
        );
    }

    let shared = s.call("station.doctor.export", json!({"reach": true}));
    let text = shared["text"].as_str().unwrap();
    for (what, private) in [
        ("the station's name", station),
        ("the station's folder", root.as_str()),
        ("the home folder", home.as_str()),
        ("the project's name", project),
        ("the pane's name", pane_name),
        ("the key", key.as_str()),
        ("a part of the key", "PLANTED"),
        ("a variable's name", "QUIMBY"),
        ("a user's name", "quimby"),
        ("an address", "127.0.0.1"),
        ("a URL", "http"),
    ] {
        assert!(!text.contains(private), "{what} is in the text:\n{text}");
    }
    // Nor anything of the machine the test runs on: where this program is
    // (which a station knows as its own), and whose home that is in.
    let exe = std::path::Path::new(SPANDECK).parent().unwrap();
    assert!(!text.contains(&exe.display().to_string()), "{text}");
    if let Some(mine) = std::env::var_os("HOME").filter(|h| h.len() > 1) {
        assert!(!text.contains(&*mine.to_string_lossy()), "{text}");
    }

    // It says at its top what it is and what was left out,
    assert!(
        text.starts_with("spandeck station check, scrubbed for sharing\n"),
        "{text}"
    );
    let top = text.split("\nspandeck   ").next().unwrap();
    for left_out in [
        "Left out, always:",
        "names of this station",
        "projects and panes",
        "every other path",
        "IP addresses",
        "domain names and URLs",
        "tokens, keys",
        "environment variables",
        "an agent, a session",
        "Read it before you share it.",
    ] {
        assert!(
            top.contains(left_out),
            "{left_out:?} is not said in:\n{top}"
        );
    }
    // and then what an issue needs: the version, the kind of machine,
    let has = |line: &str| text.lines().any(|l| l.starts_with(line));
    assert!(
        has(&format!(
            "spandeck   {} (protocol ",
            env!("CARGO_PKG_VERSION")
        )),
        "{text}"
    );
    assert!(
        has(&format!(
            "machine    {}, {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
        "{text}"
    );
    // where the station keeps its state, as a shape (how much of it is
    // usual folders differs from one kind of machine to the next),
    let ends = |begins: &str, ends: &str| {
        text.lines()
            .any(|l| l.starts_with(begins) && l.ends_with(ends) && l.contains('…'))
    };
    assert!(
        ends("state in   ", "/state") && ends("config in  ", "/config"),
        "{text}"
    );
    // and every check by its name and its state, with a reason.
    assert!(checks.len() > 8, "{plain}");
    let state = |c: &serde_json::Value| match (c["ok"] == json!(true), c["required"] == json!(true))
    {
        (true, _) => "ok",
        (false, true) => "FAIL",
        (false, false) => "warn",
    };
    for c in checks {
        let line = format!("{:<4} {} ", state(c), c["name"].as_str().unwrap());
        let found = text.lines().find(|l| l.starts_with(&line));
        assert!(
            found.is_some_and(|l| l.len() > 30 && !l[30..].trim().is_empty()),
            "no line {line:?} with a reason in:\n{text}"
        );
    }
    // The two that are known to warn here, and why.
    assert!(
        has("warn release host") && has("warn pane environment"),
        "{text}"
    );
    assert!(
        text.contains("cannot be reached from this station")
            && text.contains("some of [pane_env] could not be used"),
        "{text}"
    );
    let warned = checks.iter().filter(|c| state(c) == "warn").count();
    let failed = checks.iter().filter(|c| state(c) == "FAIL").count();
    assert!(
        has(&format!("result     {failed} failed, {warned} warned, ")),
        "{text}"
    );
    assert_eq!(shared["ok"], plain["ok"]);

    // `spandeck doctor --export` prints that text, and has succeeded when
    // it has, whatever the checks found.
    let out = s
        .command(SPANDECK)
        .args(["doctor", "--export"])
        .stdout(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    // (But for the day, should the two be made either side of midnight.)
    let but_the_day = |t: &str| -> Vec<String> {
        t.trim_end()
            .lines()
            .filter(|l| !l.starts_with("made on "))
            .map(String::from)
            .collect()
    };
    assert_eq!(
        but_the_day(&String::from_utf8_lossy(&out.stdout)),
        but_the_day(text)
    );

    // An agent is not handed it, though it may read the station's name.
    let refused = s
        .call_as_pane(&pane, "station.doctor.export", json!({}))
        .unwrap_err();
    assert_eq!(refused.code, "denied", "{refused}");
    assert!(s.call_as_pane(&pane, "station.info", json!({})).is_ok());
}

/// Asked for by the owner on 14 Nov 2026: each pane shows its agent's model,
/// tokens, context and an estimated cost, with nothing typed in. The numbers
/// follow the session file as it grows, are priced from the fetched list,
/// survive a daemon restart, and start again with a new conversation.
#[test]
fn a_panes_usage_follows_its_session_file_is_priced_and_survives_a_restart() {
    let prices = fake_prices::Prices::start();
    let mut s = Station::start_with("alpha", &prices.config(), &[]);
    let reply = |output: u64| {
        json!({"transcript": {"type": "assistant", "message": {
            "id": "msg_1", "model": "claude-opus-5-5-20260901",
            "usage": {"input_tokens": 100, "output_tokens": output,
                      "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 50}}}})
    };
    // One model call written as two lines, the second with the final count.
    let pane = s.fake(
        json!({"steps": [{"prompt": "go"}, reply(10), reply(200), {"turn_end": "done"}]}),
        json!({"name": "dev"}),
    );
    let priced = |s: &Station| {
        let u = s.pane(&pane)["usage"].clone();
        (u["total_tokens"] == json!(1350) && !u["cost_estimate"].is_null()).then_some(u)
    };
    let u = wait_for_or(
        "the pane's usage, priced",
        15,
        || s.pane(&pane)["usage"].to_string(),
        || priced(&s),
    );
    assert_eq!(u["model"], json!("claude-opus-5-5-20260901"));
    assert_eq!(
        (
            u["input_tokens"].clone(),
            u["output_tokens"].clone(),
            u["cache_read_tokens"].clone(),
            u["cache_write_tokens"].clone()
        ),
        (json!(100), json!(200), json!(1000), json!(50))
    );
    assert_eq!(u["context_tokens"], json!(1150));
    // The session file states no window: the list's is used, and said so.
    assert_eq!(u["context_window"], json!(1_000_000));
    assert_eq!(u["context_window_source"], json!("price list"));
    assert_eq!(u["turns"], json!(1));
    assert_eq!(u["source"], json!("Claude Code session file"));
    assert_eq!(u["price_source"], json!(prices.url()));
    // 100 x 4 + 200 x 20 + 1000 x 0.2 + 50 x 5, per million.
    let cost = u["cost_estimate"].as_f64().unwrap();
    assert!((cost - 0.00485).abs() < 1e-9, "{cost}");
    assert_eq!(u["by_model"][0]["model"], json!("claude-opus-5-5-20260901"));
    assert_eq!(u["by_model"][0]["cost_estimate"], u["cost_estimate"]);

    let sum = s.call("usage.summary", json!({}));
    assert_eq!(sum["all"]["total_tokens"], json!(1350));
    assert_eq!(sum["today"]["total_tokens"], json!(1350));
    assert_eq!(sum["panes"][0]["name"], json!("dev"));
    assert_eq!(sum["panes"][0]["all"]["cost_estimate"], u["cost_estimate"]);
    assert_eq!(sum["all"]["by_model"][0]["turns"], json!(1));

    let session = s.pane(&pane)["session_id"].as_str().unwrap().to_string();
    s.kill9();
    s.launch();
    if spandeck_terminal::sys::PANE_HOST {
        // The pane host kept the pane: the same program, the same screen.
        s.wait_text(&pane, &format!("[fake] session {session}"));
    } else {
        s.wait_text(&pane, &format!("[fake] RESUMED {session}"));
    }
    let after = wait_for_or(
        "the same usage after the restart",
        15,
        || s.pane(&pane)["usage"].to_string(),
        || priced(&s),
    );
    assert_eq!(after["cost_estimate"], u["cost_estimate"]);
    assert_eq!(after["price_fetched_ms"], u["price_fetched_ms"]);

    // A new conversation starts from nothing; the station's total keeps it.
    s.call("pane.restart", json!({"pane": pane, "fresh": true}));
    wait_for("the new conversation's empty usage", 10, || {
        let p = s.pane(&pane);
        (p["session_id"] != json!(session) && p["usage"]["total_tokens"].is_null()).then_some(())
    });
    assert_eq!(
        s.call("usage.summary", json!({}))["all"]["total_tokens"],
        json!(1350)
    );
}

/// The owner's request (15 Nov 2026): "we should have a resume session
/// checkbox when creating a new pane, this way if it's there it would load,
/// if it's not then it just start a new one." And two panes are never put
/// in one conversation.
#[test]
fn a_new_pane_continues_the_last_conversation_in_its_folder_or_starts_a_new_one() {
    let claude = tempfile::tempdir().unwrap();
    let s = Station::start_with(
        "alpha",
        "",
        &[("CLAUDE_CONFIG_DIR", claude.path().to_str().unwrap())],
    );
    let work = s.root.join("home").join("work");
    std::fs::create_dir_all(&work).unwrap();
    let start = || {
        let pane = s.call(
            "pane.spawn",
            json!({"agent": "fake", "cwd": work, "resume_last": true}),
        );
        (
            pane["id"].as_str().unwrap().to_string(),
            pane["resumed"].clone(),
        )
    };
    let last = || s.call("pane.last_session", json!({"agent": "fake", "cwd": work}));

    // Nothing saved for the folder: said so, and a new conversation starts.
    assert_eq!(last()["found"], json!(false));
    let (new, resumed) = start();
    assert_eq!(resumed, json!(false));
    s.wait_text(&new, "[fake] session ");
    assert_eq!(s.log("pane.created")[0]["data"]["resumed"], json!(false));

    // Two conversations saved by the agent itself, outside spandeck.
    let real = std::fs::canonicalize(&work).unwrap();
    let real = real.to_string_lossy();
    let dir = claude.path().join("projects").join(
        spandeck_agents::sessions::claude_folder_name(real.trim_start_matches(r"\\?\")).unwrap(),
    );
    std::fs::create_dir_all(&dir).unwrap();
    for (id, age) in [("older", 7200), ("recent", 60)] {
        let file = dir.join(format!("{id}.jsonl"));
        std::fs::write(&file, "{\"type\":\"user\",\"message\":{}}\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age))
            .unwrap();
    }
    let found = last();
    assert_eq!(
        (&found["session_id"], &found["newer_in_use"]),
        (&json!("recent"), &json!(false))
    );
    let (first, resumed) = start();
    assert_eq!(resumed, json!(true));
    s.wait_text(&first, "[fake] RESUMED recent");
    let created = s.log("pane.created");
    assert_eq!(
        created
            .iter()
            .filter(|e| e["data"]["resumed"] == json!(true))
            .count(),
        1,
        "{created:?}"
    );

    // A live pane is in the most recent one: the next, then a new one.
    let found = last();
    assert_eq!(
        (&found["session_id"], &found["newer_in_use"]),
        (&json!("older"), &json!(true))
    );
    let (second, _) = start();
    s.wait_text(&second, "[fake] RESUMED older");
    let (third, resumed) = start();
    assert_eq!(resumed, json!(false));
    s.wait_text(&third, "[fake] session ");
    // A shell has no conversation to go back to.
    let sh = s.call(
        "pane.spawn",
        json!({"agent": "shell", "cwd": work, "resume_last": true}),
    );
    assert_eq!(sh["resumed"], json!(false));
}

/// A bug that happened (15 Nov 2026): 20 KB pasted into a pane whose program
/// was not reading (`sleep 600`) stopped the whole station answering, Stop
/// and Kill included, because the sender waited on the terminal while holding
/// the pane's lock. Input must never make the station wait.
#[test]
#[cfg(unix)]
fn a_paste_into_a_program_that_is_not_reading_does_not_stop_the_station() {
    let s = Station::start("alpha");
    let pane = s.call(
        "pane.spawn",
        json!({"program": "/bin/sleep", "args": ["600"], "cwd": s.root.join("home")}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let lines = "a line that nobody will ever read\n".repeat(6000);
    s.call("pane.paste", json!({"pane": pane, "text": lines}));
    // The station still answers, and the pane can still be ended.
    assert_eq!(s.call("station.info", json!({}))["station"], json!("alpha"));
    // Stop answers too, and never claims a program it could not reach
    // (DECISIONS.md, "A stopped agent stays stopped"). The terminal takes
    // the first few kilobytes whoever is reading; a stop that comes before
    // it is full still gets its key in, and says stopped. Give the paste the
    // moment it needs to fill the terminal.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let e = s.try_call("pane.stop", json!({"pane": pane})).unwrap_err();
    assert_eq!(e.code, "not_reading", "{}", e.message);
    s.call("pane.kill", json!({"pane": pane}));
    wait_for("the pane to end", 10, || {
        (s.pane(&pane)["exited"] == json!(true)).then_some(())
    });
    // More than may wait is refused, and says why.
    let quiet = s.call(
        "pane.spawn",
        json!({"program": "/bin/sleep", "args": ["600"], "cwd": s.root.join("home")}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let big = "x".repeat(3 << 20);
    let refused = (0..6)
        .find_map(|_| {
            s.try_call("pane.paste", json!({"pane": quiet, "text": big}))
                .err()
        })
        .expect("input beyond the limit is refused");
    assert!(
        refused.message.contains("not reading"),
        "{}",
        refused.message
    );
    assert_eq!(s.call("station.info", json!({}))["station"], json!("alpha"));
}
