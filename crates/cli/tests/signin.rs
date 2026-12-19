//! #6. A program asks for a browser. Only the owner chooses where, and
//! starting a second login must invalidate the first.
#![cfg(unix)]
mod common;
use common::browser::{chrome, Page};
use common::*;
use serde_json::{json, Value};

const CLAUDE: &str = "https://claude.com/cai/oauth/authorize?state=private-example&redirect_uri=http%3A%2F%2Flocalhost%3A4567%2Fcallback";
const CODEX: &str =
    "https://auth.openai.com/oauth/authorize?redirect_uri=http://127.0.0.1:1455/auth/callback";

fn start(s: &Station, agent: &str, link: &str) -> String {
    let program = s.root.join(agent);
    std::fs::write(&program, format!("#!/bin/sh\n[ \"$1\" = --version ] && exit 0\n\"$BROWSER\" '{link}' || echo failed\necho https://claude.ai/oauth/Example12\nsleep 120\n")).unwrap();
    spandeck_terminal::sys::set_executable(&program).unwrap();
    let p = s.call(
        "pane.spawn",
        json!({"agent":agent,"program":program,"cwd":s.root.join("home")}),
    );
    let id = p["id"].as_str().unwrap();
    let text = s.wait_text(id, "Example12");
    assert!(!text.contains("failed"), "{text}");
    id.into()
}

fn request(s: &Station, id: &str, action: &str) -> Value {
    let p = s.call("pane.get", json!({"pane":id}));
    assert!(p["signin"].is_string(), "{p}");
    json!({"pane":id,"action":action,"ticket":p["signin"]})
}

#[test]
fn the_browser_request_is_private_scoped_and_replaced() {
    let s = Station::start("agent");
    let id = start(&s, "claude", CLAUDE);
    let codex = start(&s, "codex", CODEX);
    let get = request(&s, &id, "get");
    assert_eq!(s.call("signin.request", get.clone())["url"], CLAUDE);
    assert_eq!(
        s.call("signin.request", request(&s, &codex, "get"))["url"],
        CODEX
    );
    assert!(!s
        .call("pane.list", json!({}))
        .to_string()
        .contains("private-example"));
    for other in [&id, &codex] {
        for action in ["get", "open", "dismiss"] {
            let mut q = get.clone();
            q["action"] = json!(action);
            assert!(s.call_as_pane(other, "signin.request", q).is_err());
        }
    }
    for url in [
        CODEX.into(),
        CLAUDE.replace("localhost", "elsewhere.invalid"),
        CLAUDE.replace("claude.com", "claude.com.invalid"),
        format!("{CLAUDE}&redirect_uri=http://localhost:4567/callback"),
    ] {
        assert!(s
            .call_as_pane(&id, "signin.offer", json!({"url":url}))
            .is_err());
    }
    s.call_as_pane(&id, "signin.offer", json!({"url":CLAUDE}))
        .unwrap();
    assert!(s.try_call("signin.request", get).is_err());
    s.call("signin.request", request(&s, &id, "dismiss"));
    assert!(s.call("pane.get", json!({"pane":id}))["signin"].is_null());
}

