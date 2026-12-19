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

/// A page that plays: a note, and a bar that moves, once its button is pressed.
const TONE: &str = r#"<!doctype html><meta charset=utf-8><title>Tone</title>
<body style="margin:0;background:#024">
<button id=go style="position:absolute;left:20px;top:20px;width:200px;height:60px">Play</button>
<canvas id=c width=600 height=300 style="position:absolute;left:20px;top:100px"></canvas>
<script>
go.onclick = () => {
  const a = new AudioContext(), o = a.createOscillator(), g = a.createGain();
  o.frequency.value = 440; g.gain.value = 0.3; o.connect(g).connect(a.destination); o.start();
  const x = c.getContext('2d'); let n = 0;
  (function draw() { x.fillStyle = '#024'; x.fillRect(0, 0, 600, 300); x.fillStyle = '#fd0'; x.fillRect((n++ * 5) % 600, 0, 40, 300); requestAnimationFrame(draw); })();
  document.title = 'sounding';
};
</script>"#;

/// A whole Chrome or Chromium, which takes an extension (the one the tests
/// use otherwise is Chrome's "headless shell", which takes none).
fn whole_chrome() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("SPANDECK_CHROME_WHOLE") {
        return Some(p.into());
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let mut found = vec![];
    for base in [
        format!("{home}/.cache/ms-playwright"),
        format!("{home}/Library/Caches/ms-playwright"),
    ] {
        for entry in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            if !entry.file_name().to_string_lossy().starts_with("chromium-") {
                continue;
            }
            for sub in std::fs::read_dir(entry.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                for name in ["chrome", "Chromium.app/Contents/MacOS/Chromium"] {
                    let p = sub.path().join(name);
                    if p.is_file() {
                        found.push(p);
                    }
                }
            }
        }
    }
    found.sort();
    found.pop().or_else(|| {
        [
            "/usr/bin/google-chrome",
            "/usr/bin/chromium",
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ]
        .iter()
        .map(std::path::PathBuf::from)
        .find(|p| p.is_file())
    })
}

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
                "/tone.html" => ("text/html", TONE),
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
    let v = w.until("the first picture and title", |v| {
        v["title"] == "Page one" && v["jpeg"].is_string()
    });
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

    // The page is shown a browser a person uses, which it is: not one
    // that says it is run by a test, nor one with no window (the owner's
    // picture, 16 Dec 2026: Google's "Couldn't sign you in. This browser
    // or app may not be secure").
    let says = wait_for("what the browser says of itself", 10, || {
        let v = s.call("browser.do", json!({"pane": w.pane, "do": "self"}));
        v["text"].as_str().map(str::to_string)
    });
    assert!(says.starts_with("false|"), "navigator.webdriver: {says}");
    assert!(
        !says.contains("Headless") && says.contains("Google Chrome"),
        "{says}"
    );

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
    // Chrome can restore the edited page from its back/forward cache,
    // including the title that the file input set. Check where Back went
    // and reload for the fresh form required by the clipboard scenario.
    w.until("back at the first page", |v| {
        v["url"] == format!("{at}/index.html") && v["can_forward"] == true
    });
    w.act("reload", json!({}));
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
    // Cut takes the text out of the page only once this device has it
    // (found in a review of 0.4.39, 17 Dec 2026: with a browser that
    // refused the copy, the text was gone and on no clipboard).
    // (Whatever the box still holds from before is typed over.)
    w.click(100, 35, 3);
    w.act("input", json!({"events": [{"t": "text", "text": "cutme"}]}));
    w.title("typed: cutme");
    w.click(100, 35, 3);
    wait_for("the box's text to be selected", 10, || {
        (w.act("copy", json!({}))["text"] == "cutme").then_some(())
    });
    // A delayed clipboard response must never delete another selection.
    let prepared = w.act("prepare_cut", json!({}));
    assert_eq!(prepared["text"], "cutme");
    w.click(100, 35, 1);
    // Input is queued. Confirm Chrome has actually collapsed the selection
    // before simulating the delayed response from the clipboard.
    wait_for("the first selection to collapse", 10, || {
        (w.act("copy", json!({}))["text"] == "").then_some(())
    });
    let done = s.call(
        "browser.do",
        json!({"pane":w.pane,"do":"finish_cut","ticket":prepared["ticket"],"copied":true}),
    );
    assert_ne!(done["ok"], true);
    w.click(100, 35, 3);
    wait_for("the remote selection to return after the click", 10, || {
        (w.act("copy", json!({}))["text"] == "cutme").then_some(())
    });
    const CUT: &str = "document.querySelector('.web-keys').dispatchEvent(new KeyboardEvent('keydown', { key: 'x', code: 'KeyX', keyCode: 88, ctrlKey: true, bubbles: true, cancelable: true }))";
    page.js("(() => { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: () => Promise.reject(new Error('refused')) } }); document.execCommand = () => false; })()");
    page.js(CUT);
    page.wait(
        "the deck to say the copy was refused",
        "[...document.querySelectorAll('.toast.error')].some(t => /did not allow copying/.test(t.innerText))",
    );
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!(
        w.frame()["title"],
        "typed: cutme",
        "nothing was cut, since nothing was copied"
    );
    assert_eq!(
        w.act("copy", json!({}))["text"],
        "cutme",
        "and it is still selected"
    );
    page.js("Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: (t) => { window.__clip = t; return Promise.resolve(); } } })");
    page.js(CUT);
    // (A browser gives a title without the space at its end.)
    w.title("typed:");
    assert_eq!(page.js("window.__clip"), "cutme");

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
    // And what was typed into it, with the place in it: the next letter
    // goes after the others, not over them.
    page.js("(u => { u.value = 'www.'; u.setSelectionRange(4, 4); u.dispatchEvent(new Event('input', { bubbles: true })); })(document.querySelector('.web-url'))");
    s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "name": "a third"}),
    );
    page.wait(
        "the deck to draw the third pane",
        "[...document.querySelectorAll('.side-row')].some(r => /a third/.test(r.innerText))",
    );
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(
        page.js("(u => [document.activeElement === u, u.value, u.selectionStart, u.selectionEnd])(document.querySelector('.web-url'))"),
        json!([true, "www.", 4, 4]),
        "what was typed in the address box stays, and is not selected to be typed over"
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

/// The owner, 17 Dec 2026, of a film playing in a pane: "thats working, but
/// I cant hear the audio"; and of the design that was then tried between
/// two machines, a laptop and a phone: "yes lets build it so I can test it".
/// With its sound turned on, a pane is its page as one stream of picture
/// and sound, from the station's browser to the deck's; turned off, it is
/// pictures again and the station sends nothing.
#[test]
#[ignore = "merge tier: a station, a whole Chrome and a browser"]
fn a_browser_pane_plays_its_page_with_its_sound() {
    let Some(chrome) = whole_chrome() else {
        eprintln!("no whole Chrome on this machine: nothing checked");
        return;
    };
    let port = site();
    let s = Station::start_with(
        "web",
        &format!(
            "browser = {:?}\nbrowser_sandbox = false\n",
            chrome.to_str().unwrap()
        ),
        &[],
    );
    let made = s.call(
        "pane.spawn",
        json!({"browser": true, "url": format!("http://127.0.0.1:{port}/tone.html")}),
    );
    let w = Web {
        s: &s,
        pane: made["id"].as_str().unwrap().to_string(),
    };
    w.title("Tone");
    w.click(100, 50, 1);
    let v = w.title("sounding");
    assert_eq!(v["sound"], true, "the station's browser can send sound");
    assert_eq!(v["sounding"], false, "and sends none that nobody asked for");

    let page = Page::open(&s, 1200, 800);
    page.goto(&format!("#/s/web/p/{}", w.pane));
    page.wait(
        "the page's picture, and a button for its sound",
        "(() => { const i = document.querySelector('.pane.web-pane .web-img'), b = document.querySelector('.web-loud'); return !!i && i.naturalWidth > 100 && !!b && !b.hidden; })()",
    );
    // Pressed, as a person presses it.
    let press = || {
        page.protocol(
            "Runtime.evaluate",
            json!({"expression": "document.querySelector('.web-loud').click()", "userGesture": true}),
        )
    };
    press();
    page.wait(
        "the page as a stream that plays",
        // Seen, not only played (the owner, 17 Dec 2026: "the audio starts
        // and I can hear it fine but the video stops").
        "(() => { const c = document.querySelector('.web-video'), v = document.querySelector('.web-park video'); return !!c && !!v && !c.hidden && c.width > 100 && v.currentTime > 0.5 && !v.paused && c.getBoundingClientRect().width > 300 && getComputedStyle(c).display !== 'none'; })()",
    );
    assert_eq!(w.frame()["sounding"], true);
    // What arrives has the page's note in it.
    page.protocol(
        "Runtime.evaluate",
        json!({"userGesture": true, "expression": "(() => { const a = new AudioContext(), n = a.createAnalyser(), d = new Float32Array(2048); a.resume(); a.createMediaStreamSource(new MediaStream(document.querySelector('.web-park video').srcObject.getAudioTracks())).connect(n); window.heard = () => { n.getFloatTimeDomainData(d); return Math.max(...d.map(Math.abs)); }; })()"}),
    );
    page.wait("the page's sound", "window.heard() > 0.05");
    // What is drawn is the page: its bar, yellow, is somewhere in it.
    page.wait(
        "the page's moving bar in what is drawn",
        "(c => { const d = c.getContext('2d').getImageData(0, Math.round(c.height / 2), c.width, 1).data; for (let i = 0; i < d.length; i += 4) if (d[i] > 200 && d[i + 1] > 180 && d[i + 2] < 90) return true; return false; })(document.querySelector('.web-video'))",
    );
    // The deck draws itself again around the pane (another pane is made):
    // what is drawn of the stream stays, and goes on.
    s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "name": "another"}),
    );
    page.wait(
        "the deck to draw the new pane",
        "[...document.querySelectorAll('.side-row')].some(r => /another/.test(r.innerText))",
    );
    assert_eq!(
        page.js("(c => !c.hidden && c.isConnected && c.width > 100)(document.querySelector('.web-video'))"),
        true
    );
    assert_eq!(
        page.js("document.querySelector('.web-loud').getAttribute('aria-pressed')"),
        "true"
    );

    // A page where nothing moves is drawn too (Chrome captures a picture
    // only when a page changes): turned on again at the first test page,
    // which is still, the stream has its picture.
    press();
    page.wait(
        "the pictures again",
        "document.querySelector('.web-video').hidden",
    );
    w.act(
        "navigate",
        json!({"url": format!("http://127.0.0.1:{port}/index.html")}),
    );
    w.title("Page one");
    std::thread::sleep(std::time::Duration::from_millis(600));
    press();
    page.wait(
        "a still page in the stream",
        "(c => !c.hidden && c.width > 100)(document.querySelector('.web-video'))",
    );

    // Turned off: pictures again, and the station sends nothing.
    press();
    page.wait(
        "the pictures again",
        "document.querySelector('.web-video').hidden && !document.querySelector('.web-park') && document.querySelector('.web-loud').getAttribute('aria-pressed') === 'false'",
    );
    wait_for("the station to stop sending", 10, || {
        (w.frame()["sounding"] == false).then_some(())
    });
    s.call("pane.close", json!({"pane": w.pane}));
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
        (v["title"] == "Page two" && v["jpeg"].is_string()).then_some(v)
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

