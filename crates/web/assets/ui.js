// Small DOM helpers: elements, context menus, dialogs, toasts.

export function h(tag, attrs, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
    else if (k.startsWith('on')) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (k in el && k !== 'list') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children.flat(Infinity)) {
    if (c === undefined || c === null || c === false) continue;
    // Text from stations and agents is always inserted as text, never HTML.
    el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
  return el;
}

const overlays = () => document.getElementById('overlays');

// How far the screen's own edges reach in: a notch, rounded corners, the
// bar at the bottom. Asked of the browser each time (it changes when the
// device is turned).
let insetProbe = null;
export function safeInsets() {
  if (!insetProbe) { insetProbe = h('div', { 'aria-hidden': 'true', style: 'position:fixed;visibility:hidden;pointer-events:none;width:0;height:0;padding:env(safe-area-inset-top,0px) env(safe-area-inset-right,0px) env(safe-area-inset-bottom,0px) env(safe-area-inset-left,0px)' }); document.documentElement.append(insetProbe); }
  const c = getComputedStyle(insetProbe), n = (v) => parseFloat(v) || 0;
  return { top: n(c.paddingTop), right: n(c.paddingRight), bottom: n(c.paddingBottom), left: n(c.paddingLeft) };
}
// The part of the window that can be seen and pressed: inside the screen's
// edges, and above a keyboard that is up.
export function roomInSight() {
  const vv = window.visualViewport, ins = safeInsets();
  const top = (vv ? vv.offsetTop : 0) + ins.top, bottom = (vv ? vv.offsetTop + vv.height : innerHeight) - (vv && vv.height < innerHeight - 80 ? 0 : ins.bottom);
  return { top, bottom, left: ins.left, right: innerWidth - ins.right };
}
const typingByTouch = () => /^(INPUT|TEXTAREA)$/.test(document.activeElement?.tagName || '') && matchMedia('(pointer: coarse)').matches;

let openMenu = null, menuFrom = null;
// Closed, the keys go back to what had them when the menu opened, unless
// something else has taken them since.
export function closeMenu() {
  if (!openMenu) return;
  const had = openMenu.contains(document.activeElement), from = menuFrom;
  openMenu.remove(); openMenu = null; menuFrom = null;
  if (had && from && document.contains(from)) from.focus({ preventScroll: true });
}

