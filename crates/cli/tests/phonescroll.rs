//! A terminal's history on a phone is scrolled by the phone (DECISIONS.md,
//! "On a phone a terminal's history is scrolled by the phone").
//!
//! The owner, 16 Nov 2026, on an iPhone, after a drag had been made to follow
//! the finger by the page's own arithmetic: "On the phone, all terminals are
//! choppy still, not like the chat window which is smooth.. have to fix
//! terminal to be like chat." No iPhone can be driven from here. What can be
//! shown is the structure that makes the chat smooth: the history is rows
//! that stay as drawn, inside an element the browser scrolls itself; a real
//! touch (the browser's own, not an event the page made up) scrolls it; no
//! move of the finger is refused; and the terminal draws nothing while it
//! moves.
//!
//! The scenario that runs on every change is in phase5.rs, beside the other
//! scenarios of a phone, so that it runs alongside them
//! (`a_terminals_history_on_a_phone_is_scrolled_by_the_phone`). Here: the
//! rest of it, for the merge tier, and the measure.
mod common;
use std::time::Duration;

use common::browser::{Page, T, TOP_ROW, WATCH};
use common::*;
use serde_json::{json, Value};

/// A phone: its width, and touches.
fn phone_of(s: &Station) -> Page {
    let page = Page::open(s, 390, 844);
    page.phone_screen();
    page.touches();
    page
}