/// A zip of files that are stored as they are: (name, mode, what is in it).
fn zip_of(files: &[(&str, u32, &[u8])]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for b in data {
            c ^= u32::from(*b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xedb8_8320
                } else {
                    c >> 1
                };
            }
        }
        !c
    }
    let (mut out, mut list) = (vec![], vec![]);
    for (name, mode, data) in files {
        let at = out.len() as u32;
        let mut rest = vec![];
        rest.extend(crc(data).to_le_bytes());
        rest.extend((data.len() as u32).to_le_bytes());
        rest.extend((data.len() as u32).to_le_bytes());
        rest.extend((name.len() as u16).to_le_bytes());
        out.extend([0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend(&rest);
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(*data);
        list.extend([0x50, 0x4b, 0x01, 0x02, 20, 3, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        list.extend(&rest);
        list.extend([0u8; 8]);
        list.extend((mode << 16).to_le_bytes());
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&list);
    out.extend([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// The owner, 16 Dec 2026, of a station whose pane said its browser could
/// not be used: "If it's not installed for the machine spandeck should ask
/// to install it and do it itself". A station with no browser offers to
/// fetch one, and does: here from a stand-in for Google's list, a zip with
/// a stand-in for Chrome in it. That one says, as a real one does on some
/// systems, that it has no sandbox to use; the pane asks, and on the
/// owner's word it is started without.
/// Two things the owner found by looking (17 Dec 2026): "Add a pane" in a
/// layout offered no web browser, and the station's "Web browser…" setting
/// drew each choice's words pushed out of the dialog. With
/// `SPANDECK_SHOTS=<folder>` the two dialogs are saved as pictures.
#[test]
#[ignore = "merge tier: a station, its Chrome and a browser"]
fn the_deck_offers_a_web_browser_in_a_layout_and_its_setting_can_be_read() {
    let Some(chrome) = chrome() else {
        eprintln!("no Chrome on this machine: nothing checked");
        return;
    };
    let s = Station::start_with(
        "web",
        &format!(
            "browser = {:?}\nbrowser_sandbox = false\n",
            chrome.to_str().unwrap()
        ),
        &[],
    );
    let page = Page::open(&s, 1200, 900);
    let shot = |name: &str| {
        let Ok(dir) = std::env::var("SPANDECK_SHOTS") else {
            return;
        };
        use base64::Engine as _;
        let v = page.protocol("Page.captureScreenshot", json!({"format": "png"}));
        let png = base64::engine::general_purpose::STANDARD
            .decode(v["data"].as_str().unwrap())
            .unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
    };
    let press = |what: &str, sel: &str, text: &str| {
        page.wait(
            what,
            &format!("(() => {{ const b = [...document.querySelectorAll({sel:?})].find(b => !{text:?} || b.innerText.trim() === {text:?}); if (!b) return false; b.click(); return true; }})()"),
        );
    };

    // The setting: every choice's words are in the dialog, beside its dot.
    press(
        "the station's menu",
        "button[aria-label='More for web']",
        "",
    );
    press("Web browser… in it", ".menu-item", "Web browser…");
    let v = page.wait(
        "the choices of the setting",
        "(() => { const d = document.querySelector('.browser-setup'); const picks = d ? [...d.querySelectorAll('label.pick')] : []; if (!picks.length) return false; const box = d.closest('dialog, .dialog, .modal') || d.parentElement; const b = box.getBoundingClientRect(); return picks.map(l => { const i = l.querySelector('input').getBoundingClientRect(), t = l.querySelector('span').getBoundingClientRect(); return { gap: Math.round(t.left - i.right), inside: t.left >= b.left && t.right <= b.right + 1, words: l.querySelector('span').innerText }; }); })()",
    );
    shot("browser-setting.png");
    for pick in v.as_array().unwrap() {
        assert!(
            pick["inside"] == true && pick["gap"].as_i64().unwrap() < 40,
            "a choice's words are beside its dot and inside the dialog: {v}"
        );
    }
    assert!(
        v[0]["words"].as_str().unwrap().starts_with("Automatic"),
        "{v}"
    );
    press("Done", ".browser-setup button.primary", "Done");

    // A layout: Add pane offers a web browser, and opens one into it.
    press(
        "a new global layout",
        "button[aria-label='New global layout']",
        "",
    );
    press("Create", "form button.primary", "Create");
    press("Add pane", "button.add-pane", "");
    page.wait(
        "a web browser among the kinds",
        "(() => { const i = document.querySelector(\"input[name='pane-kind'][value='web']\"); if (!i || i.disabled) return false; i.click(); return true; })()",
    );
    shot("add-a-pane.png");
    press("Next", "form.add-pane button.primary", "Next");
    press(
        "a new browser pane",
        ".add-new button.add-start",
        "Open a new browser pane…",
    );
    page.wait(
        "the new pane's dialog, at Web browser",
        "(() => { const s = [...document.querySelectorAll('select')].find(s => [...s.options].some(o => o.value === 'browser')); return !!s && s.value === 'browser'; })()",
    );
    press("Start", "form button.primary", "");
    page.wait(
        "the browser pane in the layout",
        "!!document.querySelector('.pane.web-pane') && location.hash.includes('/l/')",
    );
}

#[test]
#[ignore = "merge tier: a station and a stand-in for the place browsers come from"]
fn a_station_with_no_browser_fetches_one_when_the_owner_says_so() {
    const CHROME: &str = "#!/bin/sh\ncase \" $* \" in *\" --no-sandbox \"*) echo \"$@\" > \"$0.args\"; echo 'not a browser at all' >&2;; *) echo 'FATAL: No usable sandbox! and so on' >&2;; esac\nexit 1\n";
    let zip = zip_of(&[
        ("chrome-test/chrome", 0o100755, CHROME.as_bytes()),
        (
            "chrome-test/notes/read me.txt",
            0o100644,
            b"a file beside it",
        ),
        ("chrome-test/also", 0o120777, b"notes/read me.txt"),
    ]);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = c.read(&mut buf).unwrap_or(0);
            let asked = String::from_utf8_lossy(&buf[..n]).to_string();
            let body: Vec<u8> = if asked.contains("GET /chrome.zip") {
                zip.clone()
            } else {
                let all: Vec<Value> = ["linux64", "linux-arm64", "mac-arm64", "mac-x64"]
                    .iter()
                    .map(|p| json!({"platform": p, "url": format!("http://127.0.0.1:{port}/chrome.zip")}))
                    .collect();
                json!({"channels": {"Stable": {"version": "1.2.3", "downloads": {"chrome": all}}}})
                    .to_string()
                    .into_bytes()
            };
            let _ = write!(
                c,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = c.write_all(&body);
        }
    });
    // No program of the machine's is on the station's path.
    let nowhere = tempfile::tempdir().unwrap();
    let s = Station::start_with(
        "web",
        "",
        &[
            (
                "SPANDECK_BROWSER_INDEX",
                &format!("http://127.0.0.1:{port}/list.json"),
            ),
            ("PATH", nowhere.path().to_str().unwrap()),
        ],
    );
    let made = s.call("pane.spawn", json!({"browser": true}));
    let w = Web {
        s: &s,
        pane: made["id"].as_str().unwrap().to_string(),
    };
    let state = |what: &str, f: &dyn Fn(&Value) -> bool| {
        wait_for(what, 30, || {
            let v = w.frame();
            f(&v).then_some(v)
        })
    };
    let v = state("the pane to say why it shows nothing", &|v| {
        v["error"].is_string() && v["starting"] != true
    });
    if v["fix"] != "install" {
        eprintln!(
            "this machine has a browser where a station looks for one: nothing checked ({})",
            v["error"]
        );
        return;
    }
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("spandeck can download one"),
        "{v}"
    );

    // The owner's word: it is fetched, unpacked into the station's own
    // folder, and tried.
    // (Asked and answered in the pane, with its own buttons.)
    let page = Page::open(&s, 1200, 800);
    page.goto(&format!("#/s/web/p/{}", w.pane));
    let press = |label: &str| {
        page.wait(
            &format!("the pane to offer {label:?}"),
            &format!("(() => {{ const b = [...document.querySelectorAll('.web-msg button')].find(b => b.innerText === {label:?}); if (!b) return false; b.click(); return true; }})()"),
        );
    };
    press("Download a browser");
    let v = state("the fetched browser to be tried", &|v| {
        v["fix"] == "sandbox"
    });
    assert!(
        v["error"].as_str().unwrap().contains("cannot be turned on"),
        "{v}"
    );
    // The station's setting (its menu in the deck) says the same: the one
    // it fetched is the one its panes use, and its sandbox was refused. A
    // program that is not a browser the station lists cannot be chosen.
    let setup = s.call("browser.setup", json!({}));
    assert_eq!(setup["using"], setup["own"]);
    assert!(
        setup["own"]
            .as_str()
            .unwrap()
            .ends_with("1.2.3/chrome-test/chrome"),
        "{setup}"
    );
    assert_eq!(setup["sandbox"], "refused");
    assert_eq!(setup["sandbox_off"], false);
    assert!(s
        .try_call("browser.setup", json!({"set": {"browser": "/bin/sh"}}))
        .is_err());
    let own = setup["own"].clone();
    let chose = s.call("browser.setup", json!({"set": {"browser": own}}));
    assert_eq!(chose["choice"], chose["own"]);
    assert_eq!(
        s.call("browser.setup", json!({"set": {"browser": "auto"}}))["choice"],
        Value::Null
    );
    let home = s.root.join("state/browser/chrome");
    assert_eq!(
        std::fs::read_to_string(home.join("path")).unwrap(),
        "1.2.3/chrome-test/chrome"
    );
    assert_eq!(
        std::fs::read(home.join("1.2.3/chrome-test/also")).unwrap(),
        b"a file beside it"
    );
    assert!(!home.join("download.zip").exists());
    assert!(
        !home.join("1.2.3/chrome-test/chrome.args").exists(),
        "it was not run without its sandbox unasked"
    );

    // The owner's word again: without its sandbox, and kept so.
    press("Run it without its sandbox");
    let v = state("the browser to be tried without its sandbox", &|v| {
        v["error"]
            .as_str()
            .is_some_and(|e| e.contains("did not start as a browser"))
    });
    assert_eq!(v["fix"], Value::Null);
    let args = std::fs::read_to_string(home.join("1.2.3/chrome-test/chrome.args")).unwrap();
    assert!(
        args.contains("--no-sandbox") && args.contains("--remote-debugging-pipe"),
        "{args}"
    );
    assert!(s.root.join("state/browser/no-sandbox").exists());
    assert_eq!(s.call("browser.setup", json!({}))["sandbox_off"], true);
    // And the barrier is asked for again from the setting.
    let again = s.call("browser.setup", json!({"set": {"sandbox": true}}));
    assert_eq!(again["sandbox_off"], false);
    assert!(!s.root.join("state/browser/no-sandbox").exists());
}
