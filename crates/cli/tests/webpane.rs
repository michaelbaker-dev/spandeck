//! A web browser in a pane (DECISIONS.md, "A web browser in a pane"). The
//! owner's words, 16 Dec 2026: "a new pane type, a web browser. This shows a
//! browser in spandeck from that station", and "Test videos, images, saving
//! files, uploading files, copy paste".
//!
//! What is checked, with a real Chrome on a station and a real page: the
//! pane shows the page and is used with the mouse and the keyboard; what is
//! selected in the page is copied; a file from the owner's device reaches
//! the page under its own name, and no other file of the station can be
//! handed to a page; what the page saves is kept on the station under the
//! name it asked for; the page's own question is asked; the pane's terminal
//! text says nothing of the page; and an agent cannot look at or drive it.
//! Then the Control Deck: the pane is drawn, and its address box leads.
//!
//! Merge tier: a station, its Chrome and a browser, about twenty seconds.
//!
//!   cargo test -p spandeck --test webpane -- --ignored
#![cfg(unix)]
mod common;
use common::browser::{chrome, Page};
use common::*;
use serde_json::{json, Value};
use std::io::{Read, Write};

const PAGE: &str = r#"<!doctype html><meta charset=utf-8><title>Page one</title>
<body style="margin:0;font:16px sans-serif">
<input id=box style="position:absolute;left:20px;top:20px;width:300px;height:30px">
<button style="position:absolute;left:20px;top:70px;width:140px;height:36px" onclick="document.title='clicked '+(window.n=(window.n||0)+1)">Count</button>
<button style="position:absolute;left:180px;top:70px;width:140px;height:36px" onclick="document.title='answer: '+prompt('Your name?','nobody')">Ask</button>
<a href="two.html" style="position:absolute;left:20px;top:130px;font-size:20px">Second page</a>
<a href="notes.txt" download="notes.txt" style="position:absolute;left:340px;top:130px;font-size:20px">Download</a>
<input id=file type=file style="position:absolute;left:20px;top:180px;width:300px;height:30px">
<p style="position:absolute;left:20px;top:220px;margin:0;font-size:20px">COPYME-7731 from the page</p>
<script>
box.addEventListener('input', () => { document.title = 'typed: ' + box.value; });
file.addEventListener('change', async () => { const f = file.files[0]; document.title = 'file: ' + f.name + ' ' + await f.text(); });
</script>"#;

/// A web site of three files, on this machine.
fn site() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = c.read(&mut buf).unwrap_or(0);
            let asked = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = asked.split_whitespace().nth(1).unwrap_or("/");
            let (kind, body) = match path {
                "/two.html" => ("text/html", "<!doctype html><title>Page two</title>two"),
                "/notes.txt" => ("text/plain", "these are the notes\n"),
                _ => ("text/html", PAGE),
            };
            let _ = write!(
                c,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    port
}

struct Web<'a> {
    s: &'a Station,
    pane: String,
}

impl Web<'_> {
    fn act(&self, act: &str, mut more: Value) -> Value {
        more["pane"] = json!(self.pane);
        more["do"] = json!(act);
        self.s.call("browser.do", more)
    }
    fn frame(&self) -> Value {
        self.s.call("browser.frame", json!({"pane": self.pane}))
    }
    fn click(&self, x: i64, y: i64, clicks: i64) {
        self.act(
            "input",
            json!({"events": [
                {"t": "mouse", "type": "move", "x": x, "y": y},
                {"t": "mouse", "type": "down", "x": x, "y": y, "button": 0, "buttons": 1, "clicks": clicks},
                {"t": "mouse", "type": "up", "x": x, "y": y, "button": 0, "clicks": clicks},
            ]}),
        );
    }
    /// The page's state, once `f` finds what it waits for in it.
    fn until(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        wait_for(what, 30, || {
            let v = self.frame();
            if v["starting"] == true {
                return None;
            }
            if let Some(e) = v["error"].as_str() {
                panic!("the browser pane says: {e}");
            }
            f(&v).then_some(v)
        })
    }
    fn title(&self, title: &str) -> Value {
        self.until(&format!("the page's title to be {title:?}"), |v| {
            v["title"] == title
        })
    }
}