fn shell(s: &Station, name: &str) -> String {
    s.call(
        "pane.spawn",
        json!({"program": "/bin/sh", "name": name, "cwd": s.root.join("home")}),
    )["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn paste(s: &Station, pane: &str, text: &str) {
    s.call(
        "pane.paste",
        json!({"pane": pane, "text": text, "enter": true}),
    );
}

/// A finger on the terminal, moved by (dx, dy) and lifted: a real touch.
fn drag(page: &Page, dx: f64, dy: f64, steps: u32) {
    page.touch_drag(&format!("{T}.body"), dx, dy, steps);
}

/// The rest: a pane another window holds (wider and taller than the phone),
/// the whole width, a full-screen program that listens for the mouse, a
/// program that prints faster than rows are made, and the lines the page
/// was not sent.
#[test]
#[ignore = "merge tier: the rest of a terminal's history on a phone, in a browser"]
fn the_rest_of_a_terminals_history_on_a_phone() {
    let s = Station::start("alpha");
    let pane = shell(&s, "wide");
    // A computer has the pane open, and so holds its size.
    // The compact phone now has nearly 750px for output. Make the
    // watched terminal tall enough to exercise vertical panning too.
    let desk = Page::open(&s, 1300, 1060);
    desk.goto(&format!("#/s/alpha/p/{pane}"));
    desk.wait(
        "the pane on the computer",
        "!!document.querySelector('.pane .xterm-rows')",
    );
    wait_for("the computer to hold the pane", 10, || {
        (s.pane(&pane)["cols"].as_u64().unwrap() > 100).then_some(())
    });
    paste(&s, &pane, "seq 1000 1400");
    s.wait_text(&pane, "1400");

    let phone = phone_of(&s);
    phone.goto(&format!("#/s/alpha/p/{pane}"));
    // Watched: at the phone's text size, wider and taller than its frame,
    // with the row the cursor is on in sight.
    let seen = phone.wait(
        "the pane watched, its history above it",
        &format!("(t => !!t && t.chan !== null && t.body.classList.contains('natural') && t.hist.lines > 300 && !t.hist.pending() && (b => (m => m.liveH > b.clientHeight && b.scrollTop >= m.liveTop && [b.scrollWidth > b.clientWidth + 100, getComputedStyle(b).overflowX, getComputedStyle(b).touchAction, t.hist.el.offsetWidth === t.term.element.offsetWidth,
            m.liveTop + (t.term.buffer.active.cursorY + 1) * m.lh <= b.scrollTop + b.clientHeight + 1])(t._metrics()))(t.body))({T})"),
    );
    assert_eq!(seen, json!([true, "auto", "manipulation", true, true]));
    // Sideways and up, by the browser.
    phone.js(&format!("{WATCH}({T})"));
    drag(&phone, -200.0, 0.0, 16);
    phone.wait(
        "the pane moved sideways",
        &format!("{T}.body.scrollLeft > 100"),
    );
    let top = phone.js(&format!("{T}.body.scrollTop")).as_f64().unwrap();
    drag(&phone, 0.0, 250.0, 16);
    drag(&phone, 0.0, 250.0, 16);
    phone.wait(
        "earlier output",
        &format!("(t => !t.following && t.body.scrollTop < {top} - 300)({T})"),
    );
    assert_eq!(
        phone.js("[seen.moves.some(e => e.defaultPrevented), seen.changed, seen.drawn]"),
        json!([false, 0, 0])
    );

    // The whole width: everything smaller, nothing to scroll sideways, the
    // history still above the screen and still the browser's to scroll.
    let button = |text: &str| {
        format!("(b => b ? (b.click(), true) : false)([...document.querySelectorAll('.phone-pane button')].find(b => b.innerText.trim() === '{text}'))")
    };
    phone.wait("Show whole width", &button("Show whole width"));
    let whole = phone.wait(
        "the pane whole",
        &format!("(t => t.body.classList.contains('letterbox') && t._hs < 0.6 && (b => [getComputedStyle(b).overflowX === 'hidden' && b.scrollLeft === 0, Math.abs(t.hist.el.getBoundingClientRect().width - b.clientWidth) < 2 && Math.abs(t.hist.el.getBoundingClientRect().left - b.getBoundingClientRect().left) < 2 && Math.abs(t.term.element.getBoundingClientRect().left - b.getBoundingClientRect().left) < 2, b.scrollHeight > b.clientHeight + 500,
            Math.abs(t.hist.el.getBoundingClientRect().bottom - t.term.element.getBoundingClientRect().top) < 1, getComputedStyle(b).overflowY])(t.body))({T})"),
    );
    assert_eq!(whole, json!([true, true, true, true, "auto"]));
    phone.js(&format!("{T}.toEnd()"));
    let top = phone.js(&format!("{T}.body.scrollTop")).as_f64().unwrap();
    drag(&phone, 0.0, 250.0, 16);
    drag(&phone, 0.0, 250.0, 16);
    phone.wait(
        "the whole pane's earlier output",
        &format!("(t => !t.following && !!t._read && t.body.scrollTop < {top} - 300)({T})"),
    );
    phone.wait("Show at text size", &button("Show at text size"));
    phone.wait(
        "the pane at text size again",
        &format!("(t => t.body.classList.contains('natural') && t._hs === 1 && t.hist.el.style.transform === '')({T})"),
    );

    // A program prints seven thousand lines, more than the terminal keeps,
    // while earlier output is being read: what is being read stays where it
    // is (up to ten thousand lines are kept for a reader).
    let reading = phone.wait(
        "earlier output being read",
        &format!("(t => !t.following && !!t._read && [t.body.scrollTop, {TOP_ROW}(t)])({T})"),
    );
    paste(&s, &pane, "seq 10001 17000");
    s.wait_text(&pane, "17000");
    let read = phone.wait(
        "the flood, seen from earlier output",
        &format!("(t => !t.pill.hidden && !t.hist.pending() && t.body.querySelector('.xterm-rows').innerText.includes('17000') && [t.body.scrollTop, {TOP_ROW}(t), t.hist.lines > 5000 && t.hist.lines <= 10100])({T})"),
    );
    assert_eq!(read, json!([reading[0], reading[1], true]));
    // Back at the live screen: the rows are the terminal's last lines, none
    // of them lost, and no more than five thousand (whole blocks of a
    // hundred go from the top).
    phone.js(&format!("{T}.pill.click()"));
    let kept = phone.wait(
        "the history after a flood",
        &format!("(t => t.following && (rows => [t.hist.lines <= 5000 && t.hist.lines >= 4900, rows.length === t.hist.lines, t.hist.chunks.some(c => c.gone),
            rows.slice(-200).every((r, i, all) => i === 0 || Number(r.textContent) === Number(all[i - 1].textContent) + 1), Math.abs(t.body.scrollTop - t._metrics().liveTop) < 700])([...t.hist.el.querySelectorAll('.hist-row')]))({T})"),
    );
    assert_eq!(kept, json!([true, true, false, true, true]));

    // A full-screen program that listens for the mouse is told to scroll
    // with wheel turns.
    paste(
        &s,
        &pane,
        "printf '\\033[?1049h\\033[H\\033[?1000h\\033[?1006h'; cat -v",
    );
    phone.wait(
        "the full-screen program",
        &format!("(t => t._alt && t._driven && t.term.modes.mouseTrackingMode !== 'none')({T})"),
    );
    // (The screen is taller than its frame: a drag first moves it in the
    // frame, then goes to the program.)
    drag(&phone, 0.0, -300.0, 12);
    drag(&phone, 0.0, -300.0, 12);
    s.wait_text(&pane, "^[[<65;");
    // (A touch stops what was still going on after the finger lifted, so
    // that no wheel turn arrives at the shell once the program has ended.)
    drag(&phone, 0.0, 0.0, 1);
    std::thread::sleep(Duration::from_millis(300));
    for _ in 0..2 {
        s.call("pane.input", json!({"pane": pane, "data": "\u{3}"}));
    }
    paste(&s, &pane, "printf '\\033[?1000l\\033[?1006l\\033[?1049l'");
    phone.wait(
        "the history again",
        &format!("(t => !t._alt && !t._driven && t.following)({T})"),
    );

    // Opened again, the page is sent the last 2,000 lines; the station has
    // 5,000, and gives the rest as text when asked.
    phone.reload();
    phone.wait(
        "the pane again, with the offer of earlier output",
        &format!("(t => !!t && t.chan !== null && t.body.classList.contains('natural') && t.hist.lines >= 1990 && t.hist.lines <= 2100 && !t.hist.pending() && !t.hist.top.hidden && !!t.hist.top.querySelector('button'))({T})"),
    );
    phone.js(&format!("(t => {{ t.body.scrollTop = 0; }})({T})"));
    let first = phone.wait(
        "the top of what the page has",
        &format!("(t => !t.following && t.hist.firstTexts(1)[0])({T})"),
    );
    phone.js(&format!("{T}.hist.top.querySelector('button').click()"));
    let got = phone.wait(
        "the earlier lines",
        &format!("(t => t.hist.lines > 4900 && [t.hist.top.textContent, t.hist.firstTexts(1)[0], {TOP_ROW}(t), t.following])({T})"),
    );
    assert!(
        got[0].as_str().unwrap().contains("from alpha's own record")
            && got[0].as_str().unwrap().contains("without colours"),
        "{got}"
    );
    // Its first line is three thousand earlier; and the line that was at
    // the top of the frame is still there.
    let n = |v: &Value| v.as_str().unwrap().trim().parse::<i64>().unwrap();
    assert!(n(&got[1]) < n(&first) - 2900, "{got} after {first}");
    // (Three rows above it, where the offer was, are the lines before it.)
    assert_eq!(
        (n(&got[2]), &got[3]),
        (n(&first) - 3, &json!(false)),
        "{got}"
    );
}