// items: [{label, action, danger, disabled, hint} | '-' | {title} | {note}]
//
// A menu is never taller or wider than the room in sight, and scrolls
// inside itself: a pane's menu has up to 25 actions, over 1,000px, and its
// last ones (Restart, Kill and remove, the roles) were under the bottom of
// every phone and of a computer's window under about 900px. It keeps clear
// of the screen's own edges and of a keyboard. And it takes the keys: the
// arrows move in it, Enter chooses, Escape or Tab closes it and gives the
// keys back (it was opened with Enter and could then not be used without
// a pointer). Both found in a review of 0.4.39, 17 Dec 2026.
export function showMenu(x, y, items) {
  closeMenu();
  const from = document.activeElement, keys = !typingByTouch();
  const menu = h('div', { class: 'menu', role: 'menu', tabIndex: -1 });
  menu.addEventListener('keydown', (e) => {
    const all = [...menu.querySelectorAll('.menu-item:not(:disabled)')], at = all.indexOf(document.activeElement);
    const go = (i) => { e.preventDefault(); e.stopPropagation(); all[(i + all.length) % all.length]?.focus(); };
    if (e.key === 'ArrowDown') go(at + 1);
    else if (e.key === 'ArrowUp') go(at < 0 ? -1 : at - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(-1);
    else if (e.key === 'Tab') { e.preventDefault(); closeMenu(); }
  });
  for (const it of items.filter(Boolean)) {
    if (it === '-') { menu.append(h('div', { class: 'menu-sep' })); continue; }
    if (it.title) { menu.append(h('div', { class: 'menu-title' }, it.title)); continue; }
    if (it.note) { menu.append(h('div', { class: 'menu-note' }, it.note)); continue; }
    menu.append(h('button', {
      class: 'menu-item' + (it.danger ? ' danger' : ''), role: 'menuitem', disabled: it.disabled,
      onclick: () => { closeMenu(); it.action(); },
    }, h('span', {}, it.label), it.hint ? h('span', { class: 'menu-hint' }, it.hint) : null));
  }
  overlays().append(menu);
  const room = roomInSight(), gap = 4;
  menu.style.maxHeight = Math.max(96, room.bottom - room.top - 2 * gap) + 'px';
  menu.style.maxWidth = Math.max(160, Math.min(360, room.right - room.left - 2 * gap)) + 'px';
  const r = menu.getBoundingClientRect();
  menu.style.left = Math.max(room.left + gap, Math.min(x, room.right - r.width - gap)) + 'px';
  menu.style.top = Math.max(room.top + gap, Math.min(y, room.bottom - r.height - gap)) + 'px';
  openMenu = menu; menuFrom = keys ? from : null;
  // (Not while a phone's keyboard is up for a box: taking the keys from
  // the box would put the keyboard down under the menu.)
  if (keys) (menu.querySelector('.menu-item:not(:disabled)') || menu).focus({ preventScroll: true });
}
addEventListener('mousedown', (e) => { if (openMenu && !openMenu.contains(e.target)) closeMenu(); }, true);
// Esc closes an open menu and does nothing else: it neither zooms the page out
// nor reaches the terminal under the menu.
// (Nor a dialog the menu was opened in: that listens at the same place, so
// the press is kept from every listener after this one.)
addEventListener('keydown', (e) => { if (e.key === 'Escape' && openMenu) { e.stopImmediatePropagation(); e.preventDefault(); closeMenu(); } }, true);
addEventListener('blur', closeMenu);

// `act`: one thing that can be done about what was said ({label, run}, as
// Undo after a delete): the toast then stays ten seconds and has its button.
export function toast(text, kind = 'info', act = null) {
  const t = h('div', { class: 'toast ' + kind + (act ? ' has-act' : ''), role: 'status' }, h('span', {}, text),
    act ? h('button', { type: 'button', class: 'mini toast-act', onclick: () => { t.remove(); act.run(); } }, act.label) : null);
  let box = document.getElementById('toasts');
  if (!box) { box = h('div', { id: 'toasts' }); overlays().append(box); }
  box.append(t);
  setTimeout(() => t.remove(), act ? 10000 : kind === 'error' ? 7000 : 3500);
}

// Put text on the clipboard. The deck is usually opened over plain http on the
// tailnet, where the browser offers no clipboard object: then (or when the
// browser refuses) the text is copied the old way, from a box off screen.
export async function copyText(text, said = 'Copied') {
  const viaBox = () => {
    const was = document.activeElement;
    const box = h('textarea', { class: 'copy-buffer', readOnly: true, 'aria-hidden': 'true', tabIndex: -1 });
    box.value = text;
    overlays().append(box);
    box.focus();
    box.select();
    // (iOS selects nothing in a box that is read-only with `select()` alone.)
    try { box.setSelectionRange(0, text.length); } catch (e) { /* selected already */ }
    let ok = false;
    try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
    box.remove();
    if (was && was.focus) was.focus();
    return ok;
  };
  let ok = false;
  if (navigator.clipboard?.writeText) { try { await navigator.clipboard.writeText(text); ok = true; } catch (e) { ok = false; } }
  if (!ok) ok = viaBox();
  toast(ok ? said : 'The browser did not allow copying. Select the text and use the browser\'s own Copy.', ok ? 'info' : 'error');
  return ok;
}

// A modal dialog. `build(close)` returns the body; Esc and the backdrop close it.
// `beside` puts it at the right with the page left clear to see, and a click
// on the page does not close it: for the dialog whose changes show on the page.
export function dialog(title, build, opts = {}) {
  // `opts.mayClose`: a dialog with something unsaved in it can refuse to be
  // closed by its ✕, Escape or a press beside it, and ask first; it closes
  // itself with `close(true)`.
  const close = (sure) => {
    if (sure !== true && opts.mayClose && !opts.mayClose()) return;
    const had = back.contains(document.activeElement);
    back.remove(); removeEventListener('keydown', onKey, true); opts.onClose && opts.onClose();
    // The keys go back to what opened it, unless closing gave them elsewhere.
    if (had && cameFrom && document.contains(cameFrom) && (!document.activeElement || document.activeElement === document.body)) cameFrom.focus({ preventScroll: true });
  };
  // Escape closes the dialog on top only: each dialog listens, and one press
  // used to close every dialog that was open, the one behind included.
  // Tab stays in the dialog on top: it used to go on to the page behind
  // it, where a press of Enter acted on something that could not be seen
  // (found in a review of 0.4.39). Not for one that stands beside the
  // page, which is there to be used with it.
  const onTop = () => [...document.querySelectorAll('.backdrop')].pop() === back;
  const stops = () => [...box.querySelectorAll('a[href],button,input,select,textarea,[tabindex]')].filter(el => !el.disabled && el.tabIndex >= 0 && el.getClientRects().length);
  const onKey = (e) => {
    if (e.key === 'Escape' && onTop()) { e.stopImmediatePropagation(); close(); return; }
    if (e.key !== 'Tab' || opts.beside || openMenu || !onTop()) return;
    const all = stops(), at = all.indexOf(document.activeElement);
    if (!all.length) return e.preventDefault();
    if (at < 0 || (e.shiftKey ? at === 0 : at === all.length - 1)) { e.preventDefault(); all[e.shiftKey ? all.length - 1 : 0].focus(); }
  };
  const cameFrom = document.activeElement;
  const box = h('div', { class: 'dialog' + (opts.wide ? ' wide' : ''), role: 'dialog', 'aria-modal': opts.beside ? undefined : 'true', 'aria-label': title },
    h('div', { class: 'dialog-head' }, h('h2', {}, title), h('button', { class: 'icon-btn', title: 'Close', onclick: close }, '✕')));
  const body = h('div', { class: 'dialog-body' });
  box.append(body);
  const back = h('div', { class: 'backdrop' + (opts.beside ? ' beside' : ''), onmousedown: (e) => { if (e.target === back && !opts.beside) close(); } }, box);
  overlays().append(back);
  addEventListener('keydown', onKey, true);
  body.append(build(close, body));
  const first = body.querySelector('input,select,textarea,button');
  if (first) first.focus();
  return { close, body };
}

// The box being typed in stays in sight inside its dialog: when a phone's
// keyboard opens, the dialog gets shorter (app.css, the backdrop) and its
// body is scrolled, by as little as shows the box with its label and the
// line under it. Only the dialog's body is moved, never the page.
export function keepInView(el) {
  const body = el?.closest?.('.dialog-body');
  if (!body || !/^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)) return;
  const b = body.getBoundingClientRect();
  // A row of buttons that stays at the bottom of a sheet covers what is under it.
  const foot = body.querySelector('.sheet-foot');
  const bottom = (foot && !foot.contains(el) ? Math.min(b.bottom, foot.getBoundingClientRect().top) : b.bottom) - 8;
  const top = b.top + 8;
  let r = (el.closest('.field') || el).getBoundingClientRect();
  if (r.height > bottom - top) r = el.getBoundingClientRect();
  if (r.bottom > bottom) body.scrollTop += Math.min(r.bottom - bottom, r.top - top);
  else if (r.top < top) body.scrollTop -= top - r.top;
}

