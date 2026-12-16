//! An agent has what the owner's shell sets.
//!
//! The reason is the owner's report of 16 Dec 2026: "I don't think when
//! agents are started they pick up anything new in bashrc or zshrc, I have
//! settings in opencode that are env vars and it is not picking them up".
//! An agent's program was started with the station's own variables, which
//! are those of the login service. (DECISIONS.md, "An agent has what the
//! owner's shell sets".)
//!
//! The shell is the real `/bin/bash`, with a throwaway home folder.
#![cfg(unix)]
mod common;
use common::*;
use serde_json::json;

const SECRET: &str = "from-bashrc-hunter2";

/// What an agent started now sees, written by the agent itself.
fn seen(s: &Station, n: u32) -> String {
    let file = format!("seen-{n}.txt");
    let pane = s.fake(
        json!({"steps": [
            {"sh": format!("printf '%s|%s|%s|%s|%s' \"$OPENCODE_THING\" \"$ADDED_LATER\" \"$PATH\" \"$SPANDECK_STATION\" \"$TERM\" > {file}")},
            {"say": format!("looked-{n}")},
            {"sleep": 60000},
        ]}),
        json!({}),
    );
    s.wait_text(&pane, &format!("looked-{n}"));
    std::fs::read_to_string(s.root.join("home").join(file)).unwrap()
}

#[test]
#[ignore = "merge tier: a station, a real bash, and a shell file that hangs for five seconds"]
fn an_agent_has_what_the_shell_files_set_and_a_shell_that_hangs_is_not_waited_for() {
    if !std::path::Path::new("/bin/bash").exists() {
        return;
    }
    let mut s = Station::not_started("alpha", "shell_env = true\n");
    let home = s.root.join("home");
    // As a new account's files are: the login file reads `.bashrc`, which
    // does nothing in a shell that is not interactive.
    std::fs::write(home.join(".bash_profile"), ". ~/.bashrc\n").unwrap();
    let bashrc = |more: &str| {
        std::fs::write(
            home.join(".bashrc"),
            format!(
                "case $- in *i*) ;; *) return;; esac\necho a greeting\nexport OPENCODE_THING={SECRET}\nexport PATH=\"$HOME/mybin:$PATH\"\nexport SPANDECK_STATION=not-this-one\nexport TERM=dumb\n{more}"
            ),
        )
        .unwrap();
    };
    bashrc("");
    s.env = vec![("SHELL".to_string(), "/bin/bash".to_string())];
    s.launch();

    // The agent has the variable, and the shell's PATH with the station's
    // own folder still on it. What is spandeck's own, and the pane's
    // terminal, are not the shell's to set.
    let first = seen(&s, 1);
    let parts: Vec<&str> = first.split('|').collect();
    assert_eq!(parts[0], SECRET, "{first}");
    assert_eq!(parts[1], "", "{first}");
    assert!(
        parts[2].starts_with(&format!("{}/mybin:", home.display())),
        "{first}"
    );
    let own = std::path::Path::new(SPANDECK).parent().unwrap();
    assert!(std::env::split_paths(parts[2]).any(|d| d == own), "{first}");
    assert_eq!(parts[3], "alpha", "{first}");
    assert_eq!(parts[4], "xterm-256color", "{first}");

    // The value is the pane's process's alone: in no answer of the API
    // and in no file of the station (the pane's record is in the database).
    for (method, params) in [
        ("pane.list", json!({})),
        ("station.doctor", json!({})),
        ("log.query", json!({})),
        ("notify.list", json!({})),
    ] {
        let v = s.call(method, params).to_string();
        assert!(!v.contains(SECRET), "{method}: {v}");
    }
    let doctor = s.call("station.doctor", json!({})).to_string();
    assert!(
        doctor.contains("an agent started from now on has what /bin/bash sets"),
        "{doctor}"
    );
    let mut files = vec![s.root.join("state"), s.root.join("config")];
    while let Some(at) = files.pop() {
        if at.is_dir() {
            files.extend(std::fs::read_dir(&at).unwrap().map(|e| e.unwrap().path()));
        } else if let Ok(bytes) = std::fs::read(&at) {
            let found = bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes());
            assert!(!found, "{}", at.display());
        }
    }

    // A plain shell pane is not given them: its shell reads its own files.
    let plain = s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "cwd": home, "args": ["-c", "echo thing-is-${OPENCODE_THING:-not-set}; sleep 60"]}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    s.wait_text(&plain, "thing-is-not-set");

    // What is added to the file is there for the next agent, with no
    // restart of the station.
    bashrc("export ADDED_LATER=yes\n");
    std::thread::sleep(std::time::Duration::from_millis(2200));
    let second = seen(&s, 2);
    assert_eq!(second.split('|').nth(1), Some("yes"), "{second}");

    // A shell file that waits: the agent starts all the same, after five
    // seconds, with the station's own variables, and the owner is told.
    bashrc("sleep 30\n");
    std::thread::sleep(std::time::Duration::from_millis(2200));
    let began = std::time::Instant::now();
    let third = seen(&s, 3);
    assert!(began.elapsed() < std::time::Duration::from_secs(15));
    let parts: Vec<&str> = third.split('|').collect();
    assert_eq!((parts[0], parts[1], parts[3]), ("", "", "alpha"), "{third}");
    let notices = s.call("notify.list", json!({})).to_string();
    assert!(
        notices.contains("started without your shell's variables")
            && notices.contains("/bin/bash did not answer in 5 seconds"),
        "{notices}"
    );
    // The next one does not wait again.
    let began = std::time::Instant::now();
    seen(&s, 4);
    assert!(began.elapsed() < std::time::Duration::from_secs(4));
}