/// A pane that changes state over and over does not take the page from the
/// owner. What happened, 18 Nov 2026, on the owner's iPhone: a fault on the
/// station flipped one pane between "working" and "needs you" about once a
/// second for minutes; every flip was followed by a drawing of the whole page
/// and a toast whose words differed only by a timer, and "trying to scroll
/// doesn't always respond".
///
/// Here the flips are the station's own (`pane.report_agent`, as the pane),
/// ten a second for four seconds, on a phone's list long enough to scroll.
/// The owner, 13 Dec 2026: a finger held on a terminal on the phone selected
/// nothing, so the phone's own Copy never came up, and there was no easy way
/// to paste. The screen is text the phone selects, where the terminal drew
/// it; what is selected stays as it was while the pane prints; and Paste is
/// a key of the row, which puts the text at the cursor with no Enter.
#[test]
#[ignore = "merge tier: a station and a phone-sized browser"]
fn a_phone_selects_the_text_of_a_terminals_screen_and_pastes_into_it() {
    let s = Station::start("alpha");
    let pane = shell(&s, "sh");
    let phone = phone_of(&s);
    phone.goto(&format!("#/s/alpha/p/{pane}"));
    phone.wait(
        "the pane on the phone",
        &format!("(t => !!t && t.chan !== null && !!t.seltext)({T})"),
    );
    paste(&s, &pane, "echo copy-me-12345");
    s.wait_text(&pane, "copy-me-12345");
    // The word, in the layer and in what the terminal drew: the same row of
    // the screen, at the same place, and the layer is what a finger lands on.
    let word = "(root => { const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT); let n, hit = null;
        while ((n = w.nextNode())) { const i = n.data.indexOf('copy-me-12345'); if (i >= 0 && !n.data.includes('echo')) { hit = [n, i]; } }
        if (!hit) return null; const r = document.createRange(); r.setStart(hit[0], hit[1]); r.setEnd(hit[0], hit[1] + 13); return r; })";
    let seen = phone.wait(
        "the screen as text that can be selected",
        &format!("(t => {{ if (!t || !t.seltext) return null; const a = {word}(t.seltext.el), b = {word}(t.term.element.querySelector('.xterm-rows')); if (!a || !b) return null;
            const ra = a.getBoundingClientRect(), rb = b.getBoundingClientRect(), at = document.elementFromPoint(ra.left + 4, ra.top + ra.height / 2);
            return [getComputedStyle(t.seltext.el).userSelect, Math.abs(ra.left - rb.left) < 2, Math.abs(ra.top - rb.top) < 2, Math.abs(ra.width - rb.width) < 3, !!at && t.seltext.el.contains(at), t.seltext.rows.length === t.term.rows]; }})({T})"),
    );
    assert_eq!(seen, json!(["text", true, true, true, true, true]));

    // Selected, as the phone does it: what its Copy would take.
    let marked = phone.js(&format!(
        "(t => {{ const r = {word}(t.seltext.el), sel = getSelection(); sel.removeAllRanges(); sel.addRange(r); return [String(sel), t.seltext.selecting()]; }})({T})"
    ));
    assert_eq!(marked, json!(["copy-me-12345", true]));
    // The pane prints: the terminal shows it, and what is selected is as it was.
    paste(&s, &pane, "echo later-output");
    phone.wait(
        "the new output on the terminal",
        &format!("/^later-output/m.test([...{T}.term.element.querySelectorAll('.xterm-rows > div')].map(r => r.textContent).join('\\n'))"),
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        phone.js(&format!(
            "(t => [String(getSelection()), /later-output/.test(t.seltext.el.textContent)])({T})"
        )),
        json!(["copy-me-12345", false])
    );
    // Let go of: the layer is the screen again.
    phone.js("getSelection().removeAllRanges()");
    phone.wait(
        "the layer brought up to date",
        &format!("(t => t.seltext.rows.map(r => r.textContent).join('\\n') === [...Array(t.term.rows).keys()].map(y => t.term.buffer.active.getLine(t.term.buffer.active.viewportY + y).translateToString(true)).join('\\n') && /later-output/.test(t.seltext.el.textContent))({T})"),
    );

    // Paste, a key of the row: what the phone holds, at the cursor, no Enter.
    phone.js("(() => { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { readText: async () => 'pasted-from-the-phone', writeText: async () => {} } }); document.querySelector('.composer .paste-key').click(); return true; })()");
    s.wait_text(&pane, "pasted-from-the-phone");
    std::thread::sleep(Duration::from_millis(400));
    let text = s.call("pane.text", json!({"pane": pane}))["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().trim_end().to_string())
        .collect::<Vec<_>>();
    let rows: Vec<&String> = text
        .iter()
        .filter(|l| l.contains("pasted-from-the-phone"))
        .collect();
    assert_eq!(rows.len(), 1, "typed once and not run: {text:?}");
}

