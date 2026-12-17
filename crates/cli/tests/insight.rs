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
                if lines == 4 {
                    shot(&page, &format!("sight-{n}-typing.png"));
                }
            }
            draft(&page, 0);
            page.js("document.activeElement.blur()");
            keyboard(&page, 0);
            page.wait(
                "the keyboard to be down",
                "!document.getElementById('app').classList.contains('kbd')",
            );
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
        "(r => r && [Math.round(r.querySelector('.chat-more').getBoundingClientRect().height), Math.round(r.querySelector('.chat-more').getBoundingClientRect().width), Math.round(r.querySelector('.role-chip').getBoundingClientRect().height), Math.round(parseFloat(getComputedStyle(r.querySelector('.chat-log p')).fontSize))])(document.querySelector('.chat-pane'))",
    );
    assert!(
        v[0].as_i64().unwrap() >= 44
            && v[1].as_i64().unwrap() >= 44
            && v[2].as_i64().unwrap() >= 44,
        "the three dots and the role chip are a finger's size: {v}"
    );
    assert_eq!(v[3], json!(24), "this device's reading size, opened out");
    shot(&page, "finger-wide.png");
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