#[test]
#[ignore = "merge tier: a station, its Chrome and a browser"]
fn a_browser_pane_shows_a_page_of_its_station_and_is_used_as_a_browser() {
    let Some(chrome) = chrome() else {
        eprintln!("no Chrome on this machine: nothing checked");
        return;
    };
    let port = site();
    let at = format!("http://127.0.0.1:{port}");
    // The Chrome the tests have is not a packaged one: on Linux it has no
    // sandbox of its own to use, which a throwaway station may do without.
    let s = Station::start_with(
        "web",
        &format!(
            "browser = {:?}\nbrowser_sandbox = false\n",
            chrome.to_str().unwrap()
        ),
        &[],
    );
    assert!(
        s.call("station.info", json!({}))["caps"]
            .as_array()
            .unwrap()
            .contains(&json!("browser")),
        "the station says it has browser panes"
    );
    let made = s.call(
        "pane.spawn",
        json!({"browser": true, "url": format!("{at}/index.html")}),
    );
    let w = Web {
        s: &s,
        pane: made["id"].as_str().unwrap().to_string(),
    };
    assert_eq!(made["name"], "browser");
    assert_eq!(made["browser"], true);

    // The page, as a picture, with its address and its title.
    let v = w.title("Page one");
    assert_eq!(v["url"], format!("{at}/index.html"));
    assert_eq!(
        v["can_back"], false,
        "there is nothing before the first page"
    );
    use base64::Engine;
    let jpeg = base64::engine::general_purpose::STANDARD
        .decode(v["jpeg"].as_str().expect("a picture of the page"))
        .unwrap();
    assert_eq!(jpeg[..3], [0xff, 0xd8, 0xff], "the picture is a JPEG");

    // The mouse and the keyboard.
    w.click(90, 88, 1);
    w.title("clicked 1");
    w.click(100, 35, 1);
    w.act(
        "input",
        json!({"events": [{"t": "text", "text": "héllo 日本"}]}),
    );
    w.title("typed: héllo 日本");

    // What is selected in the page is what Copy gives.
    w.click(60, 232, 1);
    w.click(60, 232, 2);
    w.click(60, 232, 3);
    let copied = wait_for("the selection", 10, || {
        let t = w.act("copy", json!({}))["text"]
            .as_str()?
            .trim()
            .to_string();
        (!t.is_empty()).then_some(t)
    });
    assert_eq!(copied, "COPYME-7731 from the page");

    // The page's own question is the owner's to answer.
    w.click(250, 88, 1);
    let v = w.until("the page's question", |v| v["dialog"].is_object());
    assert_eq!(v["dialog"]["message"], "Your name?");
    w.act("dialog", json!({"accept": true, "text": "Ada"}));
    w.title("answer: Ada");

    // A file from the owner's device: the page asks, the file is sent to
    // this pane, and the page has it under its own name.
    w.click(60, 193, 1);
    let v = w.until("the page to ask for a file", |v| v["chooser"].is_object());
    let sent = w.act(
        "upload",
        json!({"name": "my notes.txt", "data_b64": base64::engine::general_purpose::STANDARD.encode("from my device")}),
    );
    let path = sent["path"].as_str().unwrap().to_string();
    // No other file of the station is handed to a page.
    for other in [
        "/etc/hostname".to_string(),
        format!("{path}/../../../spandeck.db"),
    ] {
        let refused = s.try_call(
            "browser.do",
            json!({"pane": w.pane, "do": "files", "id": v["chooser"]["id"], "paths": [other]}),
        );
        assert!(refused.is_err(), "{other} was given to the page");
    }
    w.act("files", json!({"id": v["chooser"]["id"], "paths": [path]}));
    w.title("file: my notes.txt from my device");

    // What the page saves is kept on the station, under the name it gave.
    w.click(380, 142, 1);
    let v = w.until("the file to be saved", |v| v["saved"].is_object());
    let saved = std::path::PathBuf::from(v["saved"]["path"].as_str().unwrap());
    assert_eq!(saved.file_name().unwrap(), "notes.txt");
    assert_eq!(
        std::fs::read_to_string(&saved).unwrap(),
        "these are the notes\n"
    );

    // A link, and back.
    w.click(60, 142, 1);
    let v = w.title("Page two");
    assert_eq!(v["can_back"], true);
    w.act("back", json!({}));
    w.title("Page one");

    // The pane's terminal says nothing of the page: an agent can read it.
    let text = s.text(&w.pane);
    assert!(text.contains("web browser"), "{text}");
    assert!(
        !text.contains("127.0.0.1") && !text.contains("Page one"),
        "{text}"
    );
    // And an agent neither looks at a browser pane nor drives one.
    let agent = s.fake(json!([{"wait_ms": 600000}]), json!({}));
    for (method, params) in [
        ("browser.frame", json!({"pane": w.pane})),
        (
            "browser.do",
            json!({"pane": w.pane, "do": "navigate", "url": "http://example.com"}),
        ),
    ] {
        assert!(
            s.call_as_pane(&agent, method, params).is_err(),
            "an agent was allowed {method}"
        );
    }

    // In the Control Deck: the pane is drawn as the page, and the address
    // box leads to another.
    let page = Page::open(&s, 1200, 800);
    page.goto(&format!("#/s/web/p/{}", w.pane));
    page.wait(
        "the page's picture in the pane",
        "(() => { const i = document.querySelector('.pane.web-pane .web-img'); return !!i && i.naturalWidth > 100 && document.querySelector('.web-url').title === 'Page one'; })()",
    );
    // The owner's report, 16 Dec 2026: "When trying to enter a web url it
    // keeps loosing focus". The deck gives the keys to its current pane
    // whenever it draws itself again; not from the address box.
    page.js("document.querySelector('.web-url').focus()");
    s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "name": "another"}),
    );
    page.wait(
        "the deck to draw the new pane",
        "[...document.querySelectorAll('.side-row')].some(r => /another/.test(r.innerText))",
    );
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(
        page.js("document.activeElement === document.querySelector('.web-url')"),
        true,
        "the address box kept the keys"
    );
    page.js(&format!(
        "(() => {{ const u = document.querySelector('.web-url'); u.value = '127.0.0.1:{port}/two.html'; u.form.requestSubmit(); }})()"
    ));
    page.wait(
        "the address box to lead to the second page",
        "document.querySelector('.web-url').title === 'Page two'",
    );
    assert_eq!(
        page.js("document.querySelector('.pane.web-pane .kind-tag').innerText.toLowerCase()"),
        "web"
    );

    // Closed, its page is forgotten.
    s.call("pane.close", json!({"pane": w.pane}));
    assert!(!s.root.join("state/browser/pages").join(&w.pane).exists());
}