#[test]
#[ignore = "merge tier: a station and a browser (about ten seconds)"]
fn a_pane_that_flips_its_state_over_and_over_does_not_take_the_page() {
    use spandeck_core::client::Client;
    let s = Station::start("alpha");
    let critic = s.fake(json!({"steps": []}), json!({"name": "critic"}));
    let others: Vec<String> = (0..15)
        .map(|i| s.fake(json!({"steps": []}), json!({"name": format!("crew{i}")})))
        .collect();
    s.wait_text(&critic, "[fake] session");
    s.wait_text(others.last().unwrap(), "[fake] session");

    let page = phone_of(&s);
    page.wait(
        "the list, with every session",
        "document.querySelectorAll('.phone-recents .session-row').length === 16 && (m => m.scrollHeight > m.clientHeight + 400)(document.querySelector('main.phone-home'))",
    );
    // From now on: every toast about the pane, and every drawing of the page.
    page.js(
        "(() => { window.flood = { toasts: [] };
            new MutationObserver(l => { for (const m of l) for (const n of m.addedNodes) if (n.classList?.contains('toast') && /critic/.test(n.textContent)) flood.toasts.push(n.textContent); })
              .observe(document.getElementById('overlays'), { childList: true, subtree: true });
            return true; })()",
    );
    let draws = || {
        page.js("Number(document.getElementById('app').dataset.draws || 0)")
            .as_u64()
            .unwrap()
    };
    let top = || {
        page.js("document.querySelector('main.phone-home').scrollTop")
            .as_f64()
            .unwrap()
    };
    // (What the page drew for the panes that were started has been drawn.)
    std::thread::sleep(Duration::from_millis(1200));

    // The flood, as the pane itself: the words differ only by their timer.
    let mut as_pane = Client::connect(&s.paths().socket(), &s.pane_token(&critic)).unwrap();
    let pane = critic.clone();
    const FLIPS: u64 = 40;
    let began = std::time::Instant::now();
    let before = draws();
    let flood = std::thread::spawn(move || {
        for i in 0..FLIPS {
            let params = if i % 2 == 0 {
                json!({"pane": pane, "state": "needs_you",
                    "reason": format!("shows something in its terminal: • Working (1m {}s • esc to interrupt)", 10 + i / 2)})
            } else {
                json!({"pane": pane, "state": "working"})
            };
            as_pane.call("pane.report_agent", params).unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
        as_pane
    });

    // A finger on the list, a second into it: it moves the list, and stays
    // on the glass. Nothing is drawn under it, though the flips go on and
    // the page's own round (2.5 s) comes by.
    std::thread::sleep(Duration::from_millis(1000));
    let touch = |kind: &str, y: f64| {
        let points = if kind == "touchEnd" {
            json!([])
        } else {
            json!([{"x": 195.0, "y": y}])
        };
        page.protocol(
            "Input.dispatchTouchEvent",
            json!({"type": kind, "touchPoints": points}),
        );
    };
    touch("touchStart", 700.0);
    for i in 1..=10 {
        touch("touchMove", 700.0 - 30.0 * f64::from(i));
        std::thread::sleep(Duration::from_millis(20));
    }
    let under = draws();
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(100));
        touch("touchMove", 400.0);
    }
    let put = top();
    assert!(put > 200.0, "the finger moved the list: {put}");
    assert_eq!(
        draws(),
        under,
        "the page was drawn under a finger that was scrolling it"
    );
    touch("touchEnd", 0.0);
    // The finger lifted: what waited is drawn, and the list is where the
    // finger put it.
    page.wait(
        "the page drawn once the finger lifted",
        &format!("Number(document.getElementById('app').dataset.draws) > {under}"),
    );
    assert!(
        (top() - put).abs() <= 2.0,
        "the list was at {put} and is at {}",
        top()
    );

    // The pane says, in one line where it is listed, that its state is
    // changing rapidly; and in its own bar when it is opened.
    let lines = page.wait(
        "the line on the pane",
        &format!("(rows => rows.length && rows.every(r => r.querySelectorAll('.rapid-line').length === 1) && [rows.length, document.querySelectorAll('.rapid-line').length, rows[0].querySelector('.rapid-line').textContent])([...document.querySelectorAll('.session-row[data-pane=\"{critic}\"]')])"),
    );
    assert_eq!(lines[0], lines[1], "only that pane says so: {lines}");
    assert_eq!(
        lines[2],
        json!("state is changing rapidly (needs you ⇄ working)")
    );
    let pane_view = std::time::Instant::now();
    page.goto(&format!("#/s/alpha/p/{critic}"));
    page.wait(
        "the line in the pane's bar",
        "document.querySelectorAll('.chat-bar .rapid-line').length === 1 && document.querySelectorAll('.rapid-line').length === 1",
    );

    let mut as_pane = flood.join().unwrap();
    let took = began.elapsed().as_secs_f64();
    let drawn = draws() - before;
    // Two a second kept up (and four at once), and fewer once the pane is known to flip
    // (it is then looked at by the round). Before: one for every flip.
    assert!(
        drawn as f64 <= took * 2.0 + 4.0 && drawn < FLIPS / 2,
        "{drawn} drawings of the page in {took:.1} s of {FLIPS} flips"
    );
    assert!(
        pane_view.elapsed() < Duration::from_secs(3),
        "opening the pane was not slow"
    );

    // Where the pane ends is what the page shows: nothing was lost with
    // the changes that were not followed one by one.
    as_pane
        .call(
            "pane.report_agent",
            json!({"pane": critic, "state": "done"}),
        )
        .unwrap();
    page.wait(
        "the pane's last state",
        "document.querySelector('.chat-bar > .dot').classList.contains('done')",
    );
    page.goto("#/fleet");
    page.wait(
        "the pane's last state in the list",
        &format!("(r => !!r && !!r.querySelector('.dot.done'))(document.querySelector('.phone-recents .session-row[data-pane=\"{critic}\"]'))"),
    );

    // Twenty times "critic needs you", said once: one toast, and one unread
    // notice in the Inbox.
    let said = page.js("flood.toasts");
    assert_eq!(said.as_array().unwrap().len(), 1, "{said}");
    assert!(
        said[0].as_str().unwrap().starts_with("critic needs you"),
        "{said}"
    );
    assert_eq!(
        page.js("[...document.querySelectorAll('.topbar button')].find(b => b.innerText.startsWith('Inbox')).querySelector('.count')?.textContent"),
        json!("1")
    );
    // And the station's log was told, once, with the pane, the rate and the
    // two states.
    let told: Vec<Value> = wait_for("the report in the station's log", 10, || {
        let all: Vec<Value> = s
            .log("client.report")
            .into_iter()
            .map(|r| r["data"]["report"].clone())
            .filter(|r| r["what"] == "state-flood")
            .collect();
        (!all.is_empty()).then_some(all)
    });
    assert_eq!(told.len(), 1, "{told:?}");
    let t = &told[0];
    assert_eq!((&t["pane"], &t["name"]), (&json!(critic), &json!("critic")));
    assert!(t["per_min"].as_u64().unwrap() > 120, "{t}");
    let mut states: Vec<&str> = t["states"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    states.sort();
    assert_eq!(states, ["needs_you", "working"], "{t}");
}

