//! What must stay in sight, measured (ENHANCEMENTS.md, C-08; DECISIONS.md,
//! "What a review of 0.4.39 found"). A review of the Control Deck at 23
//! screen sizes found controls that could not be reached: Send under the
//! keyboard, a menu's last actions under the screen, an approval's Allow
//! and Deny gone while its reason was typed. These tests measure the same
//! things at the sizes it used, in a browser, so that they fail by a
//! number and a name when one of them comes back. A screen's size here is
//! the review's own figure for it; a keyboard is a visual viewport made
//! shorter, as the other browser tests stand in for one. No device was
//! measured.
mod common;

use common::browser::Page;
use common::*;
use serde_json::{json, Value};

/// (name, width, height, the height left above a keyboard, a finger's screen)
const SCREENS: &[(&str, u32, u32, u32, bool)] = &[
    ("folding phone, outer, upright", 382, 580, 302, true),
    ("folding phone, outer, on its side", 594, 368, 175, true),
    ("folding phone, open, upright", 780, 867, 430, true),
    ("folding phone, open, on its side", 1000, 585, 302, true),
    ("Duo portrait with status bar", 669, 951, 517, true),
    ("Duo open landscape", 951, 669, 323, true),
    ("Duo cover with side inset", 466, 678, 306, true),
    ("Duo split view", 385, 571, 273, true),
    ("Duo portrait at the old breakpoint", 669, 951, 440, true),
    ("phone, upright", 402, 874, 430, true),
    ("phone, on its side", 874, 402, 186, true),
    ("a small computer window", 800, 600, 0, false),
    ("a computer window", 1280, 720, 0, false),
];

fn said(text: &str) -> Value {
    json!({"transcript": {"type": "assistant", "message": {"id": format!("msg_{}", text.len()), "role": "assistant", "model": "claude-opus-5-5",
        "content": [{"type": "text", "text": text}],
        "usage": {"input_tokens": 100, "output_tokens": 250, "cache_read_input_tokens": 7000, "cache_creation_input_tokens": 50}}}})
}

fn size(page: &Page, w: u32, h: u32, touch: bool) {
    page.protocol(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": w, "height": h, "deviceScaleFactor": 1, "mobile": false}),
    );
    page.protocol(
        "Emulation.setTouchEmulationEnabled",
        json!({"enabled": touch, "maxTouchPoints": 1}),
    );
    page.wait(
        "the screen's size",
        &format!("innerWidth === {w} && innerHeight === {h}"),
    );
}

/// A keyboard: what is in sight is `tall` from the top. `0` takes it away.
fn keyboard(page: &Page, tall: u32) {
    if tall == 0 {
        page.js("(() => { if (!window.__vv) return true; const real = window.__vv; Object.defineProperty(window, 'visualViewport', { configurable: true, get: () => real }); real.dispatchEvent(new Event('resize')); return true; })()");
        return;
    }
    page.js(&format!(
        "(() => {{ const real = window.__vv || (window.__vv = window.visualViewport); \
           const now = {{ height: {tall}, width: window.innerWidth, offsetTop: 0, offsetLeft: 0, pageTop: 0, pageLeft: 0, scale: 1 }}; \
           Object.defineProperty(window, 'visualViewport', {{ configurable: true, get: () => now }}); \
           real.dispatchEvent(new Event('resize')); return true; }})()"
    ));
}

/// What of the conversation on screen is in sight.
const CHAT: &str = r#"(() => {
    const vv = window.visualViewport, top = Math.round(vv.offsetTop), bottom = Math.round(vv.offsetTop + vv.height);
    const root = [...document.querySelectorAll('.chat-pane, .phone-chat')].find(e => e.getBoundingClientRect().height > 0);
    if (!root) return null;
    const r = (e) => e.getBoundingClientRect(), q = (s) => root.querySelector(s);
    const seen = (e) => !!e && r(e).height > 0 && r(e).top >= top - 0.5 && r(e).bottom <= bottom + 0.5 && r(e).left >= -0.5 && r(e).right <= innerWidth + 0.5;
    const tall = (e) => (e && r(e).height > 0 ? Math.round(Math.max(0, Math.min(r(e).bottom, bottom) - Math.max(r(e).top, top))) : 0);
    const bar = document.querySelector('.phone-chat > .chat-bar, .chat-pane > .chat-bar, .phone-pane > .chat-bar');
    return {
        kbd: document.getElementById('app').classList.contains('kbd'), room: bottom - top,
        bar: tall(bar), log: tall(q('.chat-log')), dock: tall(q('.chat-dock')),
        box: seen(q('.chat-box')), send: seen(q('.chat-send')), boxTall: Math.round(r(q('.chat-box')).height),
        touch: matchMedia('(pointer: coarse)').matches,
    };
})()"#;

/// An approval's card: what of it is in sight, and the message box.
const APPROVAL: &str = r#"(() => {
    const vv = window.visualViewport, top = Math.round(vv.offsetTop), bottom = Math.round(vv.offsetTop + vv.height);
    const card = [...document.querySelectorAll('.approval.chat-card')].find(e => e.getBoundingClientRect().height > 0);
    if (!card) return null;
    const r = (e) => e.getBoundingClientRect();
    const seen = (e) => !!e && r(e).height > 0 && r(e).top >= top - 0.5 && r(e).bottom <= bottom + 0.5 && r(e).left >= -0.5 && r(e).right <= innerWidth + 0.5;
    const [allow, deny] = card.querySelectorAll('.approval-answer button');
    return { reason: seen(card.querySelector('input')), allow: seen(allow), deny: seen(deny), what: Math.round(r(card.querySelector('.approval-what')).height), room: bottom - top };
})()"#;

/// The menu that is open: inside the room in sight, and its last action
/// reachable by scrolling the menu itself.
const MENU: &str = r#"(() => {
    const vv = window.visualViewport, top = Math.round(vv.offsetTop), bottom = Math.round(vv.offsetTop + vv.height);
    const m = document.querySelector('.menu');
    if (!m) return null;
    const r = m.getBoundingClientRect(), items = [...m.querySelectorAll('.menu-item')], last = items[items.length - 1];
    m.scrollTop = m.scrollHeight;
    const l = last.getBoundingClientRect();
    const out = { items: items.length, inside: r.top >= top && r.bottom <= bottom && r.left >= 0 && r.right <= innerWidth, last: l.top >= top && l.bottom <= bottom + 0.5, tall: Math.round(r.height), room: bottom - top };
    m.scrollTop = 0;
    const f = items[0].getBoundingClientRect();
    out.first = f.top >= top - 0.5 && f.bottom <= bottom;
    return out;
})()"#;