export function confirmBox(title, text, okLabel, action, danger = true) {
  dialog(title, (close) => h('div', {},
    h('p', {}, text),
    h('div', { class: 'row end' },
      h('button', { onclick: close }, 'Cancel'),
      h('button', { class: danger ? 'primary danger' : 'primary', onclick: () => { close(); action(); } }, okLabel))));
}

export function field(label, input, hint) {
  return h('label', { class: 'field' }, h('span', {}, label), input, hint ? h('small', {}, hint) : null);
}

export function ago(ms) {
  if (!ms) return '';
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  if (s < 60) return s + 's';
  if (s < 3600) return Math.floor(s / 60) + 'm ' + (s % 60) + 's';
  return Math.floor(s / 3600) + 'h ' + Math.floor((s % 3600) / 60) + 'm';
}

export const STATE_LABEL = { idle: 'idle', working: 'working', needs_you: 'needs you', done: 'done', error: 'error' };
export function stateOf(p) { return p.exited ? 'exited' : p.state; }
// What a dot's colour means: the state of a pane or a station, never what
// kind of pane it is (the owner, 20 Nov 2026: "its hard to tell the pane
// type"). Each row is the classes of a dot as app.css draws it (`.dot`, and
// what follows it there), how it looks in words, and what it says. This list
// is the one place the key to the dots is written.
export const DOT_KEY = [
  ['', 'Grey', 'Idle: nothing is happening, or a station with nothing working'],
  ['working', 'Blue, pulsing', 'Working'],
  ['needs_you', 'Amber, with a ring', 'Needs you: a question or a permission'],
  ['done', 'Green', 'Done: the turn ended'],
  ['error', 'Red', 'Error'],
  // (`.dot.approval` and `.dot.message` are one rule there; a card is also `.approval`, so the key draws this one.)
  ['message', 'Violet', 'An approval or a message is waiting'],
  ['exited', 'Hollow', 'Exited: the program has ended'],
  ['unreachable', 'Dashed red', 'Unreachable: the station does not answer'],
];
// What kind a pane is, as one short word (the same day): an agent or a shell
// by the face it is shown in, and the two kinds of a layout's leaf that show
// a view and run nothing. The word is the tag; the sentence is its name for
// a screen reader and for a pointer that rests on it.
export const KINDS = {
  chat: ['Chat', 'Shown as its conversation'],
  term: ['Term', 'Shown as its terminal'],
  web: ['Web', 'A web browser on its station'],
  files: ['Files', 'The file browser: it runs nothing'],
  watch: ['Watch', 'The agents of a project: it runs nothing'],
};
export function kindTag(kind) {
  const [word, says] = KINDS[kind] || [kind, 'A kind of pane this version of spandeck does not know'];
  return h('span', { class: 'kind-tag k-' + (KINDS[kind] ? kind : 'other'), title: says, role: 'img', 'aria-label': `Kind: ${word}. ${says}` }, word);
}
// The one line a pane carries while its state changes more often than a
// program changes it (`p.rapid`, set by the page: app.js, `stateFlood`).
// Quiet: it is not announced, and its words do not change while it shows.
export const rapidLine = (p, tag = 'div') => (p?.rapid ? h(tag, { class: 'rapid-line', title: p.rapid.more }, p.rapid.says) : null);
// A pane that is held (`held` in its view): stopped and staying stopped, or
// started again after a restart and waiting for the owner. It takes no mail
// until it is released. What the station says is put on the page as text.
export function heldWords(held) {
  if (!held) return '';
  const at = (ms) => new Date(Number(ms) || 0).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  const parts = [];
  const s = held.stopped, r = held.restored;
  if (s && s.reached === false) parts.push('this program is not reading input: Stop could not reach it; use Kill');
  else if (s) parts.push(`stopped by ${String(s.by || 'you').slice(0, 60)} at ${at(s.at_ms)}`);
  if (r) parts.push('started again after a restart');
  parts.push(held.mail > 0 ? `mail is waiting (${Number(held.mail)})` : 'takes no mail until released');
  return parts.join(' · ');
}
// ---- the folder-trust question (the station's foldertrust.rs) ----
// What a pane says while its program asks whether to trust the folder and
// nothing was pressed for the owner, by the station's reason.
export function trustAsksWords(p) {
  const asks = p?.trust?.asks;
  if (!asks) return '';
  const name = p.agent_name || 'The program';
  return ({
    not_chosen: `${name} asks whether to trust this folder. You did not choose that when the pane was started, so nothing was pressed.`,
    own_choice_is_no: `${name} asks whether to trust this folder. Its own choice on that screen is "No, exit", and moving its marker for you is switched off on this station (or the marker did not move), so spandeck pressed nothing: one tap here moves it to "Yes" and confirms.`,
    not_the_known_screen: `${name} asks whether to trust this folder, and its screen is not the one spandeck knows (it may list what the folder's settings switch on, or be a newer version). Read it before you answer; nothing was pressed.`,
    switched_off: `${name} asks whether to trust this folder. Nothing is pressed for you here: you typed into this pane, or it is switched off on this station.`,
  })[asks.why] || `${name} asks whether to trust this folder.`;
}
// Said on a pane for ten minutes after spandeck answered for the owner.
export function trustAnsweredWords(p) {
  const a = p?.trust?.answered;
  if (!a || a.how !== 'standing' || Date.now() - Number(a.at_ms || 0) > 600000) return '';
  return `spandeck answered ${p.agent_name || 'the program'}'s folder-trust question, as you chose for this ${p.trust.chosen?.why === 'project' ? 'project' : 'folder'}`;
}
// The card a pane shows on a phone, and in its conversation, while its
// program asks: the words, the folder, the owner's one tap with the choice
// to remember it, and (where given) the way to the terminal.
export function trustCard(p, tap, terminal) {
  const asks = p.trust.asks;
  const keep = h('input', { type: 'checkbox', style: { width: 'auto' } });
  return h('div', { class: 'chat-card wait trust-card' },
    h('b', {}, trustAsksWords(p)),
    h('div', { class: 'muted small mono trust-folder' }, p.trust.folder || p.cwd || ''),
    asks.button ? h('label', { class: 'row' }, keep, `Remember this for ${p.agent_name || 'this program'} in this folder`) : null,
    h('div', { class: 'row' },
      asks.button ? h('button', { type: 'button', class: 'primary trust-tap', onclick: (e) => { e.currentTarget.blur(); tap(keep.checked); } }, 'Trust this folder') : null,
      terminal ? h('button', { type: 'button', onclick: terminal }, 'Open terminal') : null));
}
export const TRUST_WARNING = 'Do not tick it for a folder copied from somewhere you do not trust: what is in it can then run on this machine as you.';
// The tick in the New pane dialog and the New session sheet. `ask`: calls
// the station (`foldertrust.choice`). `get`: what is chosen in the dialog
// now. The row is hidden for a program that does not ask, and on a
// station from before this.
export function trustTick(ask, get) {
  const box = h('input', { type: 'checkbox', style: { width: 'auto' }, 'aria-describedby': 'trust-note' });
  const label = h('span', {});
  const note = h('small', { class: 'muted trust-note', id: 'trust-note' });
  const row = h('div', { class: 'trust-row', hidden: true }, h('label', { class: 'row' }, box, label), note);
  let n = 0, shown = false, touched = false;
  box.addEventListener('change', () => { touched = true; });
  const refresh = async () => {
    const mine = ++n, at = get();
    let r = null;
    if (at.agent && at.agent !== 'shell') {
      try { r = await ask({ agent: at.agent, project: at.project || undefined, cwd: at.cwd || undefined }); } catch (e) { r = null; }
    }
    if (mine !== n) return;
    shown = !!(r && r.asks);
    row.hidden = !shown;
    if (!shown) return;
    if (!touched || box.dataset.for !== r.folder + '|' + r.agent) { box.checked = r.on === true; touched = false; }
    box.dataset.for = r.folder + '|' + r.agent;
    label.textContent = `Trust this folder for ${r.agent_name} if it asks`;
    // replaceChildren would print a missing piece as the word "null".
    note.replaceChildren(...[
      h('span', { class: 'mono trust-folder' }, r.folder), h('br'),
      r.why === 'folder' ? h('span', {}, 'On because you ticked it for this folder before. Untick it to stop. ') : null,
      r.why === 'project' ? h('span', {}, `On because this project's agents may start without asking you. `) : null,
      h('span', {}, r.allows + ' ' + r.reach + ' '),
      h('span', { class: 'trust-warn' }, TRUST_WARNING),
      r.pressed === false ? h('span', {}, ` ${r.agent_name}'s own choice on that screen is "No, exit", and moving its marker for you is switched off on this station (folder_trust.move), so spandeck presses nothing there: the pane will offer "Trust this folder", one tap.`) : null].filter(Boolean));
  };
  return { row, refresh, value: () => (shown ? box.checked : undefined) };
}
// ---- trusting spandeck's own hooks (the station's hookstrust.rs) ----
// What a pane says while its program shows its review of hooks and nothing
// was pressed. Where the hooks may not all be spandeck's the station says
// why (`asks.says`), which is put on the page as text.
export function hooksAsksWords(p) {
  const asks = p?.hooks_trust?.asks;
  if (!asks) return '';
  const name = p.agent_name || 'The program';
  const why = ({
    not_chosen: '"Trust spandeck\'s own hooks" is off on this station, so nothing was pressed.',
    you_typed: 'You typed into this pane, so nothing is pressed for you.',
    not_the_known_screen: 'Its screen is not the one spandeck knows (a newer version, or a narrow terminal), so nothing was pressed. Read it before you answer.',
    marker_did_not_move: 'Its marker did not move to "Trust all and continue", so nothing was confirmed.',
  })[asks.why];
  if (!why) return `${name} ${String(asks.says || 'asks you to review hooks').slice(0, 400)}.`;
  return `${name} asks you to review hooks, and every hook it can be asking about is spandeck's own. ${why}`;
}
// Said on a pane for ten minutes after spandeck answered for the owner.
export function hooksAnsweredWords(p) {
  const a = p?.hooks_trust?.answered;
  if (!a || a.how !== 'standing' || Date.now() - Number(a.at_ms || 0) > 600000) return '';
  return `spandeck answered ${p.agent_name || 'the program'}'s review of hooks with "Trust all and continue": every hook was spandeck's own`;
}
// The card a pane shows on a phone while its program asks: the words, the
// owner's one tap where the hooks can only be spandeck's, and (where given)
// the way to the terminal.
export function hooksCard(p, tap, terminal) {
  const asks = p.hooks_trust.asks;
  return h('div', { class: 'chat-card wait trust-card hooks-card' },
    h('b', {}, hooksAsksWords(p)),
    h('div', { class: 'row' },
      asks.button ? h('button', { type: 'button', class: 'primary hooks-tap', onclick: (e) => { e.currentTarget.blur(); tap(); } }, 'Trust spandeck\'s hooks') : null,
      terminal ? h('button', { type: 'button', onclick: terminal }, 'Open terminal') : null));
}
// The tick in the New pane dialog and the New session sheet. `ask`: calls
// the station (`hookstrust.choice`). `get`: the agent chosen in the dialog
// now. On unless the owner turned it off on that station. The row is
// hidden for a program that has no such review, and on a station from
// before this (which answers nothing).
export function hooksTick(ask, get) {
  const box = h('input', { type: 'checkbox', style: { width: 'auto' }, 'aria-describedby': 'hooks-note' });
  const label = h('span', {});
  const note = h('small', { class: 'muted trust-note', id: 'hooks-note' });
  const row = h('div', { class: 'hooks-row', hidden: true }, h('label', { class: 'row' }, box, label), note);
  let n = 0, shown = false, touched = false;
  box.addEventListener('change', () => { touched = true; });
  const refresh = async () => {
    const mine = ++n, at = get();
    let r = null;
    if (at.agent && at.agent !== 'shell') {
      try { r = await ask({ agent: at.agent }); } catch (e) { r = null; }
    }
    if (mine !== n) return;
    shown = !!(r && r.asks);
    row.hidden = !shown;
    if (!shown) return;
    if (!touched || box.dataset.for !== r.station + '|' + r.agent) { box.checked = r.on !== false; touched = false; }
    box.dataset.for = r.station + '|' + r.agent;
    label.textContent = `Trust spandeck's own hooks in ${r.agent_name} if it asks`;
    note.replaceChildren(...[
      h('span', {}, `When ${r.agent_name} shows "Hooks need review", spandeck chooses "${r.answer || 'Trust all and continue'}" for you, and only when every hook it can be asking about is spandeck's own. If someone else's hook, another hooks file or a plugin is there, nothing is pressed and the pane says why. `),
      h('span', {}, r.on === false ? `Off because you turned it off on ${r.station}. Tick it to turn it on again.` : `Untick it and ${r.station} stops answering, for later panes too.`),
      r.answers === false ? h('span', { class: 'trust-warn' }, ` ${r.station} does not keep spandeck's hooks in the agent settings, so it answers nothing here whatever is ticked.`) : null].filter(Boolean));
  };
  return { row, refresh, value: () => (shown ? box.checked : undefined) };
}
export const RELEASE_SAYS = 'Release: this agent takes mail again. Typing into the pane does the same. A paused pane stays paused.';
export function stateRank(p) {
  return { needs_you: 0, error: 1, working: 2, done: 3, idle: 4, exited: 5 }[stateOf(p)] ?? 6;
}
export function dot(p) {
  const s = stateOf(p);
  return h('span', { class: 'dot ' + s, title: p.needs_reason || STATE_LABEL[s] || s });
}