/// A measure for docs/measurements.md: three quick drags over 3,000 lines of
/// history, with the page's processor slowed (`SPANDECK_THROTTLE`, 6 times
/// unless set), and what the page's own thread had to do meanwhile. It uses
/// nothing of the page but the terminal, so it runs the same against the
/// deck as it was before the history was the browser's to scroll.
#[test]
#[ignore = "takes measurements for a person to read; needs Chrome"]
fn measure_scrolling_a_terminals_history_on_a_phone() {
    let rate: f64 = std::env::var("SPANDECK_THROTTLE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6.0);
    let s = Station::start("alpha");
    let pane = shell(&s, "hist");
    let phone = phone_of(&s);
    phone.goto(&format!("#/s/alpha/p/{pane}"));
    phone.wait(
        "the terminal fitted to the phone",
        &format!("(t => !!t && t.control && t.chan !== null && t.term.cols < 60)({T})"),
    );
    // Lines with colours and bold, as an agent prints; or (`SPANDECK_PLAIN`)
    // numbers only, under which the deck as it was before does not lose the
    // finger (see docs/measurements.md).
    let plain = std::env::var("SPANDECK_PLAIN").is_ok();
    paste(
        &s,
        &pane,
        if plain {
            "seq 10001 13000; echo printed-all"
        } else {
            "i=0; while [ $i -lt 3000 ]; do printf '\\033[3%dm%04d\\033[0m the quick \\033[1mbrown\\033[0m fox jumps\\n' $((i%6+1)) $i; i=$((i+1)); done; echo printed-all"
        },
    );
    s.wait_text(&pane, "printed-all");
    phone.wait(
        "the end of the output",
        &format!("(t => t.body.querySelector('.xterm-rows').innerText.includes('printed-all') && t.term.buffer.active.baseY >= 2900 && !(t.hist && t.hist.pending()))({T})"),
    );
    std::thread::sleep(Duration::from_millis(1500));
    phone.protocol("Emulation.setCPUThrottlingRate", json!({"rate": rate}));
    phone.protocol("Performance.enable", json!({}));
    let at = format!("(t => t.flow ? t.body.scrollTop : t.term.buffer.active.viewportY * t.body.querySelector('.xterm-rows > div').getBoundingClientRect().height)({T})");
    phone.js(&format!(
        "(t => {{ const rec = window.rec = {{ frames: [], long: [], drawn: 0, t0: performance.now() }};
            const tick = (now) => {{ rec.frames.push(now); requestAnimationFrame(tick); }};
            requestAnimationFrame(tick);
            new PerformanceObserver(l => {{ for (const e of l.getEntries()) rec.long.push(e.duration); }}).observe({{ type: 'longtask' }});
            t.term.onRender(() => {{ rec.drawn += 1; }});
            return true; }})({T})"
    ));
    let metrics = || {
        let m = phone.protocol("Performance.getMetrics", json!({}));
        let get = |name: &str| {
            m["metrics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["name"] == json!(name))
                .and_then(|x| x["value"].as_f64())
                .unwrap_or(0.0)
        };
        [
            get("TaskDuration"),
            get("ScriptDuration"),
            get("LayoutDuration"),
            get("RecalcStyleDuration"),
        ]
    };
    let (from, before, started) = (
        phone.js(&at).as_f64().unwrap(),
        metrics(),
        std::time::Instant::now(),
    );
    for _ in 0..3 {
        drag(&phone, 0.0, 300.0, 12);
        std::thread::sleep(Duration::from_millis(1200));
    }
    let (wall, after, to) = (
        started.elapsed().as_millis(),
        metrics(),
        phone.js(&at).as_f64().unwrap(),
    );
    let seen = phone.js(
        "(r => { const gaps = r.frames.slice(1).map((t, i) => t - r.frames[i]).sort((a, b) => a - b), q = (p) => Math.round(gaps[Math.min(gaps.length - 1, Math.floor(gaps.length * p))] || 0);
            return { frames: gaps.length, median_ms: q(0.5), p95_ms: q(0.95), worst_ms: q(1), over_34_ms: gaps.filter(g => g > 34).length, over_100_ms: gaps.filter(g => g > 100).length,
              long_tasks: r.long.length, long_tasks_ms: Math.round(r.long.reduce((a, b) => a + b, 0)), terminal_drew: r.drawn }; })(window.rec)",
    );
    let ms = |i: usize| ((after[i] - before[i]) * 1000.0).round();
    println!(
        "MEASURE {}",
        json!({
            "native": phone.js(&format!("!!{T}.flow")), "plain": plain, "throttle": rate, "moved_px": (from - to).round(), "wall_ms": wall,
            "page": seen, "main_thread_ms": {"tasks": ms(0), "script": ms(1), "layout": ms(2), "style": ms(3)},
        })
    );
}