fn shot(page: &Page, name: &str) {
    let Ok(dir) = std::env::var("SPANDECK_SHOTS") else {
        return;
    };
    use base64::Engine as _;
    let v = page.protocol("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD
        .decode(v["data"].as_str().unwrap())
        .unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(std::path::Path::new(&dir).join(name), png).unwrap();
}

/// A draft of so many lines in the message box on screen.
fn draft(page: &Page, lines: usize) {
    page.js(&format!("(() => {{ const b = [...document.querySelectorAll('.chat-box')].find(e => e.getBoundingClientRect().height > 0); b.value = Array({lines}).fill('a line of a draft').join('\\n'); b.dispatchEvent(new Event('input', {{ bubbles: true }})); return true; }})()"));
    std::thread::sleep(std::time::Duration::from_millis(200));
}

/// At each of the review's screen sizes, at rest and with a keyboard up:
/// the message box and Send are in sight with a draft of one, four and
/// eight lines, and the conversation keeps room to be read; the pane's
/// menu is inside the screen with its first and its last action reachable;
/// and an approval's reason, Allow and Deny are in sight while the reason
/// is typed. Before: on a folding phone's outer screen 44px of the
/// conversation were left above the keyboard and Send was under it with
/// four lines written; on its side nothing could be reached; twelve of a
/// menu's actions were under the screen; 9px of an approval's reason were
/// in sight and neither button.
#[test]
#[ignore = "merge tier: a station and a browser"]
fn what_is_needed_stays_in_sight_at_every_size() {
    let s = Station::start("alpha");
    let dir = s.root.join("home/mere");
    std::fs::create_dir_all(&dir).unwrap();
    let mut steps = vec![json!({"prompt": "Count the herons"})];
    for i in 0..12 {
        steps.push(said(&format!(
            "Reply {i}: nine herons, counted from `survey.csv`, and three egrets beside them on the far bank."
        )));
    }
    steps.push(json!({"turn_end": "ok"}));
    let spawn = |name: &str, script: Value| {
        let script = s.script_file(&script);
        s.call(
            "pane.spawn",
            json!({"agent": "claude", "name": name, "program": FAKE, "args": ["--script", script], "cwd": dir}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let pane = spawn(
        "a-pane-with-a-long-name",
        json!({"steps": steps, "on_input": [{"turn_end": "ok"}]}),
    );
    let asker = spawn(
        "asker",
        json!({"steps": [{"prompt": "Tidy the survey"}, {"permission": {"name": "Bash", "command": "rm -rf build && cargo build --release && ./target/release/survey --all --from data/survey.csv --to out/ && echo done with a long command that goes on for some while"}}, {"turn_end": "ok"}]}),
    );
    let page = Page::open(&s, 1280, 900);
    for (n, (name, w, h, kb, touch)) in SCREENS.iter().enumerate() {
        size(&page, *w, *h, *touch);
        page.protocol("Emulation.setSafeAreaInsetsOverride", json!({"insets":{
            "top": if *w==669 {82} else {0}, "right":if matches!(*w,951 | 466) {84} else {0}, "left":0, "bottom":if matches!(*w,951 | 466 | 669) {34} else {0}
        }}));
        page.goto("#/fleet");
        page.wait(
            "the fleet",
            "!document.querySelector('.chat-pane, .phone-chat')",
        );
        page.goto(&format!("#/s/alpha/p/{pane}"));
        page.wait(
            "the conversation",
            &format!("(v => !!v && v.log > 0 && v.box)({CHAT})"),
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
        let rest = page.js(CHAT);
        assert_eq!(
            (
                rest["kbd"].clone(),
                rest["box"].clone(),
                rest["send"].clone()
            ),
            (json!(false), json!(true), json!(true)),
            "{name}, at rest: {rest}"
        );
        assert!(
            rest["log"].as_u64().unwrap() >= 200,
            "{name}, at rest: {rest}"
        );
        let duo = matches!(*w, 466 | 951 | 669);
        if duo {
            let usable = *h - 34 - if *w == 669 { 82 } else { 0 };
            assert!(
                rest["bar"].as_u64().unwrap() <= 52
                    && rest["log"].as_u64().unwrap() * 4 >= u64::from(usable) * 3,
                "{name} at rest {rest}"
            );
            shot(&page, &format!("duo-{w}-rest.png"));
        }
        if *kb > 0 {
            page.js("[...document.querySelectorAll('.chat-box')].find(e => e.getBoundingClientRect().height > 0).focus()");
            keyboard(&page, *kb);
            std::thread::sleep(std::time::Duration::from_millis(500));
            for lines in [1, 4, 8] {
                draft(&page, lines);
                let v = page.js(CHAT);
                assert_eq!(
                    (v["kbd"].clone(), v["box"].clone(), v["send"].clone()),
                    (json!(true), json!(true), json!(true)),
                    "{name}, a keyboard up and {lines} lines written: {v}"
                );
                // The conversation keeps 90px and a quarter of the room at
                // the least (it had 44px, and 24px on a phone on its side),
                // and the box takes no more than three tenths of the room.
                let log = v["log"].as_u64().unwrap();
                assert!(
                    log >= 90
                        && log * 4 >= *kb as u64
                        && v["boxTall"].as_u64().unwrap() * 10 <= *kb as u64 * 3 + 20,
                    "{name}, a keyboard up and {lines} lines written: {v}"
                );
                if duo && lines == 1 {
                    let usable = *kb - if *w == 669 { 82 } else { 0 };
                    println!("{name} with keyboard {v}");
                    assert!(log * 100 >= u64::from(usable) * 65, "{name} typing {v}");
                    shot(&page, &format!("duo-{w}-writing.png"));
                }
                if lines == 4 {
                    shot(&page, &format!("sight-{n}-typing.png"));
                }
            }
            // The keys and an eight-line draft used to push the whole
            // Send target under the keyboard on the 385px split screen.
            if matches!(*w, 385 | 669 | 951 | 594 | 382) {
                page.js("document.querySelector('.chat-keys-btn').click()");
                draft(&page, 8);
                let v = page.js(CHAT);
                assert_eq!(v["send"], true, "{name}, with extra keys: {v}");
                page.js("document.querySelector('.chat-keys-btn').click()");
            }
            draft(&page, 0);
            page.js("document.activeElement.blur()");
            keyboard(&page, 0);
            page.wait(
                "the keyboard to be down",
                "!document.getElementById('app').classList.contains('kbd')",
            );
        }
        // A refresh during selection must not leave the old clipboard
        // contents in place when the owner presses Copy.
        if *w == 951 {
            page.js("(() => { const el=document.querySelector('.chat-log p'); const range=document.createRange(); range.selectNodeContents(el); getSelection().removeAllRanges(); getSelection().addRange(range); window.__selected=String(getSelection()); window.__drawn=document.querySelector('#app').dataset.draws; return true; })()");
            page.wait(
                "a refresh after selecting reply text",
                "window.__drawn !== document.querySelector('#app').dataset.draws",
            );
            assert_eq!(
                page.js("!!window.__selected && String(getSelection()) === window.__selected"),
                true
            );
            page.js("getSelection().removeAllRanges()");
            // A drawer and details overlay must leave the conversation in place.
            draft(&page, 1);
            page.js("window.__width = document.querySelector('.chat-log').offsetWidth");
            assert_eq!(page.js("document.querySelector('.sidebar').offsetWidth"), 0);
            page.js("document.querySelector('.chat-bar .fold-toggle-side').click()");
            page.wait("drawer above the pane", "document.querySelector('.sidebar').offsetWidth > 0 && document.querySelector('.chat-log').offsetWidth === window.__width");
            page.js("document.querySelector('.side-pref .fold-toggle-side').click()");
            page.wait(
                "drawer closed",
                "document.querySelector('.sidebar').offsetWidth === 0",
            );
            page.js("document.querySelector('.chat-bar .fold-toggle-head').click()");
            page.wait("details over the pane", "!!document.querySelector('.pane-details') && document.querySelector('.topbar').offsetHeight === 0");
            page.js("document.querySelector('.dialog-head button').click()");
            page.wait(
                "draft after the round trip",
                "document.querySelector('.chat-box').value === 'a line of a draft'",
            );
            draft(&page, 0);
        }
        // The pane's menu.
        page.js("[...document.querySelectorAll('.chat-more')].find(e => e.getBoundingClientRect().height > 0).click()");
        page.wait(
            "the pane's menu",
            "!!document.querySelector('.menu .menu-item')",
        );
        let menu = page.js(MENU);
        assert_eq!(
            (
                menu["inside"].clone(),
                menu["first"].clone(),
                menu["last"].clone()
            ),
            (json!(true), json!(true), json!(true)),
            "{name}, the pane's menu: {menu}"
        );
        assert!(menu["items"].as_u64().unwrap() >= 15, "{menu}");
        if n == 1 {
            shot(&page, "sight-menu.png");
        }
        page.press_key("Escape");
        page.wait("the menu to close", "!document.querySelector('.menu')");
        if duo {
            draft(&page, 1);
            page.js("document.querySelector('.chat-plus').click()");
            page.wait("hide input", "(b => !!b && (b.click(),true))([...document.querySelectorAll('.menu-item')].find(b=>b.textContent.includes('Hide message box')))");
            page.wait("read without losing the draft", "document.querySelector('.write-again')?.offsetWidth && !document.querySelector('.chat-box').offsetWidth");
            page.js("document.querySelector('.write-again').click()");
            page.wait("write again", "document.querySelector('.chat-box').value === 'a line of a draft' && document.querySelector('.chat-box').offsetWidth");
            draft(&page, 0);
            page.js("document.querySelector('.chat-switch button:not(.on)').click()");
            page.wait("the terminal", "document.querySelector('.pane')?.paneTerm?.term?.rows && document.querySelector('.composer-box')?.offsetHeight");
            for height in [0, *kb] {
                if height > 0 {
                    page.js("document.querySelector('.composer-box').focus()");
                    keyboard(&page, height);
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
                let term = page.js("(() => { const q=s=>document.querySelector(s), r=s=>q(s).getBoundingClientRect(); return {height:r('.term-body').height,rows:q('.pane').paneTerm.term.rows,send:r('.composer-row button[type=submit]').bottom,keys:r('.more-keys').width} })()");
                let usable =
                    if height == 0 { *h - 34 } else { height } - if *w == 669 { 82 } else { 0 };
                println!("{name} terminal {height} {term}");
                shot(&page, &format!("duo-{w}-terminal-{height}.png"));
                assert!(
                    term["height"].as_f64().unwrap()
                        >= f64::from(usable) * if height == 0 { 0.70 } else { 0.60 }
                        && term["rows"].as_u64().unwrap() >= 6
                        && term["keys"] == 44
                        && term["send"].as_f64().unwrap()
                            <= f64::from(if height == 0 { *h - 34 } else { height }),
                    "{name} terminal {height} {term}"
                );
            }
            page.js("document.activeElement.blur()");
            keyboard(&page, 0);
            page.js(
                "document.querySelector('.chat-switch button:not(.on),.zoomed .face-btn').click()",
            );
            page.wait(
                "back to Chat",
                "!!document.querySelector('.chat-box')?.offsetHeight",
            );
        }
        // An approval, at rest and with its reason being typed.
        page.goto(&format!("#/s/alpha/p/{asker}"));
        page.wait("the approval", &format!("!!{APPROVAL}"));
        std::thread::sleep(std::time::Duration::from_millis(300));
        let all = json!({"reason": true, "allow": true, "deny": true});
        let seen =
            |v: Value| json!({"reason": v["reason"], "allow": v["allow"], "deny": v["deny"]});
        assert_eq!(seen(page.js(APPROVAL)), all, "{name}, an approval");
        if *kb > 0 {
            page.js("[...document.querySelectorAll('.approval.chat-card input')].find(e => e.getBoundingClientRect().height > 0).focus()");
            keyboard(&page, *kb);
            std::thread::sleep(std::time::Duration::from_millis(500));
            let v = page.js(APPROVAL);
            assert_eq!(
                seen(v.clone()),
                all,
                "{name}, an approval's reason being typed: {v}"
            );
            assert!(
                v["what"].as_u64().unwrap() >= 30,
                "what is asked can be read: {v}"
            );
            shot(&page, &format!("sight-{n}-approval.png"));
            page.js("document.activeElement.blur()");
            keyboard(&page, 0);
            page.wait(
                "the keyboard to be down",
                "!document.getElementById('app').classList.contains('kbd')",
            );
        }
    }

    // A computer's window made shorter is not a keyboard: the bar at the
    // top stays, typing or not (1280 by 900 to 1280 by 690 hid it).
    size(&page, 1280, 900, false);
    page.goto(&format!("#/s/alpha/p/{pane}"));
    page.wait(
        "the conversation",
        &format!("(v => !!v && v.log > 0 && v.box)({CHAT})"),
    );
    page.js("[...document.querySelectorAll('.chat-box')].find(e => e.getBoundingClientRect().height > 0).focus()");
    size(&page, 1280, 690, false);
    std::thread::sleep(std::time::Duration::from_millis(1000));
    assert_eq!(
        page.js("[document.getElementById('app').classList.contains('kbd'), document.querySelector('.topbar').getBoundingClientRect().height > 20]"),
        json!([false, true]),
        "a shorter window, with the message box being typed in"
    );
    // (And the box is still the one typed in: the redraw that follows a
    // new size took its focus.)
    assert_eq!(
        page.js("document.activeElement.className"),
        json!("chat-box")
    );

    // Return. On a computer it sends. On a screen used with a finger it
    // starts a line at every width (a folding phone opened out sent an
    // unfinished message), and Ctrl with Enter sends.
    page.type_str("sent by the key");
    page.press_key("Enter");
    s.wait_text(&pane, "[fake] got: sent by the key");
    size(&page, 1000, 585, true);
    page.goto("#/fleet");
    page.wait(
        "the fleet",
        "!document.querySelector('.chat-pane, .phone-chat')",
    );
    page.goto(&format!("#/s/alpha/p/{pane}"));
    page.wait(
        "the conversation",
        &format!("(v => !!v && v.log > 0 && v.box)({CHAT})"),
    );
    page.js("[...document.querySelectorAll('.chat-box')].find(e => e.getBoundingClientRect().height > 0).focus()");
    assert_eq!(
        page.js("document.activeElement.className"),
        json!("chat-box")
    );
    page.type_str("not finished");
    page.press_key("Enter");
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!(
        (
            s.text(&pane).contains("not finished"),
            page.js("document.activeElement.value")
        ),
        (false, json!("not finished\n")),
        "Return starts a line on a finger's screen as wide as a computer's"
    );
    page.js("document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, cancelable: true }))");
    s.wait_text(&pane, "[fake] got: not finished");
}

/// A screen used with a finger and wider than a phone (a folding phone
/// opened out) is a finger's still: what is pressed in a conversation's bar
/// is a finger's size, and the conversation is read at this device's own
/// size. And three places that did not fit their room: a layout's row of
/// buttons, Station check, and a figure on Performance that was explained
/// only to a mouse. Before: the role chip was 16px tall there and the three
/// dots 30 by 26; a saved 24px reading size became 15px on unfolding; the
/// layout's row showed nothing of what was behind its edge and went back to
/// its start when the page was drawn again; Station check was a 495px table
/// in a 365px dialog.
#[test]
#[ignore = "merge tier: a station and a browser"]
fn a_fingers_screen_wider_than_a_phone_and_three_places_that_did_not_fit() {
    let s = Station::start("alpha");
    let dir = s.root.join("home/mere");
    std::fs::create_dir_all(&dir).unwrap();
    let spawn = |name: &str| {
        let script = s.script_file(&json!({"steps": [{"prompt": "Count the herons"}, said("Nine herons, counted from the far bank."), {"turn_end": "ok"}]}));
        s.call(
            "pane.spawn",
            json!({"agent": "claude", "name": name, "program": FAKE, "args": ["--script", script], "cwd": dir}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (lead, second) = (spawn("lead"), spawn("second"));
    let page = Page::open(&s, 1280, 900);
    page.js("(localStorage.setItem('spandeck.look.device', JSON.stringify({ chat: 24 })), true)");

    // Opened out, on its side: a finger's targets and this device's size.
    // (Loaded again: the size is read when the page starts. The page
    // before is marked, so that nothing is read from it.)
    let again = |page: &Page| {
        page.js("(window.__before = true, location.reload(), true)");
        page.wait(
            "the conversation, loaded again",
            &format!("!window.__before && (v => !!v && v.log > 0 && v.box)({CHAT})"),
        );
    };
    size(&page, 1000, 585, true);
    page.goto(&format!("#/s/alpha/p/{lead}"));
    again(&page);
    let v = page.wait(
        "the bar's targets",
        "(r => r && [Math.round(r.querySelector('.chat-more').getBoundingClientRect().height), Math.round(r.querySelector('.chat-more').getBoundingClientRect().width), Math.round(r.querySelector('.fold-toggle-head').getBoundingClientRect().height), Math.round(parseFloat(getComputedStyle(r.querySelector('.chat-log p')).fontSize))])(document.querySelector('.chat-pane'))",
    );
    assert!(
        v[0].as_i64().unwrap() >= 44
            && v[1].as_i64().unwrap() >= 44
            && v[2].as_i64().unwrap() >= 44,
        "the three dots and the details button are a finger's size: {v}"
    );
    assert_eq!(v[3], json!(24), "this device's reading size, opened out");
    shot(&page, "finger-wide.png");
    page.js("document.querySelector('.chat-title b').click()");
    page.wait("role in the details sheet", "[...document.querySelectorAll('.pane-details button')].some(b=>b.innerText==='Change role' && b.offsetHeight >= 44)");
    page.js("document.querySelector('.dialog-head button').click()");
    // A computer of the same width is as it was: nothing grows for a mouse.
    size(&page, 1000, 585, false);
    again(&page);
    let v = page.js("(r => [Math.round(r.querySelector('.role-chip').getBoundingClientRect().height), Math.round(parseFloat(getComputedStyle(r.querySelector('.chat-log p')).fontSize))])(document.querySelector('.chat-pane'))");
    assert!(
        v[0].as_i64().unwrap() < 30 && v[1].as_i64().unwrap() < 20,
        "a mouse's screen: {v}"
    );

    // A layout's row of buttons, longer than its room.
    s.call(
        "deck.layout.save",
        json!({"layout": {"name": "pair", "tree": {"dir": "row", "ratio": 500,
            "a": {"id": lead, "station": "alpha"}, "b": {"id": second, "station": "alpha"}}}}),
    );
    // Pin the optional sidebar so this layout still has to compact.
    page.js("localStorage.setItem('spandeck.fold.pin','1')");
    size(&page, 780, 867, true);
    page.goto("#/l/pair");
    let head = "document.querySelector('.lay-head.slides')";
    page.wait("the row says there is more to its right", &format!("(h => !!h && h.scrollWidth > h.clientWidth + 40 && h.classList.contains('more-right') && !h.classList.contains('more-left'))({head})"));
    shot(&page, "layout-head.png");
    page.js(&format!("({head}.scrollLeft = 120, true)"));
    page.wait(
        "and more to its left, once slid",
        &format!("{head}.classList.contains('more-left')"),
    );
    // Drawn again (a pane renamed is new data for the page): where it was.
    let draws = page.js("document.documentElement.dataset.draws");
    s.call(
        "pane.rename",
        json!({"pane": second, "name": "second-renamed"}),
    );
    page.wait("the page drawn again", &format!("document.documentElement.dataset.draws !== {draws} && document.body.innerText.includes('second-renamed')"));
    page.wait("the row where it was", &format!("(h => !!h && Math.abs(h.scrollLeft - 120) <= 2 && h.classList.contains('more-left'))({head})"));

    // Station check, on a phone: no wider than its dialog.
    // (Opened from the station's menu on a wide screen, then the screen
    // made a phone's: the dialog is the same one.)
    size(&page, 1280, 900, false);
    page.goto("#/fleet");
    page.wait(
        "the station's menu",
        "(b => !!b && (b.click(), true))(document.querySelector('.side-more'))",
    );
    page.wait("Check this station", "(i => !!i && (i.click(), true))([...document.querySelectorAll('.menu .menu-item')].find(i => i.textContent.includes('Check this station')))");
    page.wait("the check", "!!document.querySelector('.doctor-table tr')");
    size(&page, 365, 700, true);
    let fits = page.wait(
        "the check's rows",
        "(t => t && t.querySelectorAll('tr').length > 2 && [t.scrollWidth <= t.clientWidth + 1, t.getBoundingClientRect().right <= innerWidth, [...t.querySelectorAll('td')].every(d => d.getBoundingClientRect().right <= innerWidth + 0.5)])(document.querySelector('.doctor-table'))",
    );
    assert_eq!(
        fits,
        json!([true, true, true]),
        "Station check fits its dialog"
    );
    shot(&page, "station-check.png");
    page.press_key("Escape");

    // Performance: a tap on a figure says what it is.
    page.goto("#/perf");
    page.wait("a figure with words behind it", "!!document.querySelector('.perf-page td[title], .perf-page th[title], .perf-page dd[title], .perf-page span[title]')");
    let says = page.wait(
        "its words, on a tap",
        "(e => { if (!document.querySelector('.menu .menu-note')) { e.click(); return null; } return [document.querySelector('.menu .menu-note').textContent === e.title, e.title.length > 10]; })([...document.querySelectorAll('.perf-page [title]')].find(e => !e.closest('button, a, summary') && e.title && e.getBoundingClientRect().height > 0))",
    );
    assert_eq!(says, json!([true, true]));
    let seen = page.js("(r => [r.top >= 0, r.bottom <= innerHeight, r.left >= 0, r.right <= innerWidth, r.height > 20])(document.querySelector('.menu').getBoundingClientRect())");
    assert_eq!(
        seen,
        json!([true, true, true, true, true]),
        "the words are on the screen"
    );
    shot(&page, "perf-tap.png");
}

/// The station check as a text to share (DECISIONS.md, 17 Dec 2026), in
/// the deck: done when the Station check dialog has a button that shows
/// the text, to be read, with Copy under it; the text is the station's
/// scrubbed one (its top says so, and the station's name and a key the
/// check itself shows are not in it), put on the page as text; Copy puts
/// exactly that on the clipboard; and on a phone the text is folded to the
/// dialog's width with Copy in sight.
#[test]
#[ignore = "merge tier: a station and a browser"]
fn the_station_check_shows_a_text_to_share_and_copies_it() {
    // Shaped like a key, and put together here: no file holds it whole.
    let key = format!(
        "{}{}0123456789",
        ["sk", "ant", "api03", ""].join("-"),
        "PLANTEDplanted".repeat(2)
    );
    // A variable for panes whose name is the key: the check names it.
    let s = Station::start_with(
        "quimby-bench",
        &format!("[pane_env]\n\"{key}\" = \"x\"\n"),
        &[],
    );
    let page = Page::open(&s, 1280, 900);
    page.goto("#/fleet");
    page.wait(
        "the station's menu",
        "(b => !!b && (b.click(), true))(document.querySelector('.side-more'))",
    );
    page.wait("Check this station", "(i => !!i && (i.click(), true))([...document.querySelectorAll('.menu .menu-item')].find(i => i.textContent.includes('Check this station')))");
    page.wait("the check", "!!document.querySelector('.doctor-table tr')");
    // What the owner reads has the key and the station's name; nothing is
    // made to share until it is asked for. And the dialog opens at its
    // top: its one button is at its end, and it opened there (seen in
    // this test's first picture).
    let before = page.js("(d => [d.querySelector('.doctor-table').innerText.includes('PLANTED'), document.querySelector('.dialog-head').innerText.includes('quimby-bench'), !!d.querySelector('.doctor-share-make'), !d.querySelector('.doctor-share-text'), d.querySelector('.dialog-body').scrollTop === 0 && d.querySelector('.doctor-table tr').getBoundingClientRect().top >= d.querySelector('.dialog-body').getBoundingClientRect().top - 1])(document.querySelector('.dialog'))");
    assert_eq!(before, json!([true, true, true, true, true]));
    // On a wide screen a check's name is one line where it is one word
    // ("daemon" stood as "dae" over "mon", seen in this test's picture).
    let names = page.js("(rows => rows.filter(r => !r.cells[1].textContent.includes(' ') && !r.cells[1].textContent.includes('-')).every(r => r.cells[1].getClientRects().length && r.cells[1].firstChild.nodeType === 3 && (g => g.length === 1)((n => { const a = document.createRange(); a.selectNodeContents(n); return [...a.getClientRects()]; })(r.cells[1]))))([...document.querySelectorAll('.doctor-table tr')])");
    assert_eq!(names, json!(true), "a one-word name is on one line");
    shot(&page, "station-check-opened.png");
    page.js(
        "(document.querySelector('.doctor-share-make').scrollIntoView({ block: 'end' }), true)",
    );
    shot(&page, "station-check-share-offer.png");
    // The clipboard a browser gives a page over https, which a test's
    // page is not given: what is written to it is kept to be looked at.
    page.js("(() => { window.__copied = null; Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (t) => { window.__copied = t; } } }); return true; })()");
    page.js("(document.querySelector('.doctor-share-make').click(), true)");
    let text = page.wait(
        "the text to share",
        "(p => p && p.textContent.length > 200 && p.textContent)(document.querySelector('.doctor-share-text'))",
    );
    let text = text.as_str().unwrap();
    assert!(
        text.starts_with("spandeck station check, scrubbed for sharing\n")
            && text.contains("Left out, always:")
            && text.contains(&format!("spandeck   {} (", env!("CARGO_PKG_VERSION")))
            && text
                .lines()
                .any(|l| l.starts_with("warn pane environment ")),
        "{text}"
    );
    for private in ["quimby", "PLANTED", key.as_str(), "127.0.0.1"] {
        assert!(!text.contains(private), "{private} is in:\n{text}");
    }
    // As text: one text node, and no element made of it. Shown, and not
    // yet copied: Copy is the owner's press, after reading.
    let shown = page.js("(p => [p.childNodes.length === 1 && p.firstChild.nodeType === 3, p.children.length === 0, window.__copied === null, document.activeElement === document.querySelector('.doctor-share-copy')])(document.querySelector('.doctor-share-text'))");
    assert_eq!(shown, json!([true, true, true, true]));
    shot(&page, "station-check-share.png");
    page.js(
        "(p => (p.scrollTop = p.scrollHeight, true))(document.querySelector('.doctor-share-text'))",
    );
    shot(&page, "station-check-share-rows.png");
    page.js("(document.querySelector('.doctor-share-copy').click(), true)");
    let copied = page.wait(
        "the text on the clipboard, and said",
        "(window.__copied !== null && [...document.querySelectorAll('.toast')].some(t => t.textContent === 'Copied the text to share')) ? window.__copied === document.querySelector('.doctor-share-text').textContent : null",
    );
    assert_eq!(copied, json!(true));

    // On a phone: folded to the dialog's width, and Copy can be reached.
    size(&page, 365, 700, true);
    let fits = page.wait(
        "the text at a phone's width",
        "(p => p && innerWidth === 365 && [p.scrollWidth <= p.clientWidth + 1, p.getBoundingClientRect().right <= innerWidth, p.getBoundingClientRect().left >= 0])(document.querySelector('.doctor-share-text'))",
    );
    assert_eq!(fits, json!([true, true, true]), "the text fits its dialog");
    // (What said "Copied" stands over the foot of a phone's screen for a
    // few seconds, as after any copy.)
    page.wait("the notice gone", "!document.querySelector('.toast')");
    let reach = page.js("(b => { b.scrollIntoView({ block: 'nearest' }); const r = b.getBoundingClientRect(); return [r.top >= 0, r.bottom <= innerHeight, r.left >= 0, r.right <= innerWidth, document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2) === b]; })(document.querySelector('.doctor-share-copy'))");
    assert_eq!(
        reach,
        json!([true, true, true, true, true]),
        "Copy is on the screen"
    );
    shot(&page, "station-check-share-phone.png");
}

/// What is measured for a Files panel beside a pane: the pane (`pane` is
/// an expression for it), the panel, the pane's Send, and the list on the
/// left.
fn files_seen(page: &Page, pane: &str) -> Value {
    page.js(&format!(r#"((pane) => {{
        const r = (e) => (e ? (b => ({{ left: Math.round(b.left), right: Math.round(b.right), top: Math.round(b.top), bottom: Math.round(b.bottom), wide: Math.round(b.width) }}))(e.getBoundingClientRect()) : null);
        if (!pane) return null;
        const fx = document.getElementById('files-panel'), p = r(pane), f = r(fx), s = r(pane.querySelector('.chat-send'));
        return {{ pane: p, files: f, send: s, side: r(document.querySelector('.sidebar')),
            // How much of Send's width the panel lies over, and whether Send is inside its pane.
            covered: f && s ? Math.max(0, Math.min(s.right, f.right) - Math.max(s.left, f.left)) : 0,
            sendIn: !!s && s.wide > 0 && s.left >= p.left - 0.5 && s.right <= p.right + 0.5 && s.right <= innerWidth,
            touch: matchMedia('(pointer: coarse)').matches }};
    }})({pane})"#))
}

fn click(page: &Page, what: &str, el: &str) {
    page.wait(
        what,
        &format!("(e => e && !e.disabled ? (e.dispatchEvent(new MouseEvent('click', {{bubbles: true, cancelable: true}})), true) : false)({el})"),
    );
}

/// The least a pane is given beside something else (app.js, `PANE_LEAST`).
const LEAST: i64 = 300;

/// Files and a conversation, where there is room for one (ENHANCEMENTS.md,
/// A-04). The panel stands at the right of the window and the panes give it
/// its width. Before: on a folding phone opened out and on its side (1000
/// by 585) that left the conversation 272px, and in a small window (800 by
/// 600) 92px, with Send outside what was left. Now, where the pane would be
/// left with less than a pane's least width, Files takes the pane's whole
/// room and the pane has it back, as wide as it was, when Files is closed;
/// where there is room for both it stands beside, as before. What is
/// measured is the pane, not the window: in a layout of two panes in a
/// window where one pane has room beside the panel, each of two has not.
#[test]
#[ignore = "merge tier: a station and a browser"]
fn files_take_the_whole_pane_where_there_is_no_room_for_both() {
    let s = Station::start("alpha");
    let dir = s.root.join("home/mere");
    std::fs::create_dir_all(dir.join("out")).unwrap();
    std::fs::write(dir.join("survey.csv"), b"herons,9\n").unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    let spawn = |name: &str| {
        let script = s.script_file(&json!({"steps": [{"prompt": "Count the herons"}, said("Nine herons, counted from the far bank."), {"turn_end": "ok"}], "on_input": [{"turn_end": "ok"}]}));
        s.call(
            "pane.spawn",
            json!({"agent": "claude", "name": name, "program": FAKE, "args": ["--script", script], "cwd": dir}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (lead, second) = (spawn("lead"), spawn("second"));
    let page = Page::open(&s, 1280, 900);
    let fx = "document.getElementById('files-panel')";
    let one = "document.querySelector('.chat-pane')";
    // What is not as it should be, at every size: said together at the end.
    let mut wrong: Vec<String> = vec![];
    let same = |a: &Value, b: &Value| {
        ["left", "right", "top", "bottom"]
            .iter()
            .all(|k| (a[k].as_i64().unwrap() - b[k].as_i64().unwrap()).abs() <= 1)
    };

    // (name, width, height, a finger's screen, is there room for both)
    for (n, (name, w, h, touch, room)) in [
        ("folding phone, open, on its side", 1000, 585, true, true),
        ("a small computer window", 800, 600, false, false),
        ("a computer window", 1280, 720, false, true),
    ]
    .iter()
    .enumerate()
    {
        size(&page, *w, *h, *touch);
        page.goto("#/fleet");
        page.wait("the fleet", "!document.querySelector('.chat-pane')");
        page.goto(&format!("#/s/alpha/p/{lead}"));
        page.wait(
            "the conversation",
            &format!("(v => !!v && v.log > 0 && v.box)({CHAT})"),
        );
        std::thread::sleep(std::time::Duration::from_millis(400));
        let before = files_seen(&page, one);
        assert_eq!(before["sendIn"], json!(true), "{name}: {before}");
        click(
            &page,
            "the pane's folder",
            "document.querySelector('.chat-pane .chat-cwd.opens')",
        );
        page.wait(
            "the panel, with the folder's files",
            &format!("[...({fx}?.querySelectorAll('.fx-row .fx-name') || [])].some(e => e.textContent === 'survey.csv')"),
        );
        std::thread::sleep(std::time::Duration::from_millis(400));
        let v = files_seen(&page, one);
        println!("{name}, Files open: {v}");
        shot(&page, &format!("files-{n}.png"));
        let whole = same(&v["files"], &before["pane"]);
        // The one thing that must hold at every size: the conversation has
        // a pane's least width beside the panel, or the panel has its room.
        if !(v["pane"]["wide"].as_i64().unwrap() >= LEAST && v["covered"] == json!(0) || whole) {
            wrong.push(format!(
                "{name}: the conversation is {}px wide beside Files, and Files lies over {}px of Send: {v}",
                v["pane"]["wide"], v["covered"]
            ));
        } else if whole == *room {
            wrong.push(format!("{name}: {v}, before {before}"));
        } else if *room {
            // Beside, as before: the pane gave the panel its width.
            assert!(
                (v["files"]["left"].as_i64().unwrap() - v["pane"]["right"].as_i64().unwrap()).abs()
                    <= 1
                    && v["pane"]["wide"].as_i64().unwrap()
                        == before["pane"]["wide"].as_i64().unwrap()
                            - v["files"]["wide"].as_i64().unwrap()
                    && v["sendIn"] == json!(true),
                "{name}: {v}, before {before}"
            );
        } else {
            // The whole pane and no more: the list on the left is still
            // there, and the conversation under the panel is as wide as
            // it was (nothing was fitted to a sliver).
            assert!(
                v["files"]["left"].as_i64().unwrap() >= v["side"]["right"].as_i64().unwrap()
                    && v["pane"]["wide"] == before["pane"]["wide"],
                "{name}: {v}, before {before}"
            );
            // The panel can be used there: a folder is opened in it.
            click(
                &page,
                "the folder out",
                &format!("[...{fx}.querySelectorAll('.fx-row')].find(r => r.querySelector('.fx-name')?.textContent === 'out')?.querySelector('.fx-tri')"),
            );
            // On a finger's screen Close is a finger's size.
            if *touch {
                let close = page.js(&format!("(b => [Math.round(b.width), Math.round(b.height)])({fx}.querySelector('.fx-close').getBoundingClientRect())"));
                assert!(
                    close[0].as_i64().unwrap() >= 44 && close[1].as_i64().unwrap() >= 44,
                    "{name}: Close is {close}"
                );
            }
        }
        click(&page, "Close", &format!("{fx}.querySelector('.fx-close')"));
        page.wait("the panel closed", &format!("!{fx}"));
        std::thread::sleep(std::time::Duration::from_millis(300));
        let after = files_seen(&page, one);
        assert!(
            same(&after["pane"], &before["pane"]) && after["sendIn"] == json!(true),
            "{name}, Files closed: {after}, before {before}"
        );
    }

    // Two panes side by side in a window where one pane has room beside
    // the panel: each of the two would be left 284px. Files takes the room
    // of the pane it was opened for; the other keeps its own.
    s.call(
        "deck.layout.save",
        json!({"layout": {"name": "pair", "tree": {"dir": "row", "ratio": 500,
            "a": {"id": lead, "station": "alpha"}, "b": {"id": second, "station": "alpha"}}}}),
    );
    size(&page, 1280, 720, false);
    page.goto("#/l/pair");
    let pane =
        |id: &str| format!("document.querySelector('.workspace .chat-pane[data-pane=\"{id}\"]')");
    page.wait(
        "both conversations",
        &format!(
            "!!{}?.querySelector('.chat-log p') && !!{}?.querySelector('.chat-log p')",
            pane(&lead),
            pane(&second)
        ),
    );
    std::thread::sleep(std::time::Duration::from_millis(400));
    let (a, b) = (
        files_seen(&page, &pane(&lead)),
        files_seen(&page, &pane(&second)),
    );
    click(
        &page,
        "the first pane's folder",
        &format!("{}.querySelector('.chat-cwd.opens')", pane(&lead)),
    );
    page.wait(
        "the panel, with the folder's files",
        &format!("[...({fx}?.querySelectorAll('.fx-row .fx-name') || [])].some(e => e.textContent === 'survey.csv')"),
    );
    std::thread::sleep(std::time::Duration::from_millis(400));
    let (v, other) = (
        files_seen(&page, &pane(&lead)),
        files_seen(&page, &pane(&second)),
    );
    println!("two panes, Files open for the first: {v}, the second {other}");
    shot(&page, "files-pair.png");
    if !(v["pane"]["wide"].as_i64().unwrap() >= LEAST || same(&v["files"], &a["pane"])) {
        wrong.push(format!(
            "two panes: the one Files was opened for is {}px wide beside it, the other {}px: {v}",
            v["pane"]["wide"], other["pane"]["wide"]
        ));
    } else {
        assert!(
            same(&v["files"], &a["pane"])
                && same(&other["pane"], &b["pane"])
                && other["sendIn"] == json!(true),
            "two panes: {v}, the second {other}, before {a} and {b}"
        );
    }
    click(&page, "Close", &format!("{fx}.querySelector('.fx-close')"));
    page.wait("the panel closed", &format!("!{fx}"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let (v, other) = (
        files_seen(&page, &pane(&lead)),
        files_seen(&page, &pane(&second)),
    );
    assert!(
        same(&v["pane"], &a["pane"]) && same(&other["pane"], &b["pane"]),
        "two panes, Files closed: {v} and {other}, before {a} and {b}"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // Open over a pane, and the window made wide enough for both: beside
    // it. Made narrow again: over it again.
    size(&page, 800, 600, false);
    page.goto(&format!("#/s/alpha/p/{lead}"));
    page.wait(
        "the conversation",
        &format!("(v => !!v && v.log > 0 && v.box)({CHAT})"),
    );
    click(
        &page,
        "the pane's folder",
        "document.querySelector('.chat-pane .chat-cwd.opens')",
    );
    let over = format!("(r => (f => !!f && Math.abs(f.left - r.left) <= 1 && Math.abs(f.right - r.right) <= 1)({fx}?.getBoundingClientRect()))({one}.getBoundingClientRect())");
    let beside = format!("(r => (f => !!f && Math.abs(f.left - r.right) <= 1 && r.width >= {LEAST})({fx}?.getBoundingClientRect()))({one}.getBoundingClientRect())");
    page.wait("the panel over the pane", &over);
    size(&page, 1280, 720, false);
    page.wait("the panel beside the pane, in a wider window", &beside);
    size(&page, 800, 600, false);
    page.wait("the panel over the pane again", &over);
}

/// What of a Watch is in sight: its agents, its conversation, and its two
/// tabs where it has them. `WATCH_EL` is the Watch on screen.
const WATCH_EL: &str =
    "[...document.querySelectorAll('.watch')].find(e => e.getBoundingClientRect().height > 0)";
fn watch_seen(page: &Page) -> Value {
    page.js(&format!(r#"((w) => {{
        if (!w) return null;
        const vv = window.visualViewport, top = Math.round(vv.offsetTop), bottom = Math.round(vv.offsetTop + vv.height);
        const r = (e) => e.getBoundingClientRect();
        const tall = (e) => (e && r(e).height > 0 ? Math.round(Math.max(0, Math.min(r(e).bottom, bottom) - Math.max(r(e).top, top))) : 0);
        const strip = w.querySelector('.watch-strip'), thread = w.querySelector('.watch-thread'), side = w.querySelector('.watch-side');
        // Every agent can be reached: in sight, or by scrolling what holds them.
        const scroller = [side, strip].find(e => r(e).height > 0 && e.scrollHeight > e.clientHeight + 1);
        const insight = (e) => r(e).height > 0 && r(e).top >= top - 0.5 && r(e).bottom <= bottom + 0.5;
        const rows = [...w.querySelectorAll('.watch-agent')], at = scroller ? scroller.scrollTop : 0;
        const reach = rows.length > 0 && rows.every(a => {{ if (scroller) a.scrollIntoView({{ block: 'nearest' }}); return insight(a); }});
        if (scroller) scroller.scrollTop = at;
        const tabs = [...w.querySelectorAll('.watch-tabs [role=tab]')].filter(t => r(t).height > 0);
        return {{ watch: tall(w), wide: Math.round(r(w).width), agents: tall(strip), side: tall(side), thread: tall(thread), reach,
            rows: w.querySelectorAll('.watch-agent').length, msgs: w.querySelectorAll('.watch-msg').length,
            tabs: tabs.map(t => t.textContent.trim()), on: tabs.find(t => t.getAttribute('aria-selected') === 'true')?.textContent.trim() || null,
            tabTall: tabs.length ? Math.min(...tabs.map(t => Math.round(r(t).height))) : 0 }};
    }})({WATCH_EL})"#))
}

/// Watch where it is short (ENHANCEMENTS.md, A-10). Watch is its agents
/// and, under them, what they say to each other. Before: on a folding
/// phone's outer screen on its side (594 by 368) the agents and the Open
/// buttons took the room, and the conversation had 25 of the Watch's 229px. Now,
/// where the Watch is short and its two parts stand one over the other, it
/// has two tabs, Agents and Conversation, and the one chosen has the room;
/// where there is room it is as it was. In a layout's cell too.
#[test]
#[ignore = "merge tier: a station and a browser"]
fn watch_is_two_tabs_where_it_is_short() {
    let s = Station::start("alpha");
    let dir = s.root.join("home/proj");
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    s.call(
        "project.new",
        json!({"path": dir, "panes": [{"name": "dev", "agent": "shell"}], "open": true}),
    );
    for name in ["claude", "builder", "reviewer"] {
        s.fake(
            json!({"steps": [{"wait_file": "go"}, {"turn_end": "Done."}]}),
            json!({"name": name, "project": "proj", "cwd": dir}),
        );
    }
    let dev = s
        .call("pane.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == json!("dev"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let says: Vec<Value> = (0..6)
        .map(|i| json!({"rpc": {"method": "msg.send", "params": {"to": "claude", "kind": "question", "body": format!("Question {i}: three wide shots still use the first-round layout. Keep them, or cut them to the new one?")}}}))
        .collect();
    s.fake(
        json!({"steps": says}),
        json!({"name": "critic", "project": "proj", "cwd": dir}),
    );
    let page = Page::open(&s, 1280, 900);
    let mut wrong: Vec<String> = vec![];
    let open = |page: &Page, at: &str| {
        page.goto("#/fleet");
        page.wait("the fleet", &format!("!{WATCH_EL}"));
        page.goto(at);
        page.wait(
            "the Watch, with its agents and what they said",
            &format!("(w => !!w && w.querySelectorAll('.watch-agent').length === 4 && w.querySelectorAll('.watch-msg').length === 6)({WATCH_EL})"),
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    let tab = |page: &Page, says: &str| {
        click(
            page,
            says,
            &format!("[...{WATCH_EL}.querySelectorAll('.watch-tabs [role=tab]')].find(t => t.textContent.trim().startsWith('{says}'))"),
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
    };

    // (name, width, height, a finger's screen, is it short)
    for (n, (name, w, h, touch, short)) in [
        ("folding phone, outer, on its side", 594, 368, true, true),
        ("phone, on its side", 874, 402, true, true),
        ("folding phone, outer, upright", 382, 580, true, false),
        ("folding phone, open, upright", 780, 867, true, false),
        ("a small computer window", 800, 600, false, false),
        ("a computer window", 1280, 720, false, false),
    ]
    .iter()
    .enumerate()
    {
        size(&page, *w, *h, *touch);
        open(&page, "#/s/alpha/w/proj");
        let v = watch_seen(&page);
        println!("{name}: {v}");
        shot(&page, &format!("watch-{n}.png"));
        let (watch, thread, agents) = (
            v["watch"].as_i64().unwrap(),
            v["thread"].as_i64().unwrap(),
            v["agents"].as_i64().unwrap(),
        );
        if !*short {
            // As it was: both in sight, and no tabs. (The outer screen
            // upright leaves the conversation 106px of 389: it is not
            // short, and is not changed.)
            if !(v["tabs"] == json!([]) && thread >= 100 && agents >= 40) {
                wrong.push(format!("{name}, where there is room: {v}"));
            }
            continue;
        }
        // Short: the conversation has the Watch's room but for the tabs.
        if thread < 120 || thread * 10 < watch * 6 {
            wrong.push(format!(
                "{name}: the conversation has {thread}px of the Watch's {watch}px, its agents {agents}px: {v}"
            ));
            continue;
        }
        assert_eq!(
            (
                v["tabs"].as_array().unwrap().len(),
                v["on"].clone(),
                v["agents"].clone()
            ),
            (2, json!("Conversation"), json!(0)),
            "{name}: {v}"
        );
        assert!(
            v["tabs"][0].as_str().unwrap().starts_with("Agents")
                && (!*touch || v["tabTall"].as_i64().unwrap() >= 44),
            "{name}: {v}"
        );
        // Agents: every one of them can be reached, and the room is theirs.
        tab(&page, "Agents");
        let a = watch_seen(&page);
        println!("{name}, Agents: {a}");
        shot(&page, &format!("watch-{n}-agents.png"));
        assert!(
            a["on"].as_str().unwrap().starts_with("Agents")
                && a["thread"] == json!(0)
                && a["side"].as_i64().unwrap() * 10 >= watch * 6
                && a["reach"] == json!(true)
                && a["rows"] == json!(4),
            "{name}, Agents: {a}"
        );
        // The tab chosen is kept when the page is drawn again for new data.
        let draws = page.js("document.documentElement.dataset.draws");
        s.call(
            "pane.rename",
            json!({"pane": dev, "name": format!("dev-{n}")}),
        );
        page.wait(
            "the page drawn again",
            &format!("document.documentElement.dataset.draws !== {draws}"),
        );
        std::thread::sleep(std::time::Duration::from_millis(300));
        let again = watch_seen(&page);
        assert!(
            again["on"].as_str().unwrap().starts_with("Agents") && again["thread"] == json!(0),
            "{name}, drawn again: {again}"
        );
        tab(&page, "Conversation");
        let c = watch_seen(&page);
        assert!(
            c["on"] == json!("Conversation")
                && c["thread"].as_i64().unwrap() == thread
                && c["agents"] == json!(0),
            "{name}, Conversation again: {c}"
        );
    }

    // In a layout's cell that is short (over a pane, in a window 585 tall).
    s.call(
        "project.layout.save",
        json!({"project": "proj", "layout": {"name": "studio", "tree": {"dir": "col", "ratio": 500,
            "a": {"id": "view.watch.w1"}, "b": {"pane": "claude"}}}}),
    );
    for (name, w, h, short) in [
        ("a cell in a short window", 1100, 585, true),
        ("a cell in a tall window", 1100, 1000, false),
    ] {
        size(&page, w, h, false);
        open(&page, "#/s/alpha/l/proj/studio");
        let v = watch_seen(&page);
        println!("{name}: {v}");
        shot(&page, &format!("watch-cell-{short}.png"));
        let (watch, thread) = (v["watch"].as_i64().unwrap(), v["thread"].as_i64().unwrap());
        if short && (thread < 120 || thread * 10 < watch * 6) {
            wrong.push(format!(
                "{name}: the conversation has {thread}px of the Watch's {watch}px: {v}"
            ));
        } else if short != (v["tabs"].as_array().unwrap().len() == 2)
            || (!short && (thread < 120 || v["agents"].as_i64().unwrap() < 40))
        {
            wrong.push(format!("{name}: {v}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What of a layout is on screen: the room its panes share, each pane's
/// width, the tabs where the panes are one at a time, and what is being
/// typed in.
fn layout_seen(page: &Page) -> Value {
    page.js(r#"(() => {
        const ws = document.querySelector('.workspace');
        if (!ws) return null;
        const vv = window.visualViewport, top = Math.round(vv.offsetTop), bottom = Math.round(vv.offsetTop + vv.height);
        const r = (e) => e.getBoundingClientRect();
        const seen = (e) => !!e && r(e).height > 0 && r(e).top >= top - 0.5 && r(e).bottom <= bottom + 0.5 && r(e).left >= -0.5 && r(e).right <= innerWidth + 0.5;
        const tall = (e) => (e && r(e).height > 0 ? Math.round(Math.max(0, Math.min(r(e).bottom, bottom) - Math.max(r(e).top, top))) : 0);
        const panes = [...ws.querySelectorAll('.pane, .view-cell')].filter(e => r(e).width > 0);
        const tabs = [...document.querySelectorAll('.lay-tabs [role=tab]')].filter(t => r(t).height > 0);
        const a = document.activeElement, typed = a?.closest?.('.workspace .pane');
        return { room: Math.round(r(ws).width), tall: tall(ws), sight: bottom - top,
            panes: panes.map(e => ({ id: e.dataset.pane || e.dataset.view, wide: Math.round(r(e).width), tall: tall(e) })),
            tabs: tabs.map(t => t.textContent.trim()), on: tabs.find(t => t.getAttribute('aria-selected') === 'true')?.textContent.trim() || null,
            tabTall: tabs.length ? Math.min(...tabs.map(t => Math.round(r(t).height))) : 0,
            kbd: document.getElementById('app').classList.contains('kbd'),
            typed: typed?.dataset.pane || null, what: a ? String(a.className).split(' ')[0] : null, draft: typed?.querySelector('.chat-box')?.value ?? null,
            box: seen(typed?.querySelector('.chat-box')), send: seen(typed?.querySelector('.chat-send')), log: tall(typed?.querySelector('.chat-log')),
            cols: typed?.paneTerm?.term.cols ?? null };
    })()"#)
}

/// A layout on a screen used with a finger and wider than a phone
/// (ENHANCEMENTS.md, B-10). Before: on a folding phone opened out, the
/// pane being typed in kept its share of the layout above the keyboard
/// (354 of 712px on its side), and upright two panes stood side by side at
/// 244px each, narrower than any phone. Now the pane being typed in has
/// the layout's room while the keyboard is up, and the others are back when
/// it goes down; and where a pane would be narrower than a pane's least
/// width the layout shows one pane at a time, as a phone does, with a tab
/// for each. A computer's layout is as its owner dragged it.
#[test]
#[ignore = "merge tier: a station and a browser"]
fn a_layout_on_a_fingers_screen_gives_the_pane_typed_in_its_room() {
    let s = Station::start("alpha");
    let dir = s.root.join("home/mere");
    std::fs::create_dir_all(&dir).unwrap();
    let spawn = |name: &str| {
        let script = s.script_file(&json!({"steps": [{"prompt": "Count the herons"}, said("Nine herons, counted from the far bank."), {"turn_end": "ok"}], "on_input": [{"turn_end": "ok"}]}));
        s.call(
            "pane.spawn",
            json!({"agent": "claude", "name": name, "program": FAKE, "args": ["--script", script], "cwd": dir}),
        )["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (lead, second) = (spawn("lead"), spawn("second"));
    let sh = s.call(
        "pane.spawn",
        json!({"agent": "shell", "name": "sh", "cwd": dir}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let row = |name: &str, a: &str, b: &str| {
        s.call(
            "deck.layout.save",
            json!({"layout": {"name": name, "tree": {"dir": "row", "ratio": 500,
                "a": {"id": a, "station": "alpha"}, "b": {"id": b, "station": "alpha"}}}}),
        );
    };
    row("pair", &lead, &second);
    row("desk", &lead, &sh);
    let page = Page::open(&s, 1280, 900);
    let mut wrong: Vec<String> = vec![];
    let chat =
        |id: &str| format!("document.querySelector('.workspace .chat-pane[data-pane=\"{id}\"]')");
    let open = |page: &Page, at: &str| {
        page.goto("#/fleet");
        page.wait("the fleet", "!document.querySelector('.workspace')");
        page.goto(at);
        page.wait(
            "the layout",
            "!!document.querySelector('.workspace .pane') && !!document.querySelector('.workspace .chat-log p')",
        );
        std::thread::sleep(std::time::Duration::from_millis(700));
    };
    let down = |page: &Page| {
        page.js("document.activeElement.blur()");
        keyboard(page, 0);
        page.wait(
            "the keyboard to be down",
            "!document.getElementById('app').classList.contains('kbd')",
        );
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    let wide = |v: &Value, id: &str| {
        v["panes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == json!(id))
            .map_or(0, |p| p["wide"].as_i64().unwrap())
    };

    // Opened out, on its side: two panes have room side by side.
    size(&page, 1000, 585, true);
    open(&page, "#/l/pair");
    let rest = layout_seen(&page);
    println!("on its side, at rest: {rest}");
    assert!(
        rest["panes"].as_array().unwrap().len() == 2
            && wide(&rest, &lead) >= LEAST
            && wide(&rest, &second) >= LEAST
            && rest["tabs"] == json!([]),
        "on its side, at rest: {rest}"
    );
    // One is typed in, and the keyboard comes up.
    page.js(&format!(
        "{}.querySelector('.chat-box').focus()",
        chat(&lead)
    ));
    keyboard(&page, 302);
    page.type_str("half a thought");
    std::thread::sleep(std::time::Duration::from_millis(700));
    let v = layout_seen(&page);
    println!("on its side, typing: {v}");
    shot(&page, "layout-typing.png");
    assert_eq!(
        (
            v["kbd"].clone(),
            v["typed"].clone(),
            v["what"].clone(),
            v["draft"].clone()
        ),
        (
            json!(true),
            json!(lead),
            json!("chat-box"),
            json!("half a thought")
        ),
        "on its side, typing: {v}"
    );
    if v["panes"].as_array().unwrap().len() != 1
        || (wide(&v, &lead) - v["room"].as_i64().unwrap()).abs() > 1
    {
        wrong.push(format!(
            "on its side, a keyboard up: the pane typed in is {}px of the layout's {}px, with {} beside it: {v}",
            wide(&v, &lead),
            v["room"],
            v["panes"].as_array().unwrap().len() - 1
        ));
    } else {
        assert!(
            v["box"] == json!(true) && v["send"] == json!(true) && v["log"].as_i64().unwrap() >= 90,
            "on its side, typing: {v}"
        );
    }
    // The keyboard goes down: the others are back where they were, and
    // what was written is still in its box.
    down(&page);
    let back = layout_seen(&page);
    assert!(
        back["panes"].as_array().unwrap().len() == 2
            && wide(&back, &lead) == wide(&rest, &lead)
            && wide(&back, &second) == wide(&rest, &second),
        "on its side, the keyboard down: {back}, at rest {rest}"
    );
    assert_eq!(
        page.js(&format!("{}.querySelector('.chat-box').value", chat(&lead))),
        json!("half a thought")
    );
    page.js(&format!("(b => {{ b.value = ''; b.dispatchEvent(new Event('input', {{ bubbles: true }})); return true; }})({}.querySelector('.chat-box'))", chat(&lead)));

    // A terminal typed in has the room too, and is fitted to it; it has
    // its own size back afterwards.
    open(&page, "#/l/desk");
    let term = format!("document.querySelector('.workspace .pane[data-pane=\"{sh}\"]')");
    page.wait(
        "the terminal",
        &format!("!!{term}?.paneTerm?.term.cols && !!{term}.querySelector('.xterm-rows')"),
    );
    std::thread::sleep(std::time::Duration::from_millis(500));
    page.js(&format!("({term}.paneTerm.focus(), true)"));
    let rest = layout_seen(&page);
    assert_eq!(
        rest["typed"],
        json!(sh),
        "the terminal has the keys: {rest}"
    );
    keyboard(&page, 302);
    std::thread::sleep(std::time::Duration::from_millis(900));
    let v = layout_seen(&page);
    println!("on its side, a terminal typed in: {v}, at rest {rest}");
    shot(&page, "layout-typing-term.png");
    if v["panes"].as_array().unwrap().len() != 1
        || (wide(&v, &sh) - v["room"].as_i64().unwrap()).abs() > 1
    {
        wrong.push(format!(
            "on its side, a keyboard up: the terminal typed in is {}px of the layout's {}px, {} columns: {v}",
            wide(&v, &sh),
            v["room"],
            v["cols"]
        ));
    } else {
        assert!(
            v["typed"] == json!(sh)
                && v["cols"].as_i64().unwrap() > rest["cols"].as_i64().unwrap() + 20,
            "a terminal typed in: {v}, at rest {rest}"
        );
    }
    down(&page);
    let cols = page.wait(
        "both panes again, the terminal at its own size",
        &format!("document.querySelectorAll('.workspace .pane').length === 2 && {term}?.paneTerm?.term.cols"),
    );
    assert_eq!(
        cols, rest["cols"],
        "the terminal's columns, the keyboard down"
    );

    // Opened out, upright: two panes side by side would be 244px each.
    // Pin the optional sidebar so this layout still has to compact.
    page.js("localStorage.setItem('spandeck.fold.pin','1')");
    size(&page, 780, 867, true);
    open(&page, "#/l/pair");
    let v = layout_seen(&page);
    println!("upright: {v}");
    shot(&page, "layout-one.png");
    let narrowest = v["panes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["wide"].as_i64().unwrap())
        .min()
        .unwrap();
    if narrowest < LEAST {
        wrong.push(format!(
            "upright: {} panes side by side, the narrowest {narrowest}px: {v}",
            v["panes"].as_array().unwrap().len()
        ));
    } else {
        // One at a time, a tab for each, a finger's size.
        assert_eq!(
            (
                v["panes"].as_array().unwrap().len(),
                wide(&v, &lead),
                v["tabs"].clone(),
                v["on"].clone()
            ),
            (
                1,
                v["room"].as_i64().unwrap(),
                json!(["lead", "second"]),
                json!("lead")
            ),
            "upright: {v}"
        );
        assert!(v["tabTall"].as_i64().unwrap() >= 44, "upright: {v}");
        click(
            &page,
            "the second pane's tab",
            "[...document.querySelectorAll('.lay-tabs [role=tab]')].find(t => t.textContent.trim() === 'second')",
        );
        page.wait(
            "the second pane",
            &format!("!!{} && !{}", chat(&second), chat(&lead)),
        );
        std::thread::sleep(std::time::Duration::from_millis(400));
        let v = layout_seen(&page);
        assert_eq!(
            (wide(&v, &second), v["on"].clone()),
            (v["room"].as_i64().unwrap(), json!("second")),
            "upright, the second tab: {v}"
        );
        // Typed in there: it is the one shown, and its box and Send are in sight.
        page.js(&format!(
            "{}.querySelector('.chat-box').focus()",
            chat(&second)
        ));
        keyboard(&page, 430);
        std::thread::sleep(std::time::Duration::from_millis(700));
        let v = layout_seen(&page);
        println!("upright, typing: {v}");
        shot(&page, "layout-one-typing.png");
        assert!(
            v["kbd"] == json!(true)
                && v["typed"] == json!(second)
                && v["what"] == json!("chat-box")
                && v["box"] == json!(true)
                && v["send"] == json!(true)
                && v["log"].as_i64().unwrap() >= 90
                && v["panes"].as_array().unwrap().len() == 1,
            "upright, typing: {v}"
        );
        down(&page);
        let v = layout_seen(&page);
        assert_eq!(
            (v["tabs"].clone(), v["on"].clone(), wide(&v, &second)),
            (
                json!(["lead", "second"]),
                json!("second"),
                v["room"].as_i64().unwrap()
            ),
            "upright, the keyboard down: {v}"
        );
        // Turned on its side there is room for both: they are side by side.
        size(&page, 1000, 585, true);
        page.wait("both panes", "document.querySelectorAll('.workspace .pane').length === 2 && !document.querySelector('.lay-tabs')");
    }

    // A computer's window of that size: its panes are as they were.
    size(&page, 780, 867, false);
    open(&page, "#/l/pair");
    let v = layout_seen(&page);
    println!("a computer's window, 780 wide: {v}");
    assert!(
        v["panes"].as_array().unwrap().len() == 2
            && v["tabs"] == json!([])
            && wide(&v, &lead) < LEAST,
        "a computer's window: {v}"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