// ---- usage: tokens, context, estimated cost ----
// Numbers for people (12.4k, 1.2M); the exact figure goes in the tooltip.
export function fmtTokens(n) {
  if (n === null || n === undefined) return '—';
  const one = (v, unit) => (v >= 100 ? String(Math.round(v)) : v.toFixed(1).replace(/\.0$/, '')) + unit;
  if (n < 1000) return String(n);
  if (n < 1e6) return one(n / 1e3, 'k');
  if (n < 1e9) return one(n / 1e6, 'M');
  return one(n / 1e9, 'B');
}
export const exact = (n) => (n === null || n === undefined) ? 'unknown' : Number(n).toLocaleString('en-US');
export function fmtCost(c) {
  if (c === null || c === undefined) return '—';
  if (c === 0) return '$0';
  if (c < 0.01) return '<$0.01';
  return '$' + (c >= 100 ? Math.round(c).toLocaleString('en-US') : c.toFixed(2));
}
// "claude-opus-5-5-20260901" is "opus-5-5" in a narrow strip.
export function modelShort(model) {
  if (!model) return '';
  return String(model).replace(/\[.*$/, '').replace(/^.*\//, '').replace(/[-@]\d{8}$/, '').replace(/-\d{4}-\d{2}-\d{2}$/, '').replace(/^claude-/, '');
}
// The context as a share of the window, or as a count when no window is known.
export function contextText(u) {
  if (!u || u.context_tokens === null || u.context_tokens === undefined) return '';
  return u.context_pct !== null && u.context_pct !== undefined ? `${u.context_pct}%` : fmtTokens(u.context_tokens);
}
// One short phrase for a muted line: "opus-5-5 · 62%".
export function usageBrief(u) {
  if (!u || !u.model) return '';
  return [modelShort(u.model), contextText(u)].filter(Boolean).join(' · ');
}
export function costLine(u) {
  if (!u || u.total_tokens === null || u.total_tokens === undefined) return '';
  if (!u.price_source) return 'Cost: price list not fetched yet';
  const missing = (u.unpriced_models || []).map(m => `no price for ${m}`).join(', ');
  if (u.cost_estimate === null || u.cost_estimate === undefined) return 'Cost: ' + (missing || 'not estimated');
  return `Estimated cost at list prices: ${fmtCost(u.cost_estimate)}${missing ? ` (${missing})` : ''}`;
}
// The full numbers, for a tooltip.
export function usageTitle(u) {
  if (!u) return '';
  if (u.total_tokens === null || u.total_tokens === undefined) return u.note === 'not reported by this agent' ? 'Usage is not reported by this agent' : 'No usage reported yet';
  return [
    `Model: ${u.model || 'unknown'}`,
    u.context_tokens !== null && u.context_tokens !== undefined
      ? `Context: ${exact(u.context_tokens)} tokens` + (u.context_window ? ` of ${exact(u.context_window)} (${u.context_pct}%; window from the ${u.context_window_source})` : ' (window not known)') : null,
    `Input ${exact(u.input_tokens)} · output ${exact(u.output_tokens)}`,
    `Cache read ${exact(u.cache_read_tokens)} · cache write ${exact(u.cache_write_tokens)}`,
    `Total ${exact(u.total_tokens)} tokens` + (u.turns !== null && u.turns !== undefined ? ` in ${u.turns} turn${u.turns === 1 ? '' : 's'}` : ''),
    costLine(u),
  ].filter(Boolean).join('\n');
}
// The model's short name and a small context gauge: two pieces, so a narrow
// strip can drop them one after the other.
// `word`: the context says what it is ("context 62%", then the gauge), as
// on a pane's header chips (chips.js).
export function usageGauge(u, onclick, word = false) {
  if (!u || !u.model) return [];
  const title = usageTitle(u);
  const pct = u.context_pct;
  const level = pct >= 90 ? ' full' : pct >= 70 ? ' high' : '';
  const ctx = contextText(u);
  const attrs = (cls) => ({ class: cls, title, ...(onclick ? { role: 'button', tabIndex: 0, onclick, onkeydown: (e) => { if (e.key === 'Enter') onclick(e); } } : {}) });
  const gauge = pct !== null && pct !== undefined ? h('span', { class: 'gauge' }, h('i', { style: { width: Math.max(2, Math.min(100, pct)) + '%' } })) : null;
  return [
    h('span', { ...attrs('usage-model'), 'aria-label': `Model ${u.model}` }, modelShort(u.model)),
    ctx ? h('span', { ...attrs('usage-ctx' + level), 'aria-label': word ? contextSays(u) : `Context ${ctx}` },
      word ? ['context ', h('b', {}, ctx), gauge] : [gauge, ctx]) : null,
  ].filter(Boolean);
}
// How full the context is, spelled out: "Context used: 62% of 1,000,000
// tokens", or the count alone where the model's window is not known.
export function contextSays(u) {
  if (!u || u.context_tokens === null || u.context_tokens === undefined) return '';
  return u.context_window && u.context_pct !== null && u.context_pct !== undefined
    ? `Context used: ${u.context_pct}% of ${exact(u.context_window)} tokens`
    : `Context used: ${exact(u.context_tokens)} tokens (the model's window is not known)`;
}