/// Pictures for a person to look at: `SPANDECK_SHOTS` names the folder.
#[test]
#[ignore = "takes pictures for a person to look at; needs Chrome"]
fn pictures_of_a_terminals_history_on_a_phone() {
    use headless_chrome::protocol::cdp::Page::CaptureScreenshotFormatOption::Png;
    let out = std::path::PathBuf::from(std::env::var("SPANDECK_SHOTS").expect("SPANDECK_SHOTS"));
    std::fs::create_dir_all(&out).unwrap();
    let s = Station::start("spark2");
    let pane = shell(&s, "build");
    let shot = |page: &Page, name: &str| {
        std::thread::sleep(Duration::from_millis(700));
        let png = page.tab.capture_screenshot(Png, None, None, true).unwrap();
        std::fs::write(out.join(format!("{name}.png")), png).unwrap();
    };
    // What a build prints: colours, bold, and more lines than a station sends.
    let build = "i=1; while [ $i -le 2600 ]; do printf '\\033[1;32m   Compiling\\033[0m crate-%04d v0.%d.0\\n\\033[33mwarning\\033[0m: unused variable \\033[1m`x%d`\\033[0m\\n \\033[38;5;39m-->\\033[0m src/lib.rs:%d:9\\n' $i $((i%9)) $i $((i%400)); i=$((i+1)); done; printf '\\033[1;32m    Finished\\033[0m in 41.2s\\n'";
    let phone = phone_of(&s);
    phone.goto(&format!("#/s/spark2/p/{pane}"));
    phone.wait(
        "the terminal fitted to the phone",
        &format!("(t => !!t && t.control && t.chan !== null && t.term.cols < 60)({T})"),
    );
    paste(&s, &pane, build);
    s.wait_text(&pane, "Finished");
    phone.wait(
        "the end of the build",
        &format!("(t => t.following && !t.hist.pending() && t.body.querySelector('.xterm-rows').innerText.includes('Finished'))({T})"),
    );
    shot(&phone, "1-live-screen");
    drag(&phone, 0.0, 300.0, 12);
    drag(&phone, 0.0, 300.0, 12);
    phone.wait(
        "earlier output",
        &format!("(t => !t.following && !!t._read)({T})"),
    );
    shot(&phone, "2-earlier-output");
    paste(&s, &pane, "echo done; date");
    phone.wait("the button for new output", &format!("!{T}.pill.hidden"));
    shot(&phone, "3-new-output-while-reading");
    // Opened again: the page has the last 2,000 lines, and offers the rest.
    phone.reload();
    phone.wait(
        "the offer of earlier output",
        &format!("(t => !!t && t.chan !== null && t.control && t.hist.lines + t.term.rows >= 2000 && !t.hist.pending() && !!t.hist.top.querySelector('button'))({T})"),
    );
    phone.js(&format!("(t => {{ t.body.scrollTop = 0; }})({T})"));
    shot(&phone, "4-top-of-what-the-page-has");
    phone.js(&format!("{T}.hist.top.querySelector('button').click()"));
    phone.wait("the earlier lines", &format!("{T}.hist.lines > 4900"));
    phone.js(&format!("(t => {{ t.body.scrollTop = 0; }})({T})"));
    shot(&phone, "5-earlier-lines-from-the-station");
    phone.js(&format!(
        "(t => {{ t.body.scrollTop = t._metrics().histTop + (t.hist.lines - 2000 - 12) * t.hist.th; }})({T})"
    ));
    shot(&phone, "6-where-fetched-lines-meet-the-pages-own");
    // A full-screen program: its screen alone.
    phone.js(&format!("{T}.toEnd()"));
    paste(
        &s,
        &pane,
        "printf '\\033[?1049h\\033[H\\033[7m full-screen program \\033[0m\\n\\nIt keeps its own history.\\nA drag is passed on to it.\\n'; cat -v",
    );
    phone.wait("the full-screen program", &format!("{T}._alt"));
    shot(&phone, "7-full-screen-program");
    s.call("pane.input", json!({"pane": pane, "data": "\u{3}"}));
    paste(&s, &pane, "printf '\\033[?1049l'");
    phone.wait("the history again", &format!("!{T}._alt"));

    // A pane a computer holds: at the phone's text size, scrolled both ways;
    // and its whole width.
    let desk = Page::open(&s, 1300, 800);
    desk.goto(&format!("#/s/spark2/p/{pane}"));
    desk.wait(
        "the pane on the computer",
        "!!document.querySelector('.pane .xterm-rows')",
    );
    wait_for("the computer to hold the pane", 10, || {
        (s.pane(&pane)["cols"].as_u64().unwrap() > 100).then_some(())
    });
    phone.reload();
    phone.wait(
        "the pane watched",
        &format!("(t => !!t && t.chan !== null && t.body.classList.contains('natural') && t.hist.lines > 300 && !t.hist.pending())({T})"),
    );
    shot(&phone, "8-held-by-a-computer");
    drag(&phone, 0.0, 300.0, 12);
    drag(&phone, -150.0, 0.0, 12);
    shot(&phone, "9-held-by-a-computer-earlier-and-sideways");
    phone.wait(
        "Show whole width",
        "(b => b ? (b.click(), true) : false)([...document.querySelectorAll('.phone-pane button')].find(b => b.innerText.trim() === 'Show whole width'))",
    );
    phone.wait(
        "the pane whole",
        &format!("{T}.body.classList.contains('letterbox')"),
    );
    phone.js(&format!("{T}.toEnd()"));
    shot(&phone, "10-whole-width");
    drag(&phone, 0.0, 200.0, 12);
    shot(&phone, "11-whole-width-earlier");
}