/// The owner's deck is one station's; the browser is another's. What the
/// owner asks goes from the first to the second as the owner's own request.
#[test]
#[ignore = "merge tier: two stations, a Chrome"]
fn a_browser_pane_of_another_station_is_used_through_this_one() {
    let Some(chrome) = chrome() else {
        eprintln!("no Chrome on this machine: nothing checked");
        return;
    };
    let port = site();
    let (b, a) = Station::pair_with(&format!(
        "browser = {:?}\nbrowser_sandbox = false\n",
        chrome.to_str().unwrap()
    ));
    wait_for("the stations to see each other", 30, || a.sees(&b.name));
    let far = |method: &str, params: Value| {
        a.call(
            "peer.call",
            json!({"station": b.name, "method": method, "params": params}),
        )
    };
    let made = far(
        "pane.spawn",
        json!({"browser": true, "url": format!("http://127.0.0.1:{port}/two.html")}),
    );
    let pane = made["id"].as_str().unwrap().to_string();
    let v = wait_for("the far page", 30, || {
        let v = far("browser.frame", json!({"pane": pane}));
        (v["title"] == "Page two").then_some(v)
    });
    assert!(v["jpeg"].as_str().is_some_and(|j| j.len() > 1000));
    far(
        "browser.do",
        json!({"pane": pane, "do": "navigate", "url": format!("127.0.0.1:{port}/index.html")}),
    );
    wait_for("the far page to follow the address", 30, || {
        (far("browser.frame", json!({"pane": pane}))["title"] == "Page one").then_some(())
    });
}