#[test]
#[ignore = "merge tier: a real deck and a station browser"]
fn sign_in_chooser_and_a_temporary_browser() {
    let Some(chrome) = chrome() else { return };
    // Keep all external traffic on this machine. Verify that the private
    // browser actually tries the provider's origin before the return.
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_addr = proxy.local_addr().unwrap();
    proxy.set_nonblocking(true).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let wrapper = dir.path().join("chrome");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nexec '{}' --proxy-server=http://{proxy_addr} \"$@\"\n",
            chrome.display()
        ),
    )
    .unwrap();
    spandeck_terminal::sys::set_executable(&wrapper).unwrap();
    let (s, gateway) = Station::pair_with(&format!(
        "browser = {:?}\nbrowser_sandbox = false\n",
        wrapper.to_str().unwrap()
    ));
    wait_for("the remote station", 20, || gateway.sees(&s.name));
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://{addr}/callback");
    let id = start(
        &s,
        "claude",
        &CLAUDE.replace("localhost%3A4567", &addr.to_string()),
    );
    let page = Page::open(&gateway, 1200, 800);
    page.goto(&format!("#/s/{}/p/{id}", s.name));
    page.wait("the sign-in shortcut", "!!document.querySelector('.signin-choices') || Array.from(document.querySelectorAll('button')).find(b=> b.offsetWidth && /^(Sign in|Open sign-in)…$/.test(b.textContent))?.click()");
    page.wait(
        "all three choices",
        "document.querySelectorAll('.signin-option:enabled').length === 3",
    );
    page.wait(
        "the Claude fallback in Chat",
        "document.querySelector('[data-choice=device]').textContent.includes('claude.ai')",
    );
    page.js("document.querySelector('.signin-choices input').click(), document.querySelector('[data-choice=manual]').click()");
    page.wait(
        "the terminal shortcut",
        "!!document.querySelector('.signin-strip:not([hidden]) button')",
    );
    page.phone_screen();
    page.touches();
    page.wait("the terminal text", "document.querySelector('.pane')?.paneTerm?.term.buffer.active.getLine(0)?.translateToString().includes('claude.ai')");
    page.js("document.querySelector('.signin-strip button').click()");
    page.wait(
        "the manual preference on a phone",
        "document.querySelector('.signin-option.preferred')?.dataset.choice === 'manual'",
    );
    page.wait(
        "the device link",
        "document.querySelector('[data-choice=device]').textContent.includes('claude.ai')",
    );
    page.js("document.querySelector('[data-choice=station]').click()");
    page.wait(
        "the station browser on a phone",
        "document.querySelector('.signin-window .web-screen')?.clientHeight > 150",
    );
    let web = wait_for("the temporary pane", 10, || {
        s.call("pane.list", json!({}))
            .as_array()?
            .iter()
            .find(|p| p["browser"] == true)
            .cloned()
    });
    let frame = || s.call("browser.frame", json!({"pane":web["id"]}));
    wait_for("a private browser", 20, || {
        let v = frame();
        if v["starting"] == true {
            return None;
        }
        assert!(v["error"].is_null(), "{:?}", v["error"]);
        (v["private"] == true).then_some(())
    });
    wait_for("the private browser to request Claude", 10, || {
        use std::io::Read;
        let (mut stream, _) = proxy.accept().ok()?;
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(1)))
            .unwrap();
        let mut buf = [0; 512];
        let n = stream.read(&mut buf).ok()?;
        buf[..n]
            .starts_with(b"CONNECT claude.com:443 ")
            .then_some(())
    });
    drop(proxy);
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for socket in listener.incoming().take(4) {
            let mut stream = socket.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/html\r\n\r\n<title>Back</title>");
        }
    });
    s.call(
        "browser.do",
        json!({"pane":web["id"],"do":"navigate","url":format!("{url}/other?code=dummy#secret")}),
    );
    wait_for("the loopback return", 20, || {
        let v = frame();
        if v["title"] != "Back" {
            return None;
        }
        assert_eq!(v["url"], format!("{url}/other"));
        Some(())
    });
    assert!(!s
        .root
        .join("state/browser/pages")
        .join(web["id"].as_str().unwrap())
        .exists());
    s.call(
        "browser.do",
        json!({"pane":web["id"],"do":"navigate","url":format!("{url}?code=dummy")}),
    );
    page.wait(
        "back at the agent",
        "!document.querySelector('.signin-window') && !!document.querySelector('.pane .xterm')",
    );
    wait_for("the station forgot the request and browser", 10, || {
        (s.call("pane.get", json!({"pane":id}))["signin"].is_null()
            && s.try_call("pane.get", json!({"pane":web["id"]})).is_err())
        .then_some(())
    });
}

#[test]
#[ignore = "merge tier: phone terminal with a wrapped provider link"]
fn antigravity_offers_the_device_and_manual_paths() {
    if chrome().is_none() {
        return;
    }
    let s = Station::start("web");
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&state=example",
        "a".repeat(140)
    );
    let program = s.root.join("print-link");
    std::fs::write(&program, format!("#!/bin/sh\necho '{url}'\nsleep 90\n")).unwrap();
    spandeck_terminal::sys::set_executable(&program).unwrap();
    let p = s.call(
        "pane.spawn",
        json!({"agent":"antigravity","program":program,"cwd":s.root.join("home"),"cols":70}),
    );
    let id = p["id"].as_str().unwrap();
    s.wait_text(id, "accounts.google.com");
    let page = Page::open(&s, 390, 844);
    page.phone_screen();
    page.touches();
    page.goto(&format!("#/s/web/p/{id}"));
    page.wait("the phone terminal", "!!document.querySelector('.pane .xterm') || Array.from(document.querySelectorAll('button')).find(b => b.textContent==='Terminal' && b.offsetWidth)?.click()");
    page.wait(
        "the printed login link",
        "!!document.querySelector('.signin-strip:not([hidden]) button')",
    );
    page.js("document.querySelector('.signin-strip button').click()");
    page.wait("the device and manual choices", "document.querySelector('[data-choice=station]')?.disabled && document.querySelectorAll('.signin-option:enabled').length === 2 && document.querySelector('[data-choice=device]').textContent.includes('accounts.google.com')");
    // Inspect the argument instead of visiting Google.
    let destination = page.js("(() => {let link; window.open = u => {link=u}; document.querySelector('[data-choice=device]').click(); return link;})()");
    assert_eq!(destination, url);
}