/// The owner's folding phone, open (14 Dec 2026): as wide as a computer, so
/// the phone's row of keys was not there, and its keyboard has no arrows: a
/// menu of an agent's could not be moved in. Where a finger is all there is,
/// a terminal has the row itself; where there is a mouse it has none.
#[test]
#[ignore = "merge tier: a station and browsers"]
fn a_terminal_on_a_wide_screen_with_only_a_finger_has_the_keys_a_keyboard_lacks() {
    let s = Station::start("alpha");
    let pane = shell(&s, "sh");
    let wide = Page::open(&s, 951, 669);
    wide.touches();
    wide.protocol(
        "Emulation.setEmulatedMedia",
        json!({"features": [{"name": "pointer", "value": "coarse"}, {"name": "any-pointer", "value": "coarse"}]}),
    );
    wide.goto(&format!("#/s/alpha/p/{pane}"));
    let t = "document.querySelector('.pane')?.paneTerm";
    wide.wait("the pane", &format!("(t => !!t && t.chan !== null)({t})"));
    assert_eq!(
        wide.js("document.querySelector('.term-keys').offsetHeight"),
        0
    );
    wide.js("document.querySelector('.more-keys').click()");
    let keys = wide.js(&format!(
        "(t => [innerWidth > 760, !!t.keys && !t.keys.hidden, [...t.keys.querySelectorAll('.key')].map(b => b.getAttribute('aria-label')).join(' '), t.keys.getBoundingClientRect().height >= 44])({t})"
    ));
    assert_eq!(
        keys,
        json!([
            true,
            true,
            "Esc Tab Up Down Left Right Enter Control C Paste",
            true
        ])
    );
    paste(&s, &pane, "cat -v");
    s.wait_text(&pane, "cat -v");
    std::thread::sleep(Duration::from_millis(300));
    wide.js(&format!(
        "(t => {{ for (const k of ['Down', 'Up', 'Enter']) t.keys.querySelector(`.key[aria-label=\"${{k}}\"]`).click(); }})({t})"
    ));
    s.wait_text(&pane, "^[[B^[[A");

    let mouse = Page::open(&s, 951, 669);
    mouse.goto(&format!("#/s/alpha/p/{pane}"));
    mouse.wait("the pane", &format!("(t => !!t && t.chan !== null)({t})"));
    assert_eq!(mouse.js(&format!("{t}.keys === null")), json!(true));
}

/// The owner's report from a folding phone held open (14 Dec 2026): the bar
/// at the top was wider than the screen, its last buttons were cut off and
/// could not be reached. It slides under a finger, its buttons are a
/// finger's size, and a redraw keeps the place it was slid to.
#[test]
#[ignore = "merge tier: starts a station and drives a real browser"]
fn the_bar_at_the_top_slides_under_a_finger_where_it_is_wider_than_the_screen() {
    let s = Station::start("alpha");
    let page = Page::open(&s, 820, 669);
    page.touches();
    page.protocol(
        "Emulation.setEmulatedMedia",
        json!({"features": [{"name": "pointer", "value": "coarse"}, {"name": "any-pointer", "value": "coarse"}]}),
    );
    page.goto("#/fleet");
    let bar = "document.querySelector('#app > .topbar')";
    page.wait(
        "the bar",
        &format!("!!{bar} && {bar}.querySelectorAll('button').length > 5"),
    );
    // Wider than the screen, nothing wrapped, the far edge faded, and every
    // button a finger's height.
    let before = page.js(&format!(
        "(b => [b.scrollWidth > b.clientWidth + 40, b.getBoundingClientRect().height < 80, b.classList.contains('more-right'), b.classList.contains('more-left'), [...b.querySelectorAll(':scope > button')].every(x => x.getBoundingClientRect().height >= 44), (r => r.right > innerWidth)([...b.querySelectorAll(':scope > button')].find(x => x.textContent === 'Stop all').getBoundingClientRect())])({bar})"
    ));
    assert_eq!(before, json!([true, true, true, false, true, true]));
    shoot(&page, "bar-at-rest");
    for _ in 0..4 {
        page.touch_drag(bar, -400.0, 0.0, 8);
    }
    page.wait(
        "the bar slid to its end",
        &format!(
            "(b => b.scrollLeft > 40 && b.scrollWidth - b.clientWidth - b.scrollLeft <= 2)({bar})"
        ),
    );
    let after = page.js(&format!(
        "(b => [(r => r.left >= 0 && r.right <= innerWidth)([...b.querySelectorAll(':scope > button')].find(x => x.textContent === 'Stop all').getBoundingClientRect()), b.classList.contains('more-left'), b.classList.contains('more-right')])({bar})"
    ));
    assert_eq!(after, json!([true, true, false]));
    shoot(&page, "bar-slid");
    // A redraw (a new bar is made each time) keeps the place.
    let kept = page.js(&format!(
        "(() => {{ const was = {bar}; const left = was.scrollLeft; dispatchEvent(new HashChangeEvent('hashchange')); return [{bar}.scrollLeft === left, left > 40]; }})()"
    ));
    page.wait("a redraw", &format!("{bar}.scrollLeft > 40"));
    assert_eq!(kept[1], json!(true));
}

/// The owner's report from a folding phone held open on its side (14 Dec
/// 2026): opened from the home screen, the deck stopped short of the bottom
/// of the screen by the height of the status bar. A home-screen app that is
/// told a little less than the screen's height takes the screen's; a page
/// in a browser, and one being typed in, keep what they are told.
#[test]
#[ignore = "merge tier: starts a station and drives a real browser"]
fn a_home_screen_app_told_it_is_shorter_than_the_screen_fills_the_screen() {
    let s = Station::start("alpha");
    let page = Page::open(&s, 951, 585);
    page.protocol(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": 951, "height": 585, "screenWidth": 951, "screenHeight": 669, "deviceScaleFactor": 1, "mobile": true}),
    );
    page.goto("#/fleet");
    page.wait("the deck", "!!document.querySelector('#app > .topbar')");
    let tall = "[Math.round(document.getElementById('app').getBoundingClientRect().height), Math.round(document.body.getBoundingClientRect().height)]";
    page.wait(
        "the window's size",
        "innerHeight === 585 && screen.height === 669",
    );
    // In a browser: what it is told.
    page.js("dispatchEvent(new Event('resize'))");
    assert_eq!(page.js(tall), json!([585, 585]));
    // From the home screen: the screen.
    page.js("(() => { Object.defineProperty(navigator, 'standalone', { value: true, configurable: true }); dispatchEvent(new Event('resize')); })()");
    assert_eq!(page.js(tall), json!([669, 669]));
    // While something is typed in, what it is told again (a keyboard's own
    // bar may be what made it shorter).
    page.js("(i => { document.body.append(i); i.focus(); dispatchEvent(new Event('resize')); })(document.createElement('input'))");
    assert_eq!(page.js(tall), json!([585, 585]));
    // The owner's pictures of 16 Dec 2026: the same phone with its status
    // bar as a strip at the right of the screen. The page is narrower by
    // that strip, is still told it is shorter by as much, and the screen
    // under the deck was empty. It takes the screen's height there too.
    page.js("document.activeElement.remove()");
    page.protocol(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": 867, "height": 585, "screenWidth": 951, "screenHeight": 669, "deviceScaleFactor": 1, "mobile": true}),
    );
    page.wait(
        "the narrower window",
        "innerWidth === 867 && screen.width === 951",
    );
    page.js("dispatchEvent(new Event('resize'))");
    assert_eq!(page.js(tall), json!([669, 669]));
    // A window that is narrower for another reason keeps what it is told.
    page.protocol(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": 700, "height": 585, "screenWidth": 951, "screenHeight": 669, "deviceScaleFactor": 1, "mobile": true}),
    );
    page.wait("the narrow window", "innerWidth === 700");
    page.js("dispatchEvent(new Event('resize'))");
    assert_eq!(page.js(tall), json!([585, 585]));
}

/// For a human to look at: with `SPANDECK_SHOTS=<folder>` a picture is
/// written there.
fn shoot(page: &Page, name: &str) {
    use headless_chrome::protocol::cdp::Page::CaptureScreenshotFormatOption::Png;
    let Some(dir) = std::env::var_os("SPANDECK_SHOTS").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let png = page.tab.capture_screenshot(Png, None, None, true).unwrap();
    std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
}
