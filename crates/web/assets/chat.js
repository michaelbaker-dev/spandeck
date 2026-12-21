// The conversation view: a pane's second face (DECISIONS.md, "The
// conversation view"; the station's side is docs/conversation-api.md).
//
// A pane has its terminal, as always, and its conversation: what was said, as
// readable text, with the tool calls folded away. This file is that view, for
// the phone and for a pane's frame on a computer, and the phone's list of
// sessions that leads to it.
//
// Every pane has both faces (DECISIONS.md, "Chat for every pane"). Where the
// station can read the agent's own conversation, Chat is that. Where it
// cannot (a shell, an agent it cannot read, one whose session is not known
// yet), Chat is made from the screen: what was sent to the pane and what it
// printed after each, by the same code and with the same message box and
// cards. The station says which (`source`), and why.
//
// One chat for every pane (DECISIONS.md, 16 Nov 2026). There is one log,
// one renderer of items and one message box, whatever runs in the pane and
// wherever it is shown (a phone, a phone's layout, a cell of a layout on a
// computer, a pane at full size). What differs between agents is what the
// station sends: the items. What an agent printed on its screen comes as
// parts (`parts`), and is drawn as a reply is: prose through md.js, and rows
// whose layout is their meaning in the block a reply's code has.
//
// Rules kept here:
// - Everything from a session file is data. It is put on the page as text
//   nodes (`h()`), and an agent's markdown goes through md.js, which builds
//   elements itself and never hands a string to the browser to parse.
// - This view never attaches to the pane, so it never sets the pane's size
//   ("One size per pane"): it only watches the conversation and sends what
//   the phone's message box already sends.
// - Buttons answer only what a hook holds: an approval, and a question or a
//   plan the station says it holds (`live.questions`). An answer is made of
//   the choices the station sent, by their place, and of what the owner
//   types. A question or a plan nobody holds is answered in the terminal.
// - Times are the station's: an elapsed time is worked out from the clock the
//   station sent with its answer, plus the time since that answer arrived.

import { chatSignIn } from './signin.js';
import { chipsSig, chatChips, phoneChips, watchGlance } from './chips.js';
import { h, showMenu, toast, dialog, copyText, dot, stateOf, STATE_LABEL, fmtTokens, fmtCost, exact, modelShort, heldWords, rapidLine, RELEASE_SAYS, trustAnsweredWords, trustTick, trustCard, hooksTick } from './ui.js';
import { renderMarkdown } from './md.js';
import { sendAct } from './typed.js';
import { micFor } from './mic.js';
import { rolePick } from './roles.js';
import { retryIn } from './api.js';
import { applyPaneFrame, applyChatFrame } from './look.js';
import { uploadChunks, fmtSize, previewFile, fileTicket, downloadFile, previewKind } from './files.js';

let env = null;
const convs = new Map();   // "station/pane id" -> Conv
const drafts = new Map();  // what was being written, when its view is not on the page
const draftFiles = new Map(); // and the files waiting to go with it (gone on a reload)
// A photo or a document goes with a message (DECISIONS.md, 17 Nov 2026).
const FILE_MAX = 2 * 1024 ** 3, PREVIEW_MAX = 64 * 1024 ** 2, FILES_MAX = 10, PIECE_TRIES = 8;
// Uploads to one pane go one after another: "station/pane" -> the last one's promise.
const upTurns = new Map();
const fileSize = (n) => (n < 1024 ? n + ' B' : n < 1048576 ? Math.round(n / 1024) + ' KB' : (n / 1048576).toFixed(n < 10485760 ? 1 : 0) + ' MB');
const isImage = (name, type) => /^image\//.test(type || '') || /\.(png|jpe?g|gif|webp|heic|heif|bmp)$/i.test(name || '');
// A file's kind, for its tile: the end of its name, in capitals.
const fileKind = (name) => { const m = /\.([a-z0-9]{1,5})$/i.exec(name || ''); return m ? m[1].toUpperCase() : 'FILE'; };
// Pictures attached to messages, fetched from the station once: "station/pane/id" -> a promise of an object URL.
const pictures = new Map();
// How many message boxes hold something not sent, off the page (failover.js
// says "Your draft is kept" when the page moves to another station).
function draftFor(key) {
  if (!drafts.has(key)) {
    try {
      const saved = sessionStorage.getItem('spandeck.draft.' + key);
      if (saved) drafts.set(key, saved);
    } catch { /* storage unavailable */ }
  }
  return drafts.get(key) || '';
}
function saveDraft(key, value) {
  if (value) drafts.set(key, value); else drafts.delete(key);
  try {
    if (value) sessionStorage.setItem('spandeck.draft.' + key, value);
    else sessionStorage.removeItem('spandeck.draft.' + key);
  } catch { /* keep the in-memory draft */ }
}
export const draftCount = () => drafts.size;
const termBoxes = new Map(); // the terminal face's message box on a phone, per pane
const titles = new Map();  // "station/pane id" -> the session's title, for the list
const noTitles = new Map(); // station -> when to ask it for titles again
let titlesAt = 0, titlesFor = '';

const keyOf = (st, p) => `${st}/${p.id}`;
const RUN = new Set(['tool', 'thinking', 'tasks']);
// Files of one send that are shown (the station sends as many at the most).
const SENT_MAX = 12;
const STATUS = ['running', 'ok', 'done', 'error', 'denied', 'interrupted'];
// The keys under "Keys" in the message box, for a program that is at a
// prompt nothing here knows of. As on the terminal's face.
const SCREEN_KEYS = [['Esc', '\x1b'], ['Tab', '\t'], ['↑', '\x1b[A'], ['↓', '\x1b[B'], ['←', '\x1b[D'], ['→', '\x1b[C'], ['⏎', '\r'], ['^C', '\x03']];
const SCREEN_KEY_SAYS = { '↑': 'Up', '↓': 'Down', '←': 'Left', '→': 'Right', '⏎': 'Enter', '^C': 'Control C' };
// Lines of a printed block shown before "Show earlier lines".
const SCREEN_LINES = 30;
const WAIT_KEYS = [['1', '1'], ['2', '2'], ['3', '3'], ['Enter', '\r'], ['Esc', '\x1b'], ['Tab', '\t'], ['Space', ' '], ['↑', '\x1b[A'], ['↓', '\x1b[B'], ['←', '\x1b[D'], ['→', '\x1b[C']];
const KEY_SAYS = { '↑': 'Up', '↓': 'Down', '←': 'Left', '→': 'Right' };
// Text commands an agent takes as a message (not its terminal-only pickers).
const SLASH = { claude: [['/compact', 'make room: summarise the conversation so far'], ['/clear', 'start a new conversation'], ['/context', 'what is filling the context'], ['/usage', 'how much of the plan is used'], ['/model ', 'change the model'], ['/effort ', 'how hard it thinks']] };
// The tests' stand-in agent speaks Claude Code's dialect (as in the archive).
SLASH.fake = SLASH.claude;
const NO_CONV = 'no conversation for this pane: ';
// Notices that are something to read, and may be long: each is one quiet
// line that opens, and can be cleared (DECISIONS.md, 17 Nov 2026). Never an
// error, a turn's end, or anything that waits for the owner.
const NOTES = new Set(['away_summary', 'info', 'task', 'command_output', 'summary']);
// What Claude Code puts at the end of its own recap.
const RECAP_HINT = /\s*\(disable recaps in \/config\)\s*$/;
const TASK_KIND = { agent: ['◇', 'Agent'], shell: ['>_', 'Shell'], helper: ['▣', 'Helper pane'] };
// Which panes have their drawer of sub-agents open, in this browser.
const SUBS = 'spandeck.subs';
// "claude-fable-5-2" is "Fable 5.2" on the chip; a name of another shape
// is shown as it is.
export function modelName(model) {
  const short = modelShort(model);
  const m = /^([a-z]+)((?:-\d+)+)$/.exec(short);
  return m ? m[1][0].toUpperCase() + m[1].slice(1) + ' ' + m[2].slice(1).replace(/-/g, '.') : short;
}
const cap1 = (s) => (s ? s[0].toUpperCase() + s.slice(1) : '');
const canSpeak = () => 'speechSynthesis' in window && typeof window.SpeechSynthesisUtterance === 'function';

// ---- words ----

const dur = (ms) => {
  if (typeof ms !== 'number' || !(ms >= 0)) return '';
  const s = Math.round(ms / 1000);
  if (s < 1) return '<1 s';
  if (s < 60) return s + ' s';
  if (s < 3600) return `${Math.floor(s / 60)} m ${s % 60} s`;
  return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} m`;
};
// How long ago, for a row of the list: "42 s", "5 m", "3 h", "2 d".
const since = (ms) => {
  if (!ms) return '';
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  return s < 60 ? s + ' s' : s < 3600 ? Math.floor(s / 60) + ' m' : s < 86400 ? Math.floor(s / 3600) + ' h' : Math.floor(s / 86400) + ' d';
};
const plural = (n, one, many) => `${n} ${n === 1 ? one : many || one + 's'}`;
// How much longer a held question waits here: "9 more minutes", "40 more seconds".
const moreTime = (ms) => {
  const s = Math.ceil(ms / 1000);
  return s >= 90 ? `${Math.round(s / 60)} more minutes` : `${plural(Math.max(s, 1), 'more second')}`;
};
// What "It is fine" does, for a pane the station says may be stuck.
const STUCK_FINE_SAYS = 'It is not stuck: stop saying so for this pane until its conversation changes or it changes a file. It is in the ship\'s log.';
const quiet = (text, cls) => h('div', { class: 'chat-quiet' + (cls ? ' ' + cls : '') }, text);
const idOrder = (id) => { const [a, b] = String(id).split('.'); return [Number(a) || 0, Number(b) || 0]; };

// Put `kids` in `parent` in this order, moving only what is out of place: a
// node that stays keeps its scroll position, its focus and what is typed in it.
export function sync(parent, kids) {
  let at = parent.firstChild;
  for (const k of kids) {
    if (k === at) at = at.nextSibling;
    else parent.insertBefore(k, at);
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next; }
}

// ---- which face a pane shows: this device's own choice ----

const FACES = 'spandeck.face';
let faces = {};
try { faces = JSON.parse(localStorage.getItem(FACES) || '{}') || {}; } catch (e) { faces = {}; }

// 'chat' or 'terminal'. Every pane has both; one whose station cannot give
// a conversation at all (a station from before this) is its terminal. Until
// the owner chooses for a pane: an agent opens as its conversation and a
// shell as its terminal, on a phone and on a computer ("Chat default for
// agents terminal for terminals", the owner, 16 Nov 2026).
export function faceOf(st, p) {
  // A web browser has one face (browser.js), in the terminal's place.
  if (!p || p.browser) return 'terminal';
  const key = keyOf(st, p), c = convs.get(key);
  if (c && c.available === false) return 'terminal';
  return faces[key] === 'chat' || faces[key] === 'terminal' ? faces[key] : p.agent !== 'shell' ? 'chat' : 'terminal';
}

export function setFace(st, p, face) {
  const key = keyOf(st, p), c = convs.get(key), tb = termBoxes.get(key);
  // What was being written goes with you from one face to the other.
  if (c && face === 'terminal' && c.box.isConnected) {
    c.stopTalking();
    saveDraft(key, c.box.value);
    if (tb) tb.value = c.box.value;
  }
  if (c && tb && face === 'chat' && tb.isConnected) { c.box.value = tb.value; c.typed(); }
  faces[key] = face;
  const keep = Object.entries(faces).slice(-200);
  try { localStorage.setItem(FACES, JSON.stringify(Object.fromEntries(keep))); } catch (e) { /* this device keeps no choice */ }
  env.update();
}

// The terminal face's message box on a phone, so a draft can follow the owner.
export function termBox(st, p, box) {
  const key = keyOf(st, p);
  termBoxes.set(key, box);
  box.value = draftFor(key);
  box.addEventListener('input', () => saveDraft(key, box.value));
}

// "Chat" on a terminal's title bar, on a computer.
export function chatToggle(st, p) {
  if (!p) return null;
  if (p.agent === 'shell') return h('button', { class: 'mini face-btn', title: 'Show this pane as a conversation: what you sent it and what it printed after each, as text. The terminal is one click back.', onclick: () => setFace(st, p, 'chat') }, 'Chat');
  // A question or a plan held for the owner is answered in the conversation:
  // while it is held, the terminal does not show the agent's own prompt.
  if (p.asks && !p.exited) return h('button', { class: 'mini face-btn attn', title: `${p.name} ${asksWords(p)}. It is held for you in its conversation; the terminal shows its own prompt only if nobody answers there in time.`, onclick: () => setFace(st, p, 'chat') }, 'Answer in Chat');
  return h('button', { class: 'mini face-btn', title: 'Show this pane as a conversation: what was said, with the tool calls folded away. The terminal is one click back.', onclick: () => setFace(st, p, 'chat') }, 'Chat');
}

// What a pane asks the owner, from the pane list: which kind, never what.
const asksWords = (p) => (p.asks && p.asks.kind === 'plan' ? 'asks you to approve its plan' : 'asks you a question');

// ---- what waits for the owner, across the fleet, in the order to take it ----

// Approvals oldest first, then agents waiting for something else, then
// errors, then agents that finished and have not been read.
export function queue(except) {
  const out = [], seen = new Set([except]);
  const add = (st, p, why) => { const key = keyOf(st, p); if (!seen.has(key)) { seen.add(key); out.push({ st, p, why }); } };
  for (const a of env.approvals().slice().sort((x, y) => (x.ts || 0) - (y.ts || 0))) {
    const p = env.findPane(a.station, a.pane);
    if (p) add(a.station, p, 'an approval');
  }
  const agents = env.panes().filter(x => x.p.agent !== 'shell').sort((x, y) => (x.p.state_since_ms || 0) - (y.p.state_since_ms || 0));
  // A question or a plan held for the owner comes before what waits in a
  // terminal: it can be answered where the owner is.
  for (const x of agents) if (x.p.state === 'needs_you' && x.p.asks) add(x.st, x.p, x.p.asks.kind === 'plan' ? 'a plan to approve' : 'a question');
  for (const x of agents) if (x.p.state === 'needs_you') add(x.st, x.p, 'waiting for you');
  for (const x of agents) if (x.p.state === 'error') add(x.st, x.p, 'an error');
  for (const x of agents) if (x.p.unread && (x.p.state === 'done' || x.p.state === 'idle')) add(x.st, x.p, 'finished, not read');
  return out;
}

// ---- a link in a reply: shown before it is opened ----

function openLink(url) {
  let host = '';
  try { host = new URL(url).host; } catch (e) { return; }
  dialog('Open this link?', (close) => h('div', {},
    h('p', {}, 'The agent wrote a link to ', h('b', {}, host), '. It opens in a new tab:'),
    h('p', { class: 'pre link-dest' }, url),
    h('div', { class: 'row end' }, h('button', { onclick: close }, 'Cancel'),
      h('button', { onclick: () => copyText(url, 'Copied the address') }, 'Copy'),
      h('button', { class: 'primary', onclick: () => { close(); window.open(url, '_blank', 'noopener,noreferrer'); } }, 'Open'))));
}

// ---- one pane's conversation ----

class Conv {
  constructor(st, p) {
    this.st = st; this.p = p; this.key = keyOf(st, p);
    this.items = []; this.byId = new Map(); this.ver = 0;
    this.session = null; this.cursor = 0; this.first = null; this.moreBefore = false;
    this.title = null; this.notUnderstood = 0; this.olderDropped = false;
    // null until the station has answered. `source`: 'transcript' (the
    // agent's own conversation) or 'screen' (made from the terminal's text).
    this.available = null;
    this.reason = '';
    this.source = 'transcript';
    this.live = null; this.liveAt = 0;
    this.chan = null; this.state = 'off'; this.problem = '';
    this.open = new Set(); this.revs = new Map(); this.nodes = new Map(); this.dockNodes = new Map();
    this.details = new Map(); this.full = new Map(); this.readTo = -1;
    this.stuck = true; this.top = 0; this.peekOpen = false; this.clocks = [];
    // What the owner has picked on a question's or a plan's card, by its id.
    this.asking = new Map(); this.waits = [];
    this.where = 'phone'; this.used = true; this.seeded = false;

    this.bar = h('header', { class: 'chat-bar' });
    // The bar is drawn again when its station says something new of what
    // the chips show (chips.js).
    this.offGlance = watchGlance(st, () => !this.disposed && this.bar.isConnected, () => this.drawBar());
    this.log = h('div', { class: 'chat-log', role: 'log', 'aria-live': 'off', 'aria-label': 'Conversation', tabIndex: 0 });
    this.log.addEventListener('scroll', () => this.scrolled(), { passive: true });
    if (typeof ResizeObserver === 'function') { this.sized = new ResizeObserver(() => this.resized()); this.sized.observe(this.log); }
    // Completed replies are said here, once each; the log itself is silent,
    // so a screen reader is not read every tool call as it happens.
    this.said = h('div', { class: 'sr-only', 'aria-live': 'polite' });
    this.acts = h('div', { class: 'chat-status' });
    this.peekEl = h('pre', { class: 'chat-peek', 'aria-label': 'The last lines of the terminal' });
    this.cards = h('div', { class: 'chat-cards' });
    this.buildComposer();
    this.dock = h('div', { class: 'chat-dock' }, this.acts, this.cards, this.composer);
    this.body = h('div', { class: 'chat-body' }, this.log, this.said, this.dock);
    this.dropInit();
    // (Files that were waiting with a draft are drawn again by this view.)
    for (const a of this.files) { a.el = null; a.sig = ''; }
    this.drawFiles();
    this.draw();
  }

  // -------------------------------------------------------------- the stream

  async watch() {
    if (this.disposed || this.state !== 'off' || !env.api.connected) return;
    this.state = 'opening';
    clearTimeout(this.retry);
    this.retry = null;
    // `screen`: this deck can show the screen as a conversation. A station
    // from before this does not know the word and answers as it always did.
    const api = env.api, params = { pane: this.p.id, limit: 50, screen: true };
    if (this.st !== api.station) params.station = this.st;
    if (this.session) { params.session = this.session; params.after = this.cursor; }
    try {
      const r = await api.call('pane.conversation.watch', params);
      // Let go of, or stepped away from, while the station was answering.
      if (this.disposed || this.parked) { api.send('pane.conversation.unwatch', { chan: r.chan }); this.state = 'off'; return; }
      this.chan = r.chan;
      api.chans.set(r.chan, {
        onConversation: (a) => this.apply(a),
        onEnd: () => { this.unwatch(); this.problem = 'This pane was closed.'; this.draw(); },
        onUnreachable: () => { this.unwatch(); this.again(`${this.st} stopped answering. Trying again…`); },
      });
      this.state = 'watching';
      this.tries = 0;
      this.problem = '';
      this.apply(r);
    } catch (e) {
      this.state = 'off';
      if (this.disposed || this.parked) return;
      // A station from before the conversation view has no such call.
      if (e.code === 'not_found' && /method/i.test(e.message || '')) {
        this.old = true;
        this.gone(`${NO_CONV}that station needs an update (${this.st} runs a spandeck from before the conversation view)`);
      } else if (e.code === 'not_found') this.gone(NO_CONV + 'it is not on its station any more');
      else this.again(`The conversation could not be loaded: ${e.message}. Trying again…`);
    }
  }

  gone(reason) {
    const was = this.available;
    this.available = false;
    this.reason = reason;
    this.draw();
    if (was !== false) settle(this);
  }

  again(text) {
    this.problem = text;
    this.draw();
    clearTimeout(this.retry);
    // By the schedule every reconnect uses (api.js): soon, then up to 5 s.
    this.retry = setTimeout(() => { this.retry = null; if (!this.disposed) this.watch(); }, Math.max(retryIn(this.tries = (this.tries || 0) + 1), 50));
  }

  unwatch() {
    if (this.chan !== null) { env.api.chans.delete(this.chan); env.api.send('pane.conversation.unwatch', { chan: this.chan }); }
    this.chan = null;
    this.state = 'off';
  }

  // The connection came back: ask for what came after the cursor, no more.
  restored() { this.chan = null; this.state = 'off'; if (!this.parked) this.watch(); }

  // Stepped away from, in a phone's layout: nothing is watched and nothing
  // runs, and what was read, where it was scrolled to and what was being
  // written are kept for when the owner steps back. Watching again asks only
  // for what came after the cursor.
  park() {
    clearTimeout(this.retry);
    this.retry = null;
    if (this.state === 'watching') this.unwatch();
    this.stopTalking();
  }

  put(it) {
    if (!it || typeof it.id !== 'string') return;
    it._v = ++this.ver;
    const had = this.byId.get(it.id);
    this.byId.set(it.id, it);
    if (had) { this.items[this.items.indexOf(had)] = it; return; }
    const last = this.items[this.items.length - 1];
    this.items.push(it);
    const before = (a, b) => { const [x, y] = idOrder(a.id), [u, v] = idOrder(b.id); return x - u || y - v; };
    if (last && before(last, it) > 0) this.items.sort(before);
  }

  // One answer of the station: the first page, or what came after the cursor.
  apply(a) {
    if (!a || this.disposed) return;
    // (Where the log is now is taken before anything is drawn again: a
    // scroll the browser has not told of yet would otherwise be undone
    // by an answer that arrives in that moment.)
    if (this.log.isConnected && this.log.scrollTop !== this.top) this.note();
    const was = this.available;
    if (a.available === false) {
      this.available = false;
      this.reason = typeof a.reason === 'string' ? a.reason : NO_CONV + 'the station did not say why';
      this.items = []; this.byId.clear(); this.session = null; this.cursor = 0; this.first = null; this.moreBefore = false; this.title = null;
    } else {
      const fresh = a.reset === true || was !== true || (this.session && a.session !== this.session);
      if (fresh) { this.items = []; this.byId.clear(); this.first = null; this.details.clear(); this.full.clear(); this.stuck = true; this.seeded = false; }
      this.available = true;
      this.source = a.source === 'screen' ? 'screen' : 'transcript';
      this.reason = this.source === 'screen' && typeof a.reason === 'string' ? a.reason : '';
      this.session = a.session;
      const empty = !this.items.length;
      for (const it of a.items || []) this.put(it);
      for (const it of a.updated || []) this.put(it);
      if (typeof a.cursor === 'number') this.cursor = a.cursor;
      // Where the page above begins is known from the first page only.
      if (empty && (a.items || []).length) { this.first = a.first ?? null; this.moreBefore = a.more_before === true; }
      this.title = typeof a.title === 'string' && a.title ? a.title : null;
      this.notUnderstood = Number(a.not_understood) || 0;
      this.olderDropped = a.older_dropped === true;
    }
    if (a.live && typeof a.live === 'object') { this.live = a.live; this.liveAt = performance.now(); }
    this.draw();
    this.seeded = true;
    if (this.title) titles.set(this.key, this.title);
    // Whether there is a conversation decides which face is shown.
    if (was !== this.available) settle(this);
  }

  async older() {
    if (!this.moreBefore || this.paging || this.first === null || !this.session) return;
    this.paging = true;
    try {
      const a = await env.api.on(this.st, 'pane.conversation', { pane: this.p.id, session: this.session, before: this.first, limit: 50, screen: true });
      if (a.available !== true || a.reset || a.session !== this.session) return;
      const height = this.log.scrollHeight, top = this.log.scrollTop;
      for (const it of a.items || []) this.put(it);
      this.first = a.first ?? this.first;
      this.moreBefore = a.more_before === true && (a.items || []).length > 0;
      this.stuck = false;
      this.drawLog();
      // What was being read stays where it was: the page grew above it.
      this.log.scrollTop = top + (this.log.scrollHeight - height);
      this.top = this.log.scrollTop;
    } catch (e) { toast('Earlier messages could not be loaded: ' + e.message, 'error'); } finally { this.paging = false; }
  }

  // ----------------------------------------------------------------- reading

  // Where the log is now. The browser tells of a scroll only with its next
  // frame, and a page that is drawn again before then (or a window that
  // draws no frames) would put the log back where it was told of last.
  note() {
    if (!this.log.isConnected || !this.log.clientHeight) return false;
    // A log whose room changed has not been scrolled by the owner.
    this.resized();
    this.stuck = this.log.scrollHeight - this.log.scrollTop - this.log.clientHeight < 48;
    this.top = this.log.scrollTop;
    return true;
  }

  scrolled() {
    if (!this.note()) return;
    if (this.top < 160) this.older();
    this.maybeRead();
  }

  // After the page was drawn again: the log is where it was left, or at the
  // end if that is where the owner was.
  placed() {
    if (!this.log.isConnected) return;
    const to = this.stuck ? this.log.scrollHeight : this.top;
    if (Math.abs(this.log.scrollTop - to) > 1) this.log.scrollTop = to;
    this.top = this.log.scrollTop;
    this.tall = this.log.clientHeight || this.tall;
    this.maybeRead();
  }

  // The log's room changed (a phone's keyboard came up or went, a card
  // appeared, the keys were asked for): what was last in sight above the
  // message box still is. At the end, it stays at the end; further up, the
  // line at the bottom edge stays at the bottom edge.
  resized(measured = false) {
    if (!this.log.isConnected) return;
    // (The box first: how tall it may be follows the room, and the log's
    // height follows the box.)
    if (this.box?.isConnected && this.box.style.height) this.fitBox();
    const tall = this.log.clientHeight, was = this.tall;
    this.tall = tall;
    if (!tall || !was || tall === was) return;
    // (Scrolled since it was last told of: where it was in its old room.
    // A log that only grew taller near its end was moved by the browser,
    // which keeps it within its end, and not by the owner.)
    const end = this.log.scrollHeight - tall, held = this.top > end && Math.abs(this.log.scrollTop - end) <= 1;
    if (!measured && this.log.scrollTop !== this.top && !held) {
      this.stuck = this.log.scrollHeight - this.log.scrollTop - was < 48;
      this.top = this.log.scrollTop;
    }
    this.log.scrollTop = this.stuck ? this.log.scrollHeight : Math.max(0, this.top + (was - tall));
    this.top = this.log.scrollTop;
  }

  // The owner has seen the newest item: it is on screen and the page is in front.
  maybeRead() {
    if (this.available !== true || this.source === 'screen' || !this.live?.unread || !this.stuck || !this.cursor || this.readTo >= this.cursor) return;
    if (document.visibilityState !== 'visible' || !this.log.isConnected || !this.log.clientHeight) return;
    this.readTo = this.cursor;
    env.api.on(this.st, 'pane.read', { pane: this.p.id, upto: this.cursor }).catch(() => { this.readTo = -1; });
  }

  // ------------------------------------------------------------------- draw

  // (The dock first: what it holds decides how much room the log has, and
  // the log goes to its end in the room it will have.)
  draw() { this.drawBar(); this.drawDock(); this.drawLog(); }

  rev(id) { return this.revs.get(id) || 0; }
  touch(id) { this.revs.set(id, this.rev(id) + 1); this.drawLog(); }
  toggle(flag, id) { this.open.has(flag) ? this.open.delete(flag) : this.open.add(flag); this.touch(id); }

  node(cache, used, key, sig, make) {
    let n = cache.get(key);
    if (!n || n.sig !== sig) { n = { sig, el: make() }; cache.set(key, n); }
    used.add(key);
    return n.el;
  }

  why() { return (this.reason || '').startsWith(NO_CONV) ? this.reason.slice(NO_CONV.length) : this.reason; }

  signIn(raw) {
    return !this.readOnlyView && chatSignIn(env.api, this.st, this.p, () => setFace(this.st, this.p, 'terminal'), raw);
  }

  drawBar() {
    const p = this.p, phone = env.isPhone(), face = faceOf(this.st, p);
    const next = this.where === 'leaf' ? [] : queue(this.key);
    const title = this.title || titles.get(this.key) || p.name;
    const sub = [p.agent === 'shell' ? 'shell' : p.agent_name, p.role ? 'role: ' + p.role : null, this.st, p.project].filter(Boolean).join(' · ');
    // On a phone the bar is on its station's colour and says the station
    // first: with one pane on screen, nothing else says whose it is.
    const tint = phone ? env.stationColour(this.st) : '';
    const state = stateOf(p);
    const pct = [p.usage ? 1 : 0, p.usage?.context_pct ?? null, p.usage?.context_tokens ?? null];
    const files = env.files ? env.files(this.st, p) : null;
    const compact = env.compactPane() && this.where !== 'leaf';
    const sig = JSON.stringify([compact, p.signin, this.readOnlyView, phone, tint, !!files, title, sub, p.cwd || '', state, p.needs_reason, face, this.available, this.available === false ? this.reason : '', next.length, next[0] && keyOf(next[0].st, next[0].p), this.where, p.name, pct, p.rapid?.says, chipsSig(this.st, p), this.subsSig(), p.role || '', !!(env.role && env.role(this.st, p, null))]);
    if (sig === this.barSig) return;
    this.barSig = sig;
    const pick = (to) => h('button', { type: 'button', class: face === to ? 'on' : '', 'aria-pressed': String(face === to), onclick: (e) => { e.currentTarget.blur(); if (face !== to) setFace(this.st, p, to); } }, to === 'chat' ? 'Chat' : 'Terminal');
    const menu = (e) => {
      const b = e.currentTarget.getBoundingClientRect();
      env.paneMenu({ clientX: e.clientX || b.left, clientY: e.clientY || b.bottom + 2, preventDefault() {}, stopPropagation() {} }, this.st, this.p, this.where === 'phone' ? 'zoom' : this.where,
        face === 'terminal' ? this.bar.closest('.phone-pane, .phone-layout')?.querySelector('.pane')?.paneTerm : null);
    };
    this.bar.classList.toggle('has-next', next.length > 0);
    this.bar.classList.toggle('st-bar', !!tint);
    if (tint) this.bar.style.setProperty('--st', tint); else this.bar.style.removeProperty('--st');
    sync(this.bar, [
      phone ? h('a', { class: 'btn chat-back', href: '#/fleet', 'aria-label': 'Back to the list' }, '‹') : null,
      face === 'chat' && p.signin && !this.readOnlyView
        ? h('button', { class: 'primary', onclick: () => this.signIn() }, 'Sign in…')
        : h('span', { class: 'dot ' + state, title: p.needs_reason || STATE_LABEL[state] || state }),
      h('div', { class: 'chat-title', title: `${p.name} · ${p.address}` }, h('b', compact ? {
        role: 'button', tabIndex: 0, 'aria-haspopup': 'dialog', onclick: env.paneDetails,
        onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); env.paneDetails(); } },
      } : {}, title),
        // Its role, where the owner can give it another (app.js, roleMenu).
        env.role && env.role(this.st, p, null)
          ? h('button', { type: 'button', class: 'chip role-chip' + (p.role ? '' : ' none'), 'aria-haspopup': 'menu', 'aria-label': p.role ? `Role of ${p.name}: ${p.role}. Change it` : `${p.name} has no role. Give it one`, title: p.role ? 'Its role in the project. Press to give it another.' : 'It has no role. Press to give it one.', onclick: (e) => { e.stopPropagation(); env.role(this.st, this.p, e); } }, (p.role || 'role') + ' ▾')
          : null,
        tint ? h('span', { class: 'chat-sub' }, h('b', { class: 'st-name' }, this.st), h('span', { class: 'muted' }, sub.split(' · ').filter(x => x !== this.st).map(x => ' · ' + x).join('')))
          : h('span', { class: 'muted' }, sub),
        // The folder its program was started in. A long path loses its
        // beginning, not its end (the mark keeps the first "/" in place).
        // With the file explorer (files.js) a tap on it shows that folder's files.
        p.cwd ? h('span', { class: 'muted mono chat-cwd' + (files ? ' opens' : ''), title: `The folder ${p.agent === 'shell' ? 'this shell' : 'this agent'} was started in: ${p.cwd}${files ? '. Tap to see its files.' : ''}`, 'aria-label': `Folder: ${p.cwd}`,
          ...(files ? { role: 'button', tabIndex: 0, onclick: (e) => { e.stopPropagation(); files(); }, onkeydown: (e) => { if (e.key === 'Enter') files(); } } : {}) }, '\u200e' + p.cwd) : null,
        // What is known at a glance, as chips on a third line (chips.js).
        phone ? null : chatChips(this.st, p, p.usage ? () => this.usageSheet() : null)),
      this.available === false
        ? h('span', { class: 'chat-why', role: 'note' }, 'Terminal only: ' + this.why())
        : h('div', { class: 'chat-switch', role: 'group', 'aria-label': 'Show this pane as' }, pick('chat'), pick('terminal')),
      next.length ? h('button', { type: 'button', class: 'chat-next', title: `Next: ${next[0].p.name} on ${next[0].st} (${next[0].why})`, 'aria-label': `Next of ${plural(next.length, 'pane')} that need you: ${next[0].p.name}, ${next[0].why}`,
        onclick: () => env.go(env.paneUrl(next[0].st, next[0].p.id)) }, 'Next ›', h('span', { class: 'count' }, next.length)) : null,
      compact && phone && face === 'terminal' && p.agent !== 'shell' && !p.exited && ['working', 'needs_you'].includes(state)
        ? h('button', { type: 'button', class: 'mini danger pane-stop', onclick: () => this.stopTurn() }, 'Stop') : null,
      this.readOnlyView && face === 'chat' ? h('button', { type: 'button', class: 'write-again', onclick: () => {
        this.readOnlyView = false; this.draw(); this.resized(); this.box.focus();
      } }, 'Write') : null,
      this.subsChip(),
      !phone && this.where !== 'leaf' ? env.foldButton('side', 'sidebar') : null,
      this.where !== 'leaf' ? env.foldButton('head', 'header details') : null,
      this.ringEl(),
      h('button', { type: 'button', class: 'icon-btn chat-more', 'aria-label': 'Pane menu', title: 'Pane menu', 'aria-haspopup': 'menu', onclick: menu }, '⋯'),
      rapidLine(p),
      // On a phone: two chips and any warning in a row of their own; a tap
      // opens the sheet with everything.
      phone ? phoneChips(this.st, p) : null,
    ].filter(Boolean));
  }

  // How full the agent's context is, as a small ring, in every agent's
  // chat. Filled only by what the agent's own session data says: with a
  // count and no known limit the ring is empty and says the count; with
  // nothing reported it is a dashed ring that says so. Never a made-up
  // share. (A shell has no context and no ring.)
  ringEl() {
    const u = this.p.usage;
    if (!u) return null;
    const pct = typeof u.context_pct === 'number' ? u.context_pct : null;
    const known = u.context_tokens !== null && u.context_tokens !== undefined;
    const level = pct === null ? (known ? ' count' : ' none') : pct >= 90 ? ' full' : pct >= 70 ? ' high' : '';
    const says = pct !== null ? `Context ${pct}% used` : known ? `Context ${fmtTokens(u.context_tokens)} tokens used, its limit is not known` : 'Context not reported';
    const ring = h('span', { class: 'ring', 'aria-hidden': 'true' });
    ring.style.setProperty('--pct', String(Math.max(0, Math.min(100, pct || 0))));
    return h('button', { type: 'button', class: 'chat-ring' + level, 'aria-label': says, title: says, 'aria-haspopup': 'dialog', dataset: { pct: pct === null ? '' : String(pct) },
      onclick: (e) => { e.currentTarget.blur(); this.usageSheet(); } }, ring);
  }

  // What is known of the agent's model and what it has used. Only what
  // the station was told: a line that is not known is not there.
  usageSheet() {
    const u = this.p.usage || {}, M = this.live?.model || {};
    const fact = (label, value) => (value ? h('div', { class: 'fact' }, h('span', { class: 'muted' }, label), h('b', {}, value)) : null);
    const known = (n) => n !== null && n !== undefined;
    const now = (this.live?.now_ms || 0) + (performance.now() - this.liveAt);
    const packed = [...this.items].reverse().find(x => x.kind === 'notice' && x.what === 'compacted' && typeof x.ts_ms === 'number');
    const box = dialog('Context and usage', (close) => h('div', { class: 'usage-sheet' },
      h('div', { class: 'facts' },
        fact('Model', u.model || M.model || ''),
        fact('Effort', M.effort ? cap1(M.effort) : ''),
        fact('Context', known(u.context_tokens) ? (u.context_window ? `${fmtTokens(u.context_tokens)} of ${fmtTokens(u.context_window)} (${u.context_pct}% used)` : `${fmtTokens(u.context_tokens)} tokens (the model's window is not known)`) : ''),
        fact('Tokens in', known(u.input_tokens) ? exact(u.input_tokens) : ''),
        fact('Tokens out', known(u.output_tokens) ? exact(u.output_tokens) : ''),
        fact('Estimated cost', known(u.cost_estimate) ? fmtCost(u.cost_estimate) + ' at list prices' : ''),
        fact('Last compacted', packed && now > packed.ts_ms ? dur(now - packed.ts_ms) + ' ago' : '')),
      h('p', { class: 'muted small usage-why' }, u.note === 'not reported by this agent' ? `${this.p.agent_name || 'This agent'} keeps no usage where spandeck can read it: nothing is shown rather than a guess.`
        : !known(u.total_tokens) ? 'Nothing is reported yet: the numbers come with the agent\'s first reply.'
          : !u.context_window && known(u.context_tokens) ? 'The limit of this model\'s context is not known (it is not in the session data, and the price list does not name it), so no share is drawn.'
            : 'From the agent\'s own session data, for this conversation. A cost is an estimate at list prices, never a bill.'),
      h('div', { class: 'row end sheet-foot' },
        h('button', { type: 'button', onclick: close }, 'Close'),
        env.usage ? h('button', { type: 'button', class: 'primary usage-more', onclick: () => { close(); env.usage(this.st, this.p); } }, 'All usage for this pane') : null)));
    box.body.parentNode.classList.add('sheet', 'chat-sheet');
  }

  drawLog() {
    const used = new Set(), out = [], cache = this.nodes;
    const one = (key, sig, make) => out.push(this.node(cache, used, key, String(sig), make));
    if (this.available === null) one('load', this.problem, () => quiet(this.problem || 'Loading the conversation…'));
    else if (this.available === false) one('none', this.reason, () => quiet(this.reason));
    else {
      if (this.problem) one('problem', this.problem, () => quiet(this.problem, 'warn'));
      if (this.moreBefore) one('older', '', () => h('button', { type: 'button', class: 'chat-older', onclick: () => this.older() }, 'Show earlier messages'));
      else if (this.olderDropped) one('dropped', '', () => quiet('The start of this conversation is too far back to show here.'));
      // Made from the screen: said at the top, with why, where "Terminal
      // only" used to be said. A tap shows all of a long reason.
      if (this.source === 'screen') one('src', `${this.reason}|${this.open.has('src')}`, () => h('button', { type: 'button', class: 'chat-src' + (this.open.has('src') ? ' open' : ''), 'aria-expanded': String(this.open.has('src')), title: 'Chat is made from what this pane\'s terminal shows: what you sent, and what it printed after each. The terminal has everything.',
        onclick: () => { this.open.has('src') ? this.open.delete('src') : this.open.add('src'); this.drawLog(); } }, 'From the screen: ' + this.why()));
      if (!this.items.length) one('empty', this.source, () => quiet(this.source === 'screen' ? 'Nothing has been sent or printed here yet. Write below to start.' : 'Nothing has been said in this conversation yet. Write below to start.'));
      const items = this.items, working = this.live?.state === 'working';
      let lastDone = null;
      for (let i = 0; i < items.length;) {
        const it = items[i];
        if (RUN.has(it.kind)) {
          let j = i;
          while (j < items.length && RUN.has(items[j].kind)) j += 1;
          const run = items.slice(i, j);
          one('run:' + it.id, run.map(x => `${x.id}.${x._v}.${this.rev(x.id)}`).join(','), () => this.runEl(run));
          i = j;
          continue;
        }
        // A reply is complete when the turn went on to something that is not
        // more of it, or the agent is no longer working.
        // A note the owner cleared: left out, here and on every device.
        if (it.kind === 'notice' && NOTES.has(it.what) && this.isCleared(it.id)) { i += 1; continue; }
        const next = items[i + 1];
        const said = it.kind === 'text' || it.kind === 'screen';
        const done = said && (next ? !(RUN.has(next.kind) || next.kind === 'text') : !working);
        if (done && it.kind === 'text') lastDone = it;
        const heldId = it.kind === 'question' || it.kind === 'plan' ? this.heldFor(it.id)?.id || '' : '';
        one('i:' + it.id, `${it._v}.${this.rev(it.id)}.${done}.${heldId}`, () => this.itemEl(it, done));
        i += 1;
      }
      if (this.notUnderstood > 0) one('lost', this.notUnderstood, () => h('div', { class: 'chat-quiet warn omitted' },
        h('span', {}, `${plural(this.notUnderstood, 'record')} not shown`, h('span', { class: 'omitted-help' }, ': open the terminal to see everything.')), ' ',
        h('button', { type: 'button', class: 'mini', onclick: () => setFace(this.st, this.p, 'terminal') }, 'Open terminal')));
      // Said once, when it arrives; not for what was already there.
      if (lastDone && lastDone.id !== this.spoken) {
        if (this.seeded && this.spoken !== undefined) this.said.textContent = 'The agent replied: ' + String(lastDone.text || '').slice(0, 600);
        this.spoken = lastDone.id;
      } else if (!lastDone && this.spoken === undefined && this.available === true) this.spoken = null;
    }
    sync(this.log, out);
    for (const key of [...cache.keys()]) if (!used.has(key)) cache.delete(key);
    // (Where it was put is where it is known to be: otherwise the next
    // redraw takes the log for moved by the owner, and a log that has since
    // grown, as fonts arrive, for one no longer at its end.)
    if (this.stuck) { this.log.scrollTop = this.log.scrollHeight; this.top = this.log.scrollTop; }
    this.maybeRead();
  }

  // A run of tool calls, folded into one line.
  // (What a tool call made and no reply names is shown under the run: the
  // real Antigravity, 17 Nov 2026, made a picture and stopped before it
  // said where.)
  runEl(run) {
    const el = this.runRows(run);
    const said = new Set();
    for (const x of this.items) if (x.kind !== 'tool' && Array.isArray(x.media)) for (const m of x.media) said.add(m && m.id);
    const media = [];
    // (Files the agent sent have their own card: not shown twice.)
    const sent = run.filter(x => this.sentOf(x));
    for (const x of run) if (x.kind === 'tool' && Array.isArray(x.media) && !sent.includes(x)) for (const m of x.media) if (m && !said.has(m.id) && !media.some(k => k.id === m.id)) media.push(m);
    if (!media.length && !sent.length) return el;
    return h('div', { class: 'chat-run-made' }, el, sent.map(x => this.sentEl(x)), media.length ? this.madeEl({ media }) : null);
  }

  // ---- files an agent sent ----

  // The owner's report of 21 Nov 2026: Claude Code "sent" files twelve
  // times with its own tool and nothing appeared here. A tool step that
  // sent files (`sent`, from a station that says `sent_files`) has a card
  // under it. A step that failed, or one from a station from before, is
  // the tool step it always was.
  sentOf(it) {
    const s = it && it.kind === 'tool' && it.sent;
    if (!s || typeof s !== 'object' || !Array.isArray(s.files) || ['error', 'denied', 'interrupted'].includes(it.status)) return null;
    const files = s.files.filter(f => f && typeof f.path === 'string' && f.path).slice(0, SENT_MAX);
    return files.length ? { files, caption: typeof s.caption === 'string' ? s.caption : '', more: Math.max(0, Number(s.more) || 0) + Math.max(0, s.files.length - files.length) } : null;
  }

  // The card: what the agent wrote under them, and each file by its name.
  // Every word of it is the agent's text and goes on the page as text. A
  // file is asked of the pane's station as the owner, by the calls the
  // Files panel makes; what it is, the station says from its first bytes.
  // (A run is drawn again with each step it gains: the card is kept.)
  sentEl(it) {
    const s = this.sentOf(it), sig = JSON.stringify(s);
    const had = (this.sentCards ||= new Map()).get(it.id);
    if (had && had.sig === sig) return had.el;
    const n = s.files.length + s.more, can = env.hasCap(this.st, 'files');
    const el = h('div', { class: 'chat-sent', role: 'group', 'aria-label': `The agent sent you ${plural(n, 'file')}`, dataset: { sent: it.id } },
      h('div', { class: 'sent-head muted small' }, `The agent sent you ${plural(n, 'file')}`),
      s.caption ? h('div', { class: 'sent-caption' }, s.caption) : null,
      h('div', { class: 'sent-files' }, s.files.map(f => this.sentFile(f, can))),
      s.more ? h('div', { class: 'muted small sent-more' }, `and ${s.more} more`) : null);
    this.sentCards.set(it.id, { sig, el });
    return el;
  }

  sentFile(f, can) {
    const st = this.st, path = f.path, name = String(f.name || '') || path, kind = previewKind(name);
    const says = h('span', { class: 'muted sent-says' }, can ? 'Looking for it…' : `${st} needs updating before its files can be opened here.`);
    const acts = h('span', { class: 'sent-acts' });
    const row = h('div', { class: 'sent-file', dataset: { name } }, h('span', { class: 'att-what' }, h('b', { title: path }, h('bdi', {}, name)), says), acts);
    if (!can) return row;
    env.api.on(st, 'files.stat', { path }).then((e) => {
      const isFile = e && (e.kind === 'file' || (e.kind === 'link' && e.target === 'file'));
      if (!isFile) { says.textContent = `This is not a file on ${st}.`; row.classList.add('gone'); return; }
      const open = () => previewFile(st, path, name, e);
      says.textContent = `${fileSize(Number(e.size) || 0)} · on ${st}`;
      const word = kind === 'video' || kind === 'audio' ? 'Play' : 'Open';
      acts.append(
        h('button', { type: 'button', class: 'primary sent-open', 'aria-label': `${word} ${name}`, onclick: open }, word),
        h('button', { type: 'button', class: 'sent-get', 'aria-label': `Download ${name}`, onclick: () => downloadFile(st, path, name) }, 'Download'));
      if (kind !== 'image') return;
      // A picture, small: drawn only if the station says it is one.
      fileTicket(st, { path, inline: true }).then((t) => {
        const img = h('img', { class: 'sent-thumb', alt: `Picture: ${name}`, loading: 'lazy' });
        const pic = h('button', { type: 'button', class: 'sent-pic', 'aria-label': `Picture ${name}: show it large`, onclick: open }, img);
        img.addEventListener('error', () => { pic.remove(); row.dataset.pic = 'no'; });
        img.src = t.url;
        row.prepend(pic);
      }, () => {});
    }, (err) => {
      // (Another station's answer comes with the code or with its words.)
      says.textContent = err && (err.code === 'not_found' || /\bnot found\b/i.test(err.message || '')) ? `It is not on ${st} any more.` : `It could not be looked at on ${st}: ${(err && err.message) || 'no answer'}`;
      row.classList.add('gone');
    });
    return row;
  }

  runRows(run) {
    const tools = run.filter(x => x.kind !== 'thinking');
    const total = run.reduce((n, x) => n + (typeof x.duration_ms === 'number' ? x.duration_ms : 0), 0);
    if (!tools.length) return quiet('Thought' + (total ? ' ' + dur(total) : ''), 'thought');
    if (tools.length === 1) return this.toolEl(tools[0]);
    const flag = 'run:' + run[0].id, open = this.open.has(flag);
    const running = tools.some(x => x.status === 'running'), failed = tools.filter(x => x.status === 'error').length;
    const label = `${running ? 'Working: ' + plural(tools.length, 'tool') + ' so far' : 'Ran ' + plural(tools.length, 'tool')}${total ? ' · ' + dur(total) : ''}${failed ? ` · ${failed} failed` : ''}`;
    return h('div', { class: 'chat-run' + (open ? ' open' : '') },
      h('button', { type: 'button', class: 'chat-fold', 'aria-expanded': String(open), onclick: () => this.toggle(flag, run[0].id) }, h('span', {}, label), h('span', { class: 'chev', 'aria-hidden': 'true' }, open ? '▾' : '›')),
      open ? h('div', { class: 'chat-run-rows' }, tools.map(x => this.toolEl(x))) : null);
  }

  toolEl(it) {
    const flag = 't:' + it.id, open = this.open.has(flag);
    const status = STATUS.includes(it.status) ? it.status : 'other';
    const mark = { running: '…', ok: '✓', done: '✓', error: '✕', denied: '⊘', interrupted: '■', other: '·' }[status];
    const word = { running: 'running', error: 'failed', denied: 'denied', interrupted: 'stopped', other: String(it.status || '') }[status] || '';
    const name = it.kind === 'tasks' ? 'Task · ' + (it.name || 'agent') : String(it.name || 'tool');
    const changed = typeof it.added === 'number' || typeof it.removed === 'number' ? `+${it.added || 0} −${it.removed || 0}` : '';
    return h('div', { class: 'chat-tool ' + status },
      h('button', { type: 'button', class: 'chat-tool-row', 'aria-expanded': String(open), onclick: () => this.toggle(flag, it.id) },
        h('span', { class: 'tool-mark', 'aria-hidden': 'true' }, mark), h('b', {}, name), h('span', { class: 'tool-sum' }, it.summary || ''),
        changed ? h('span', { class: 'tool-note' }, changed) : null, word ? h('span', { class: 'tool-note ' + status }, word) : null,
        it.background ? h('span', { class: 'tool-note' }, 'in the background') : null,
        typeof it.duration_ms === 'number' ? h('span', { class: 'tool-note' }, dur(it.duration_ms)) : null,
        h('span', { class: 'chev', 'aria-hidden': 'true' }, open ? '▾' : '›')),
      open ? this.detailEl(it) : null);
  }

  // What a call was given and what came back, asked for when its row is opened.
  detailEl(it) {
    const d = this.details.get(it.id);
    if (!d || (d.v !== it._v && !d.asking)) this.askDetail(it);
    if (!d || (!d.res && !d.error)) return h('div', { class: 'chat-detail muted' }, 'Loading…');
    if (d.error) return h('div', { class: 'chat-detail warn-text' }, d.error);
    const r = d.res, parts = [];
    const fields = r.input && r.input.fields && typeof r.input.fields === 'object' ? Object.entries(r.input.fields) : [];
    const files = Array.isArray(r.diff?.files) ? r.diff.files : [];
    for (const [k, v] of fields) {
      if (files.length && ['file_path', 'old_string', 'new_string', 'content', 'edits', 'replace_all'].includes(k)) continue;
      if (k === 'command') parts.push(this.clamp(it, 'in:' + k, String(v), 'chat-cmd'));
      else parts.push(h('div', { class: 'chat-field' }, h('span', { class: 'muted small' }, k), this.clamp(it, 'in:' + k, String(v), 'chat-val')));
    }
    if (r.input?.more) parts.push(h('div', { class: 'muted small' }, 'Some of what it was given is too long to show here.'));
    if (files.length) parts.push(h('div', { class: 'chat-diff' },
      files.map(f => h('div', { class: 'diff-file' },
        h('div', { class: 'diff-name' }, String(f.file || ''), f.created ? ' (new file)' : f.deleted ? ' (deleted)' : ''),
        h('pre', { class: 'diff-lines' }, (Array.isArray(f.hunks) ? f.hunks : []).flatMap(k => [
          h('span', { class: 'diff-hunk' }, `@@ -${Number(k.old_start) || 0},${Number(k.old_lines) || 0} +${Number(k.new_start) || 0},${Number(k.new_lines) || 0} @@`),
          ...(Array.isArray(k.lines) ? k.lines : []).map(l => h('span', { class: String(l)[0] === '+' ? 'diff-add' : String(l)[0] === '-' ? 'diff-del' : 'diff-ctx' }, String(l) || ' '))])))),
      r.diff.more ? h('div', { class: 'muted small' }, 'The rest of this change is not shown here.') : null));
    if (r.output) {
      const pics = Number(r.output.images) || 0;
      parts.push(h('div', { class: 'muted small' }, 'Result' + (pics ? ` · ${plural(pics, 'picture')} not shown` : '')));
      parts.push(this.clamp(it, 'out', r.output.text || '(nothing was printed)', 'chat-out', r.output.next !== null && r.output.next !== undefined ? () => this.moreOutput(it) : null));
    } else if (it.status === 'running') parts.push(h('div', { class: 'muted small' }, 'No result yet.'));
    return h('div', { class: 'chat-detail' }, parts.length ? parts : h('span', { class: 'muted' }, 'Nothing more is recorded for this call.'));
  }

  // Long text is cut, with "Show more": first what is already here, then the
  // station's next page of it.
  clamp(it, what, text, cls, fetchMore) {
    const flag = `${what}:${it.id}`, open = this.open.has(flag);
    const lines = text.split('\n'), long = lines.length > 14 || text.length > 1600;
    const shown = open || !long ? text : lines.slice(0, 14).join('\n').slice(0, 1600);
    const more = long && !open ? () => this.toggle(flag, it.id) : fetchMore;
    return h('div', { class: 'chat-clamp' }, h('pre', { class: cls }, shown),
      more ? h('button', { type: 'button', class: 'mini', onclick: more }, 'Show more') : null);
  }

  async askDetail(it) {
    const d = this.details.get(it.id) || {};
    d.asking = true; d.v = it._v;
    this.details.set(it.id, d);
    try { d.res = await env.api.on(this.st, 'pane.conversation.detail', { pane: this.p.id, item: it.id, session: this.session }); d.error = null; } catch (e) { if (!d.res) d.error = 'The detail could not be loaded: ' + e.message; }
    d.asking = false;
    if (!this.disposed) this.touch(it.id);
  }

  async moreOutput(it) {
    const d = this.details.get(it.id), o = d?.res?.output;
    if (!o || o.next === null || o.next === undefined || d.asking) return;
    d.asking = true;
    try {
      const r = await env.api.on(this.st, 'pane.conversation.detail', { pane: this.p.id, item: it.id, session: this.session, offset: o.next });
      o.text = (o.text || '') + (r.output?.text || '');
      o.next = r.output ? r.output.next : null;
    } catch (e) { toast(e.message, 'error'); }
    d.asking = false;
    if (!this.disposed) this.touch(it.id);
  }

  // The whole of a text that was cut at the station's limit.
  async whole(it) {
    let text = '', offset = 0;
    try {
      for (let page = 0; page < 12 && offset !== null && offset !== undefined; page += 1) {
        const r = await env.api.on(this.st, 'pane.conversation.detail', { pane: this.p.id, item: it.id, session: this.session, offset });
        text += r.text?.text || '';
        offset = r.text ? r.text.next : null;
      }
      this.full.set(it.id, text);
      if (!this.disposed) this.touch(it.id);
    } catch (e) { toast(e.message, 'error'); }
  }

  // Under what an agent said, once it is whole: copy it, and hear it. Small
  // marks, with their words for a screen reader and on a long press.
  // (Copy is under every reply, as soon as it is there, and copies that
  // reply's own source: the markdown as the agent wrote it. Read aloud is
  // under a reply that is whole.)
  actsEl(text, body, copied, speak = true) {
    return h('div', { class: 'chat-acts' },
      h('button', { type: 'button', class: 'chat-act act-copy', title: 'Copy', onclick: () => copyText(text, copied || 'Copied') }, 'Copy'),
      speak && canSpeak() ? h('button', { type: 'button', class: 'chat-act act-speak', title: 'Read aloud', 'aria-pressed': 'false', onclick: (e) => readAloud(body, e.currentTarget) }, 'Read aloud') : null);
  }

  isCleared(id) {
    if (this.showCleared) return false;
    return this.hid?.has(id) || (Array.isArray(this.live?.cleared) && this.live.cleared.includes(id));
  }

  // Clear a note: it is hidden in this conversation on every device of
  // the owner's (the pane's station keeps which). Nothing is deleted from
  // the agent's transcript or the archive.
  clearNote(it) {
    (this.hid ||= new Set()).add(it.id);
    this.drawLog();
    env.rpc(this.st, 'pane.notes.clear', { pane: this.p.id, session: this.session, item: it.id })
      .catch(() => { this.hid.delete(it.id); this.drawLog(); });
  }

  // "Show cleared notes", from the pane's menu.
  restoreNotes() {
    this.hid = new Set();
    env.rpc(this.st, 'pane.notes.clear', { pane: this.p.id, session: this.session, restore: true }).then(() => toast('The cleared notes are back')).catch(() => {});
  }

  // Something to read that is not part of the talk: one quiet line, which
  // opens, and a small mark that clears it.
  noteEl(it, label, text, body) {
    const flag = 'n:' + it.id, open = this.open.has(flag);
    const line = label + (label && text ? ': ' : '') + text.replace(/\s+/g, ' ');
    return h('div', { class: 'chat-note' + (open ? ' open' : ''), dataset: { note: it.what } },
      h('div', { class: 'chat-note-row' },
        h('button', { type: 'button', class: 'chat-note-line', 'aria-expanded': String(open), onclick: () => this.toggle(flag, it.id) },
          h('span', { class: 'note-text' }, open ? label : line), h('span', { class: 'chev', 'aria-hidden': 'true' }, open ? '▾' : '▸')),
        this.source === 'screen' && !this.session ? null
          : h('button', { type: 'button', class: 'chat-note-x', 'aria-label': 'Clear this note', title: 'Clear this note: it is hidden here on all your devices. The pane\'s menu brings cleared notes back.', onclick: () => this.clearNote(it) }, '×')),
      open ? h('div', { class: 'chat-note-body' }, body()) : null);
  }

  itemEl(it, done) {
    const text = this.full.get(it.id) ?? (typeof it.text === 'string' ? it.text : '');
    const rest = it.more && !this.full.has(it.id) ? h('button', { type: 'button', class: 'mini', onclick: () => this.whole(it) }, 'Show all of it') : null;
    const md = (src) => renderMarkdown(src, { openLink: url => this.signIn(url) || openLink(url), copy: (t) => copyText(t) });
    if (it.kind === 'user') {
      const from = { you: '', queued: 'sent when the agent was free', agent: `from ${it.from || 'another agent'}`, task: 'from a background task', schedule: 'a scheduled wake-up', system: 'from the agent program' };
      const mine = !it.origin || it.origin === 'you' || it.origin === 'queued';
      const label = it.origin in from ? from[it.origin] : String(it.origin || '');
      return h('div', { class: 'chat-user' + (mine ? '' : ' other') },
        label ? h('div', { class: 'chat-from' }, label) : null,
        Array.isArray(it.attachments) && it.attachments.length ? this.attachedEl(it.attachments) : null,
        text || !(Array.isArray(it.attachments) && it.attachments.length) ? h('div', { class: 'chat-bubble' }, text, it.images && !(Array.isArray(it.attachments) && it.attachments.length) ? h('div', { class: 'chat-from' }, plural(Number(it.images) || 0, 'picture') + ' attached') : null) : null, rest,
        text ? h('div', { class: 'chat-acts mine' }, h('button', { type: 'button', class: 'chat-act act-copy', title: 'Copy', onclick: () => copyText(text, 'Copied') }, 'Copy')) : null);
    }
    // What the pane printed, from its terminal. An agent's comes as parts:
    // prose, drawn like any reply, and rows that are a layout, in the block
    // a reply's code has. A shell's is its rows, in that block. The block
    // never wraps and scrolls sideways inside itself.
    if (it.kind === 'screen') {
      // A block that turned out to hold nothing (only the prompt the next
      // message was typed at, which is the next block's): not drawn.
      if (!text) return h('div', { hidden: true });
      const flag = 's:' + it.id, open = this.open.has(flag);
      const mono = (t, says) => h('div', { class: 'md-code chat-mono' }, h('pre', { tabIndex: 0, 'aria-label': says }, h('code', {}, t)));
      const says = it.open ? 'What the pane has printed since' : 'What the pane printed';
      const parts = !this.full.has(it.id) && Array.isArray(it.parts) ? it.parts.filter(x => x && typeof x.text === 'string' && x.text) : null;
      const label = it.whole ? (it.open ? 'The screen now' : 'The screen then') : '';
      let body, copy = text, more = null;
      if (parts) {
        // Nothing on its screen but its own frame and message box.
        if (!parts.length) return it.open ? quiet('Nothing to read on its screen yet.') : h('div', { hidden: true });
        body = h('div', { class: 'chat-parts' }, parts.map(x => (x.prose ? md(x.text) : mono(x.text, says))));
        copy = parts.map(x => x.text).join('\n\n');
      } else {
        const lines = text.split('\n'), long = lines.length > SCREEN_LINES;
        body = mono(open || !long ? text : lines.slice(-SCREEN_LINES).join('\n'), says);
        if (long && !open) more = h('button', { type: 'button', class: 'mini', onclick: () => this.toggle(flag, it.id) }, `Show ${plural(lines.length - SCREEN_LINES, 'earlier line')}`);
      }
      // A block still being printed is cut by the station to its last
      // lines: all of it is in the terminal.
      more ||= !it.more || this.full.has(it.id) ? null
        : it.open ? h('button', { type: 'button', class: 'mini', onclick: () => setFace(this.st, this.p, 'terminal') }, 'Earlier lines are in the terminal')
          : h('button', { type: 'button', class: 'mini', onclick: () => { this.open.add(flag); this.whole(it); } }, 'Show all of it');
      return h('div', { class: 'chat-text chat-screen' + (it.open ? ' open' : '') },
        label ? h('div', { class: 'chat-from' }, label) : null, more, body, this.madeEl(it),
        done || !it.open ? this.actsEl(copy, body, 'Copied', done) : null);
    }
    if (it.kind === 'text') {
      const body = md(text);
      return h('div', { class: 'chat-text' + (it.phase === 'commentary' ? ' commentary' : '') }, body, rest, this.madeEl(it),
        this.actsEl(text, body, 'Copied', done));
    }
    if (it.kind === 'question') {
      const held = it.status === 'waiting' && this.heldFor(it.id);
      const state = held ? ' · waiting for your answer, below' : { waiting: ' · waiting for an answer', dismissed: ' · not answered' }[it.status] || '';
      const qs = Array.isArray(it.questions) ? it.questions : [], answers = Array.isArray(it.answers) ? it.answers : [];
      // Held: the card below has the question and its choices; not twice.
      if (held) return h('div', { class: 'chat-box-item held-item' }, h('div', { class: 'chat-from' }, 'The agent asked' + state), qs.map(q => h('div', { class: 'chat-q' }, h('b', {}, String(q.question || '')))));
      return h('div', { class: 'chat-box-item' }, h('div', { class: 'chat-from' }, 'The agent asked' + state),
        qs.map(q => h('div', { class: 'chat-q' },
          q.header ? h('span', { class: 'chip' }, String(q.header)) : null, h('b', {}, String(q.question || '')),
          h('ul', {}, (Array.isArray(q.options) ? q.options : []).map(o => h('li', {}, String(o.label || ''), o.description ? h('span', { class: 'muted' }, ' — ' + o.description) : null))))),
        // With several questions, each answer says which one it is for.
        answers.map(a => h('div', { class: 'chat-answer' }, answers.length > 1 && Array.isArray(a) ? String(a[0]) + ' ' : 'Answered: ', h('b', {}, String(Array.isArray(a) ? a[1] : a)))));
    }
    if (it.kind === 'plan') {
      const held = it.status === 'waiting' && this.heldFor(it.id);
      const state = held ? 'waiting for your answer, below' : { waiting: 'waiting for your answer', approved: 'approved', rejected: 'sent back: keep planning', dismissed: 'set aside' }[it.status] || String(it.status || '');
      // Claude Code may leave the plan out of the call it writes to the
      // session file; what the hook was given has it.
      const plan = text || (held && typeof held.text === 'string' ? held.text : '');
      // Held: the plan is in the card below, with its buttons; not twice.
      if (held) return h('div', { class: 'chat-box-item held-item' }, h('div', { class: 'chat-from' }, 'The agent proposed a plan · ' + state));
      return h('div', { class: 'chat-box-item' }, h('div', { class: 'chat-from' }, 'The agent proposed a plan' + (state ? ' · ' + state : '')), plan ? md(plan) : h('div', { class: 'muted small' }, 'The text of this plan is not in the session file: it was shown in the terminal.'), rest);
    }
    if (it.kind === 'notice') {
      const flag = 'n:' + it.id, open = this.open.has(flag);
      const fold = (label, body) => h('div', { class: 'chat-run' + (open ? ' open' : '') },
        h('button', { type: 'button', class: 'chat-fold', 'aria-expanded': String(open), onclick: () => this.toggle(flag, it.id) }, h('span', {}, label), h('span', { class: 'chev', 'aria-hidden': 'true' }, open ? '▾' : '›')),
        open ? body() : null);
      switch (it.what) {
        case 'turn_ended': return quiet('Turn ended' + (typeof it.duration_ms === 'number' ? ' · ' + dur(it.duration_ms) : ''));
        case 'interrupted': return quiet('Stopped before it finished');
        case 'compacted': return quiet('The conversation was compacted' + (it.trigger === 'auto' ? ' by itself' : '')
          + (typeof it.pre_tokens === 'number' && typeof it.post_tokens === 'number' ? ` · ${fmtTokens(it.pre_tokens)} to ${fmtTokens(it.post_tokens)} tokens` : ''));
        case 'summary': return this.noteEl(it, 'Summary of the conversation before this', '', () => [md(text), rest]);
        case 'command_output': return this.noteEl(it, 'What the command printed', text, () => h('pre', { class: 'chat-out' }, text));
        case 'error': return quiet('Error: ' + text, 'err');
        // Claude Code's own recap (a `system` record of the subtype
        // `away_summary`). Its hint is kept for the opened note, with
        // where that setting is: it is a screen of Claude Code's own.
        case 'away_summary': return this.noteEl(it, 'While you were away', text.replace(RECAP_HINT, ''), () => [
          h('div', {}, text.replace(RECAP_HINT, '')),
          RECAP_HINT.test(text) ? h('div', { class: 'muted small' }, 'This recap is Claude Code\'s own. To turn recaps off, type /config in the terminal and switch them off there: it is a screen of Claude Code\'s, so spandeck does not press its keys for you.') : null]);
        case 'task': return this.noteEl(it, `A background task ${it.level || 'reported'}`, text, () => h('div', {}, text));
        // A short line is said as it is; a long one folds like the rest.
        case 'info': return text.length <= 120 ? quiet(text, it.level === 'warning' ? 'warn' : '') : this.noteEl(it, '', text, () => h('div', {}, text));
        // A picture the agent's own tool made, which its reply did not
        // have to name (the real Codex, 17 Nov 2026).
        case 'made': return this.madeEl(it) || quiet(`The agent made a picture: it is not on ${this.st} any more`);
        default: return quiet(String(it.what || 'notice'));
      }
    }
    // A kind from a later version: named, never an error.
    return quiet(String(it.kind || 'item'));
  }

  // The part above the message box: what the agent is doing, and what it
  // waits for. Each piece is rebuilt only when what it shows changes, so a
  // reason being typed into a card stays, and so does the keyboard.
  drawDock() {
    const L = this.live || {}, p = this.p, used = new Set(), cache = this.dockNodes;
    const exited = L.exited === true || p.exited;
    const working = L.state === 'working' && !exited;
    const subs = Array.isArray(L.subagents) ? L.subagents : [];
    const approvals = this.available === true && Array.isArray(L.approvals) ? L.approvals.filter(a => a && typeof a.approval === 'string') : [];
    // A question or a plan the station holds for the owner: answered here.
    const held = this.available === true && !exited && Array.isArray(L.questions) ? L.questions.filter(q => q && typeof q.id === 'string' && (q.kind === 'question' || q.kind === 'plan')) : [];
    for (const id of [...this.asking.keys()]) if (!held.some(q => q.id === id)) this.asking.delete(id);
    // (A card that has just appeared has the room: the keys are put away,
    // and are one tap back.)
    if (held.length && this.hadHeld !== held[0].id) this.keysOpen = false;
    this.hadHeld = held.length ? held[0].id : null;
    // One that waits and is not held is answered in the terminal: it was
    // not answered here in time, or its session cannot be held. Not shown
    // in the moment between the call being written and its hook asking.
    const now = (L.now_ms || 0) + (performance.now() - this.liveAt);
    const settled = (x) => L.state === 'needs_you' || typeof x.ts_ms !== 'number' || now - x.ts_ms > 4000;
    const waiting = this.available === true ? this.items.filter(x => (x.kind === 'question' || x.kind === 'plan') && x.status === 'waiting'
      && !held.some(q => q.item === x.id || (q.item === null && q.kind === x.kind))) : [];
    const asked = waiting.filter(settled);
    this.askSoon = waiting.length > asked.length || !!this.sentSlash;
    // The program asks whether to switch its model (the station read its
    // screen exactly): a card of its own, answered with the keys it takes.
    const switching = !exited && L.prompt && L.prompt.kind === 'model_switch' ? L.prompt : null;
    // A list the program draws to choose from, read from its screen by
    // the station: its rows, to tap. (One that grants something, or with
    // nothing marked, is `screen`: the terminal's own rows and the keys;
    // one that grants and is read whole also has its choices: `grantEl`.)
    // A command of the program's own was sent from here a moment ago:
    // what it opened in the terminal, if anything, is shown, since
    // nothing of it may ever be written to the conversation.
    const slash = this.sentSlash && !exited && !working && !switching && !L.prompt && performance.now() < this.sentSlash.until && !this.items.slice(this.sentSlash.n).some(x => x.kind !== 'user') ? this.sentSlash : (this.sentSlash = null);
    const blocked = !switching && !(L.prompt && (L.prompt.kind === 'picker' || L.prompt.kind === 'screen')) && !exited && this.available === true && !approvals.length && !asked.length && !held.length && (L.state === 'needs_you' || L.state === 'error');
    // Said to be stuck (the station's guess: stuck.rs): nothing waits at
    // a prompt, so it is a notice the owner can dismiss, with no rows of
    // the terminal and no keys. (A station from before says no `stuck`.)
    const stuck = blocked && L.state === 'needs_you' && L.stuck ? L.stuck : null;
    const waits = blocked && !stuck;
    // A banner that waits in the terminal shows the terminal's last lines.
    // (Made from the screen, the conversation already ends with them.)
    if (waits && !this.wasBlocked && this.source !== 'screen') this.peekOpen = true;
    if (!waits && this.wasBlocked && !working) this.peekOpen = false;
    this.wasBlocked = waits;
    this.clocks = [];
    const status = [];
    if (working) {
      const running = [...this.items].reverse().find(x => x.kind === 'tool' && x.status === 'running');
      const what = L.tool ? `${L.tool}${running?.summary ? ': ' + running.summary : ''}` : '';
      const from = L.tool && L.tool_since_ms ? L.tool_since_ms : L.state_since_ms;
      status.push(this.node(cache, used, 'work', `${what}|${from}|${this.peekOpen}`, () => {
        const time = h('span', { class: 'act-time' });
        return h('div', { class: 'chat-activity', dataset: { from: String(from || '') } },
          h('span', { class: 'dot working' }), h('span', { class: 'act-text' }, 'Working' + (what ? ' · ' + what : '')), time,
          h('button', { type: 'button', class: 'mini act-peek', 'aria-expanded': String(this.peekOpen), title: 'The last lines of the terminal', onclick: () => { this.peekOpen = !this.peekOpen; this.drawDock(); if (this.peekOpen) this.peek(); } }, this.peekOpen ? 'Hide peek' : 'Peek'));
      }));
      const el = status[status.length - 1];
      if (from && L.now_ms) this.clocks.push({ el: el.querySelector('.act-time'), base: L.now_ms - from });
    }
    // What runs beside the turn: on a computer the sub-agents are the
    // chip in the pane's header, and this link is for what else runs; on
    // a phone it is the chip, with the same words.
    const S = this.subsNow(), ownChip = env.isPhone() && S.cur.length > 0;
    const tasksSay = this.available !== true ? '' : ownChip ? this.subsWords(S, false) + (S.others.length ? ` · ${plural(S.others.length, 'other task')}` : '') : S.others.length ? plural(S.others.length, 'running task') : '';
    if (tasksSay) status.push(this.node(cache, used, 'subs', tasksSay, () => h('button', { type: 'button', class: 'chat-tasks', 'aria-haspopup': 'dialog', onclick: () => this.tasksSheet() }, tasksSay)));
    this.drawSubs();
    if ((this.peekOpen && (working || waits)) || slash) { status.push(this.peekEl); if (!this.peeked || slash) this.peek(); } else this.peeked = false;
    sync(this.acts, status);

    const cards = [];
    for (const a of approvals) cards.push(this.node(cache, used, 'ap:' + a.approval, a.summary, () => this.approvalEl(a)));
    for (const q of held) {
      const s = this.askState(q);
      cards.push(this.node(cache, used, 'held:' + q.id, `${s.rev}|${q.attached}|${q.until_ms}`, () => (q.kind === 'plan' ? this.planEl(q, s) : this.questionEl(q, s))));
    }
    for (const it of asked) {
      // Why it is the terminal's: the station says so when it let it go.
      const moved = typeof L.needs_reason === 'string' && /in the terminal now/.test(L.needs_reason) ? L.needs_reason : '';
      cards.push(this.node(cache, used, 'ask:' + it.id, `${it._v}|${moved}`, () => h('div', { class: 'chat-card ask terminal' },
        h('b', {}, it.kind === 'plan' ? 'The agent proposed a plan and waits for your answer in the terminal' : 'The agent asked you a question, in the terminal'),
        it.kind === 'plan' ? null : (Array.isArray(it.questions) ? it.questions : []).map(x => h('div', {}, String(x.question || ''))),
        h('div', { class: 'muted small' }, moved ? `It is not held here any more: ${moved.replace(/^its (question|plan) is in the terminal now \(?/, '').replace(/\)$/, '')}. The choices are in the terminal.`
          : 'It is not held here: this session was started before spandeck could hold a question, its station runs an older spandeck, or holding is switched off there. The choices are in the terminal.'),
        h('div', { class: 'wait-keys', role: 'group', 'aria-label': 'Keys for the terminal' },
          WAIT_KEYS.map(([label, bytes]) => h('button', { type: 'button', class: 'key', 'aria-label': KEY_SAYS[label] || label, onclick: () => this.key1(bytes) }, label)),
          h('button', { type: 'button', class: 'primary', onclick: () => setFace(this.st, p, 'terminal') }, 'Answer in the terminal')))));
    }
    // The program asks whether to trust the folder: the owner's one tap,
    // with the choice to remember it, or the terminal.
    const trustP = { agent_name: p.agent_name, trust: L.trust };
    const trustAsks = !exited && L.trust?.asks;
    if (trustAsks) cards.push(this.node(cache, used, 'trust', JSON.stringify(L.trust.asks), () => trustCard(trustP,
      (remember) => env.rpc(this.st, 'pane.trust_folder', { pane: p.id, remember }).catch(() => {}), () => setFace(this.st, p, 'terminal'))));
    if (trustAnsweredWords(trustP)) cards.push(this.node(cache, used, 'trusted', '', () => quiet(trustAnsweredWords(trustP) + '. It is in the ship\'s log.')));
    if (stuck && !trustAsks) cards.push(this.node(cache, used, 'stuck', `${stuck.kind}|${stuck.says}`, () => h('div', { class: 'chat-card stuck-note', role: 'status' },
      h('span', { class: 'stuck-says' }, `${p.name || 'This agent'} may be stuck: ${String(stuck.says || 'it keeps doing the same thing')}. Nothing waits for an answer.`),
      h('div', { class: 'row' },
        h('button', { type: 'button', class: 'stuck-fine', title: STUCK_FINE_SAYS, onclick: () => env.rpc(this.st, 'pane.stuck_fine', { pane: p.id }).catch(() => {}) }, 'It is fine'),
        h('button', { type: 'button', class: 'stuck-term', onclick: () => setFace(this.st, p, 'terminal') }, 'Open terminal')))));
    if (waits && !trustAsks) cards.push(this.node(cache, used, 'wait', `${L.state}|${L.needs_reason}`, () => h('div', { class: 'chat-card wait' + (L.state === 'error' ? ' err' : '') },
      h('b', {}, (L.state === 'error' ? 'Stopped on an error: ' : 'Waiting in the terminal: ') + (L.needs_reason || 'it needs you')),
      h('div', { class: 'wait-keys', role: 'group', 'aria-label': 'Keys for the terminal' },
        WAIT_KEYS.map(([label, bytes]) => h('button', { type: 'button', class: 'key', 'aria-label': KEY_SAYS[label] || label, onclick: () => this.key1(bytes) }, label)),
        h('button', { type: 'button', class: 'primary', onclick: () => setFace(this.st, p, 'terminal') }, 'Open terminal')))));
    // The program shows a list, or something else of its own, with key
    // names under it: a window over the conversation, which opens by
    // itself and goes when the program's own goes; and a line here, for
    // the record and to open it again.
    const showing = !exited && L.prompt && (L.prompt.kind === 'picker' || L.prompt.kind === 'screen') && L.prompt.picker ? L.prompt : null;
    // A question that grants something, read whole (21 Nov 2026, the
    // owner's report from a phone: "this multi choice is not showing up
    // in chat and it should"): a card here, with the program's own rows
    // and each of its choices to tap. It is shown once: its window (the
    // screen and the keys) does not open by itself over the card, and
    // "Its keys" on the card opens it.
    const grant = this.grantable(showing) ? showing : null;
    const gsig = grant ? `${grant.kind}|${grant.since_ms}` : '';
    if (grant && this.grantSig !== gsig) { this.grantSig = gsig; this.listShut = gsig; this.grantRows = ''; }
    if (!grant && this.grantSig) { if (this.listShut === this.grantSig) this.listShut = null; this.grantSig = null; this.grantRows = ''; }
    this.promptWindow(showing);
    if (grant) cards.push(this.node(cache, used, 'grant', JSON.stringify([grant.picker, this.picking, this.pickSaid, p.agent_name]), () => this.grantEl(grant)));
    else if (showing) cards.push(this.node(cache, used, 'list', `${showing.kind}|${showing.name}`, () => h('div', { class: 'chat-card wait list-line' },
      h('b', {}, `${p.agent_name || 'The program'} shows ${showing.kind === 'picker' ? 'a list to choose from' : 'something in its terminal'}: ${String(showing.name || '')}`),
      h('div', { class: 'row' }, h('button', { type: 'button', class: 'primary list-open', onclick: () => { this.listShut = null; this.drawDock(); } }, 'Show it'),
        h('button', { type: 'button', onclick: () => this.key1('\x1b') }, 'Cancel (Esc)'), h('button', { type: 'button', onclick: () => setFace(this.st, p, 'terminal') }, 'Open terminal')))));
    if (slash) cards.push(this.node(cache, used, 'slash', slash.text, () => h('div', { class: 'chat-card wait slash-sent' },
      h('b', {}, `You sent ${slash.text}`),
      h('div', { class: 'muted small' }, `What ${p.agent_name || 'the program'} shows for it is in its terminal: its last rows are above, and these keys go to it. A list to choose from appears here as a card of its own.`),
      h('div', { class: 'wait-keys', role: 'group', 'aria-label': 'Keys for the terminal' },
        WAIT_KEYS.map(([label, bytes]) => h('button', { type: 'button', class: 'key', 'aria-label': KEY_SAYS[label] || label, onclick: () => this.key1(bytes) }, label)),
        h('button', { type: 'button', class: 'primary', onclick: () => setFace(this.st, p, 'terminal') }, 'Open terminal')))));
    if (switching) cards.push(this.node(cache, used, 'switch', JSON.stringify(switching), () => h('div', { class: 'chat-card wait model-ask' },
      h('b', {}, `${p.agent_name || 'The agent'} asks: switch model to ${String(switching.name || '')}?`),
      h('div', { class: 'muted small' }, 'It says the next reply will be slower and use more tokens: the whole conversation is read again by the new model. Until it is answered, nothing you send is typed into the pane.'),
      h('div', { class: 'wait-keys', role: 'group', 'aria-label': 'Answer' },
        // Enter takes the choice its marker is on, so "Yes" is offered
        // only while the marker is on it.
        switching.on_yes ? h('button', { type: 'button', class: 'primary model-yes', onclick: () => this.key1('\r') }, 'Yes, switch') : null,
        h('button', { type: 'button', class: 'model-no', onclick: () => this.key1('\x1b') }, 'No, go back'),
        h('button', { type: 'button', onclick: () => setFace(this.st, p, 'terminal') }, 'Open terminal')),
      switching.on_yes ? null : h('div', { class: 'muted small' }, 'Its marker is on "No": to switch, choose Yes in the terminal.'))));
    // Held: stopped and staying stopped, or waiting for you after a restart.
    if (L.held && !exited) cards.push(this.node(cache, used, 'held', JSON.stringify(L.held), () => h('div', { class: 'chat-card wait' },
      h('b', {}, heldWords(L.held)),
      h('div', { class: 'muted small' }, 'It takes no mail from other agents until you release it. Sending it a message releases it too.'),
      h('button', { type: 'button', class: 'primary', title: RELEASE_SAYS, onclick: () => env.rpc(this.st, 'pane.release', { pane: p.id }).catch(() => {}) }, 'Release'))));
    if (exited) cards.push(this.node(cache, used, 'ended', '', () => quiet('This pane has ended. Its conversation is still here to read.')));
    sync(this.cards, cards);
    for (const key of [...cache.keys()]) if (!used.has(key)) cache.delete(key);
    this.composer.hidden = !!this.readOnlyView || !!exited || this.available !== true;
    // The keys are shown when the owner asks for them. (A pane that waits
    // in its terminal has a card with keys of its own.)
    this.keysEl.hidden = !this.keysOpen;
    this.keysBtn.setAttribute('aria-expanded', String(!!this.keysOpen));
    this.keysBtn.classList.toggle('on', !!this.keysOpen);
    const says = this.p.agent === 'shell' ? 'Type or paste a command' : this.mic.can() ? 'Message or hold to talk' : 'Message';
    if (this.box.placeholder !== says) this.box.placeholder = says;
    this.working = working;
    this.sendState();
    this.modelState();
    // Until when each held card waits here, by the station's clock.
    this.waits = held.map(q => ({ el: cache.get('held:' + q.id)?.el.querySelector('.ask-wait'), until: q.until_ms }));
    this.tick();
    // What the dock holds may have changed the log's room.
    this.resized();
  }

  // ---- a question or a plan the station holds for the owner ----

  heldFor(id) {
    const qs = this.live?.questions;
    return (Array.isArray(qs) && qs.find(q => q && q.item === id && typeof q.id === 'string')) || null;
  }

  // What the owner has picked so far: kept while the card is redrawn.
  askState(q) {
    let s = this.asking.get(q.id);
    if (!s) {
      const n = Array.isArray(q.questions) ? q.questions.length : 0;
      s = { step: 0, picks: Array.from({ length: n }, () => new Set()), other: Array(n).fill(''), otherOpen: Array(n).fill(false), note: '', rev: 0, busy: false };
      this.asking.set(q.id, s);
    }
    return s;
  }

  // `question.answer`: the owner's only, at the pane's station. The card
  // stays, saying it was sent, until the station says the question is gone.
  answerHeld(q, s, params, said) {
    if (s.busy) return;
    s.busy = true; s.rev += 1;
    this.drawDock();
    env.rpc(this.st, 'question.answer', { id: q.id, ...params })
      .then((r) => toast(r && r.delivered === false ? said + '. The agent is finding its way back after a restart: it is given your answer when it is back.' : said))
      .catch(() => { s.busy = false; s.rev += 1; this.drawDock(); });
  }

  // The foot of a held card: how long it waits here, and the way out.
  heldFoot(q, s) {
    const toTerminal = () => {
      if (s.busy) return;
      s.busy = true; s.rev += 1;
      this.drawDock();
      env.rpc(this.st, 'question.answer', { id: q.id, release: true })
        .then(() => { toast('It is in the terminal now'); setFace(this.st, this.p, 'terminal'); })
        .catch(() => { s.busy = false; s.rev += 1; this.drawDock(); });
    };
    return [
      q.attached === false ? h('div', { class: 'muted small' }, 'The agent is finding its way back after a restart. Your answer is kept for it.') : null,
      h('div', { class: 'ask-foot' },
        h('span', { class: 'muted small ask-wait', role: 'note' }),
        h('button', { type: 'button', class: 'mini ask-terminal', disabled: s.busy, title: 'Let it go: the agent then shows its own prompt in the terminal, at once. Nothing is answered for you.', onclick: toTerminal }, 'Answer in the terminal instead')),
    ];
  }

  // A question, or several asked together (one step each): every option a
  // large button with what it means; several may be ticked where the agent
  // allows it; "Other…" is a field for an answer of the owner's own. An
  // answer is sent as the places of the options picked, never their text.
  questionEl(q, s) {
    const qs = Array.isArray(q.questions) ? q.questions : [], many = qs.length > 1;
    const n = Math.max(0, Math.min(s.step, qs.length - 1)), cur = qs[n] || {}, last = n >= qs.length - 1;
    const opts = Array.isArray(cur.options) ? cur.options : [];
    const has = (i) => s.picks[i].size > 0 || s.other[i].trim() !== '';
    const send = () => this.answerHeld(q, s, { answers: qs.map((_, i) => ({ picked: [...s.picks[i]].sort((a, b) => a - b), other: s.other[i].trim() || undefined })) }, many ? 'Answers sent' : 'Answer sent');
    const redraw = (then) => { s.rev += 1; this.drawDock(); if (then) then(); };
    const pick = (i) => {
      const set = s.picks[n];
      if (cur.multi) { set.has(i) ? set.delete(i) : set.add(i); return redraw(); }
      set.clear(); set.add(i);
      s.other[n] = ''; s.otherOpen[n] = false;
      // One question with one choice: the tap is the answer. With several
      // questions it leads to the next, and the last step sends them all.
      if (!many) return send();
      if (!last) s.step = n + 1;
      redraw();
    };
    let submit = null;
    const ready = () => (many && !last ? has(n) : qs.every((_, i) => has(i)));
    const other = h('input', { class: 'ask-other', placeholder: 'Your own answer', 'aria-label': 'Your own answer', maxLength: 4000, disabled: s.busy, enterkeyhint: 'send', dataset: { keep: `ask:${q.id}:${n}` } });
    other.value = s.other[n];
    const list = h('div', { class: 'ask-opts', role: cur.multi ? 'group' : 'radiogroup', 'aria-label': String(cur.question || 'Choices') },
      opts.map((o, i) => h('button', { type: 'button', class: 'ask-opt' + (s.picks[n].has(i) ? ' on' : ''), role: cur.multi ? 'checkbox' : 'radio', 'aria-checked': String(s.picks[n].has(i)), disabled: s.busy, onclick: () => pick(i) },
        h('span', { class: 'ask-mark' + (cur.multi ? ' box' : ''), 'aria-hidden': 'true' }, s.picks[n].has(i) ? '✓' : ''),
        h('span', { class: 'ask-label' }, h('b', {}, String(o.label || '')), o.description ? h('span', { class: 'muted' }, String(o.description)) : null))),
      h('button', { type: 'button', class: 'ask-opt other' + (s.otherOpen[n] ? ' on' : ''), 'aria-expanded': String(!!s.otherOpen[n]), disabled: s.busy,
        onclick: () => { s.otherOpen[n] = !s.otherOpen[n]; if (!s.otherOpen[n]) s.other[n] = ''; redraw(() => { if (s.otherOpen[n]) this.cards.querySelector('.ask-other')?.focus(); }); } },
        h('span', { class: 'ask-mark' + (cur.multi ? ' box' : ''), 'aria-hidden': 'true' }, s.otherOpen[n] && cur.multi ? '✓' : ''), h('span', { class: 'ask-label' }, h('b', {}, 'Other…'))),
      s.otherOpen[n] ? other : null);
    other.addEventListener('input', () => {
      s.other[n] = other.value;
      // Where one answer is taken, an answer of the owner's own is that one.
      if (!cur.multi && other.value.trim()) {
        s.picks[n].clear();
        for (const b of list.querySelectorAll('.ask-opt.on:not(.other)')) { b.classList.remove('on'); b.setAttribute('aria-checked', 'false'); b.firstChild.textContent = ''; }
      }
      if (submit) submit.disabled = s.busy || !ready();
    });
    other.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); if (submit && !submit.disabled) submit.click(); } });
    if (many || cur.multi || s.otherOpen[n]) {
      submit = h('button', { type: 'button', class: 'primary ask-send', disabled: s.busy || !ready(), onclick: () => { if (many && !last) { s.step = n + 1; redraw(); } else send(); } },
        s.busy ? 'Sent…' : many ? (last ? 'Send answers' : 'Next') : 'Send answer');
    }
    return h('div', { class: 'chat-card ask held', dataset: { held: q.id } },
      h('div', { class: 'ask-head' },
        cur.header ? h('span', { class: 'chip' }, String(cur.header)) : null,
        h('span', { class: 'muted small' }, many ? `The agent asks · question ${n + 1} of ${qs.length}` : 'The agent asks'),
        cur.multi ? h('span', { class: 'muted small' }, ' · choose any') : null),
      h('b', { class: 'ask-q' }, String(cur.question || '')),
      list,
      h('div', { class: 'row ask-nav' },
        many && n > 0 ? h('button', { type: 'button', disabled: s.busy, onclick: () => { s.step = n - 1; redraw(); } }, 'Back') : null,
        h('button', { type: 'button', class: 'ask-cancel', disabled: s.busy, title: 'The agent is told you did not answer, and goes on or stops as it judges.', onclick: () => this.cancelQuestion(q) }, 'Cancel'),
        h('span', { class: 'grow' }), submit),
      h('div', { class: 'muted small ask-cancel-says' }, 'Cancel: the agent is told you did not answer.'),
      s.busy && !submit ? h('div', { class: 'muted small' }, 'Sent…') : null,
      this.heldFoot(q, s));
  }

  // A plan: drawn like a reply (md.js: text, never HTML), then Approve, or
  // Keep planning with a note for the agent.
  planEl(q, s) {
    const note = h('input', { class: 'ask-note', placeholder: 'What to change (optional, with Keep planning)', 'aria-label': 'A note for the agent, sent with Keep planning', maxLength: 4000, disabled: s.busy, dataset: { keep: `ask:${q.id}:note` } });
    note.value = s.note;
    note.addEventListener('input', () => { s.note = note.value; });
    const item = typeof q.item === 'string' ? this.byId.get(q.item) : null;
    const text = typeof q.text === 'string' && q.text ? q.text : String(item?.text || '');
    return h('div', { class: 'chat-card ask held plan', dataset: { held: q.id } },
      h('div', { class: 'ask-head' }, h('span', { class: 'muted small' }, 'The agent proposes a plan and waits for your answer')),
      h('div', { class: 'ask-plan' + (s.tall ? ' tall' : ''), tabIndex: 0, role: 'document', 'aria-label': 'The plan' }, renderMarkdown(text || '(the plan is empty)', { openLink, copy: (t) => copyText(t) })),
      h('button', { type: 'button', class: 'mini ask-tall', 'aria-pressed': String(!!s.tall), onclick: () => { s.tall = !s.tall; s.rev += 1; this.drawDock(); } }, s.tall ? 'Show less of the plan' : 'Show the whole plan'),
      q.more ? h('div', { class: 'muted small' }, 'The plan is longer than is shown here: the rest is in the terminal.') : null,
      note,
      h('div', { class: 'row ask-nav' },
        h('button', { type: 'button', class: 'primary ask-approve', disabled: s.busy, onclick: () => this.answerHeld(q, s, { approve: true }, 'Plan approved') }, s.busy ? 'Sent…' : 'Approve'),
        h('button', { type: 'button', class: 'ask-keep', disabled: s.busy, onclick: () => this.answerHeld(q, s, { approve: false, text: s.note.trim() || undefined }, 'Sent back: it keeps planning') }, 'Keep planning')),
      this.heldFoot(q, s));
  }

  // A list the pane's program draws to choose from. A tap is `pane.pick`:
  // the station takes the program's marker to that row with the arrow
  // keys, reads the screen again, and confirms only when the marker is on
  // the row with the same words. What is drawn is text from a screen.
  // The window for what a pane's program shows on its own screen: a
  // sheet on a phone, a dialog on a computer, the same for every agent.
  // It opens by itself, follows the program's screen at every look, and
  // goes when the program's own goes. Closed by the owner, it stays
  // closed for that list (the line above the message box opens it again).
  promptWindow(P) {
    const sig = P ? `${P.kind}|${P.since_ms}` : '';
    if (!P || !this.body.isConnected || this.listShut === sig) {
      if (this.listBox) { const b = this.listBox; this.listBox = null; b.quiet = true; b.close(); }
      if (!P) { this.listShut = null; this.picking = null; this.pickSaid = ''; }
      return;
    }
    if (!this.listBox) {
      const box = dialog(String(P.name || 'In its terminal'), () => h('div', { class: 'list-window' }), { onClose: () => { if (!box.quiet) this.listShut = this.listSig; this.listBox = null; } });
      box.body.parentNode.classList.add('sheet', 'chat-sheet', 'list-sheet');
      box.body.parentNode.prepend(h('div', { class: 'sheet-grab', 'aria-hidden': 'true' }));
      // On a computer the keys work in the window as in the terminal:
      // they are sent to the program, and the window follows its marker.
      box.body.parentNode.addEventListener('keydown', (e) => {
        if (e.target.matches('input') || e.metaKey || e.ctrlKey || e.altKey) return;
        const map = { ArrowUp: '\x1b[A', ArrowDown: '\x1b[B', ArrowLeft: '\x1b[D', ArrowRight: '\x1b[C', Home: '\x1b[H', End: '\x1b[F', Enter: '\r', Tab: '\t', ' ': ' ' };
        const bytes = map[e.key] || (/^[0-9a-zA-Z]$/.test(e.key) && e.target === box.body.parentNode ? e.key : '');
        if (!bytes) return;
        e.preventDefault(); e.stopPropagation();
        this.key1(bytes);
      });
      box.body.parentNode.tabIndex = -1;
      this.listBox = box;
      this.listDrawn = null; // A new dialog needs its own first draw, even for the same prompt.
    }
    this.listSig = sig;
    const body = this.listBox.body, top = body.scrollTop;
    const state = JSON.stringify([P.picker, P.kind, P.session_key, this.pickMode, this.pickSaid, this.picking]);
    if (state === this.listDrawn && body.firstChild) return;
    this.listDrawn = state;
    const had = document.activeElement?.classList?.contains('list-filter') ? document.activeElement.value : null;
    body.replaceChildren(P.kind === 'picker' && !this.pickSaid ? this.listEl(P) : this.screenEl(P));
    body.scrollTop = top;
    this.listBox.body.parentNode.querySelector('h2').textContent = String(P.picker.tabs?.length ? P.picker.tabs[0] : P.name || 'In its terminal');
    if (had !== null) { const f = body.querySelector('.list-filter'); if (f) { f.value = had; f.focus(); } }
    // More of a long list is brought by scrolling to its end: the
    // program's own list is scrolled underneath.
    body.onscroll = () => {
      if (!P.picker.more_below || body.scrollHeight - body.scrollTop - body.clientHeight > 40 || performance.now() < (this.listMoreAt || 0)) return;
      this.listMoreAt = performance.now() + 700;
      this.key1('\x1b[B'.repeat(4));
    };
  }

  // What the program shows, as it shows it, with the keys: for a screen
  // that grants something (trust, a permission, a sign-in), one with
  // nothing marked, and a list whose tap could not be carried out. The
  // owner decides with the whole of it in view.
  screenEl(P) {
    const k = P.picker, name = this.p.agent_name || 'The program';
    const rows = h('pre', { class: 'chat-peek list-screen', tabIndex: 0, 'aria-label': 'Its terminal now' }, 'Reading its terminal…');
    const read = () => env.api.on(this.st, 'pane.text', { pane: this.p.id }).then((r) => {
      const lines = r.lines.map(l => String(l).replace(/\s+$/, ''));
      while (lines.length && !lines[lines.length - 1]) lines.pop();
      rows.textContent = lines.slice(-24).join('\n');
    }).catch((e) => { rows.textContent = 'Its terminal could not be read: ' + e.message; });
    read();
    const timer = setInterval(() => (rows.isConnected ? read() : clearInterval(timer)), 1000);
    const why = this.pickSaid ? this.pickSaid + ' Its screen is below: finish there with the keys.'
      : this.grantable(P) ? `${name} asks for something only you should grant. This is its screen as it is, with its own keys; its choices are also on the card in Chat, and nothing is chosen for you.`
      : k.class === 'grants' ? `${name} asks for something only you should grant. It is shown as it is, and answered with its own keys: nothing here chooses for you.`
        : `${name} is showing this in its terminal, and it is not its ordinary wait for a message. Nothing on it can be read as rows to tap, so it is shown as it is, with its keys.`;
    return h('div', { class: 'list-window screen' },
      h('p', { class: this.pickSaid ? 'warn-text list-said' : 'muted small', role: this.pickSaid ? 'alert' : 'note' }, why),
      rows,
      h('div', { class: 'wait-keys', role: 'group', 'aria-label': 'Keys for the terminal' },
        WAIT_KEYS.map(([label, bytes]) => h('button', { type: 'button', class: 'key', 'aria-label': KEY_SAYS[label] || label, onclick: () => this.key1(bytes) }, label))),
      // Typed through to the program as keys, never as a message.
      (() => { const f = h('input', { class: 'ask-other list-type', placeholder: 'Type into it, then Enter here', 'aria-label': 'Type into its terminal', autocapitalize: 'off', autocorrect: 'off', spellcheck: false, enterkeyhint: 'go' });
        f.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); e.stopPropagation(); const v = f.value.replace(/[\x00-\x1f\x7f]/g, ''); f.value = ''; if (v) this.key1(v); } });
        return f; })(),
      h('div', { class: 'row sheet-foot' },
        this.pickSaid && !this.grantable(P) ? h('button', { type: 'button', class: 'list-again', onclick: () => { this.pickSaid = ''; this.drawDock(); } }, 'Show the list again') : null,
        // A wrong guess is one tap: this exact screen is not said again.
        this.pickSaid || k.class === 'grants' ? null : h('button', { type: 'button', class: 'list-hide', title: 'This screen is not asking anything: do not show it again while it is exactly this.', onclick: () => env.rpc(this.st, 'pane.pick', { pane: this.p.id, hide: true }).catch(() => {}) }, 'Not a prompt: hide'),
        h('button', { type: 'button', class: 'primary', onclick: () => setFace(this.st, this.p, 'terminal') }, 'Open terminal')));
  }

  // A screen that grants something whose structure the station read
  // whole (one column of choices, exactly one of them marked), on a
  // station that says its `pane.pick` chooses from one (`grant_pick`): on
  // a station from before the tap would be refused, so no button is
  // drawn and the screen is shown with its keys, as before. Anything
  // else that grants (nothing marked, as `/permissions`; a structure not
  // read whole) has no choices to tap.
  grantable(P) {
    const k = P && P.kind === 'screen' ? P.picker : null;
    return !!k && k.class === 'grants' && k.exact === true && !k.multi && Array.isArray(k.choices) && k.choices.length > 0
      && k.choices.every(c => c && typeof c.text === 'string' && c.text) && k.choices.filter(c => c.marked).length === 1
      && env.hasCap(this.st, 'grant_pick');
  }

  // The card for it. The question in full; the program's own rows as
  // they are, so that what is asked for is in sight and never only the
  // choices; each choice a button with its number and its whole words.
  // A tap is `pane.pick` for that row and no other: the station moves
  // the program's marker there and confirms only on the same words of
  // the same question. Nothing is chosen by default, and nothing here
  // remembers an answer. All of it is text from a screen.
  grantEl(P) {
    const k = P.picker, name = this.p.agent_name || 'The program', busy = !!this.picking;
    const join = (...parts) => parts.map(x => String(x || '').trim()).filter(Boolean).join(' ');
    const question = join(k.title, k.about) || 'It asks for something';
    const rows = h('pre', { class: 'chat-peek grant-rows', tabIndex: 0, 'aria-label': `${name}'s terminal now` }, this.grantRows || 'Reading its terminal…');
    let placed = false;
    // The rows over its choices are what it asks leave for: they are
    // brought into view, and the rest is there to scroll to.
    const place = (lines) => {
      const at = lines.map(l => l.trim()).lastIndexOf(String(k.title || '').trim());
      const one = rows.scrollHeight / Math.max(1, lines.length);
      rows.scrollTop = at < 0 ? rows.scrollHeight : Math.max(0, Math.round((at + (k.about ? 2 : 1)) * one - rows.clientHeight + 4));
    };
    const read = () => env.api.on(this.st, 'pane.text', { pane: this.p.id }).then((r) => {
      const lines = r.lines.map(l => String(l).replace(/\s+$/, ''));
      while (lines.length && !lines[lines.length - 1]) lines.pop();
      const last = lines.slice(-24), text = last.join('\n');
      this.grantRows = text;
      if (rows.textContent !== text) rows.textContent = text;
      if (!placed && rows.isConnected) { placed = true; place(last); }
    }).catch((e) => { rows.textContent = 'Its terminal could not be read: ' + e.message; });
    read();
    const timer = setInterval(() => (rows.isConnected ? read() : clearInterval(timer)), 1000);
    const pick = (c) => {
      if (this.picking) return;
      this.picking = c.text; this.pickSaid = '';
      this.drawDock();
      // The question as it was shown goes with the tap: the station
      // chooses nothing when its screen is another question by then.
      env.api.on(this.st, 'pane.pick', { pane: this.p.id, text: c.text, detail: String(c.detail || ''), title: String(k.title || ''), about: String(k.about || '') }).then((r) => {
        this.picking = null;
        if (r && r.picked) toast(`Chose: ${join(c.text, c.detail)}`);
        else this.pickSaid = `Not chosen: ${r?.why || 'its screen changed'}.`;
        this.drawDock();
      }).catch((e) => { this.picking = null; this.pickSaid = `Not chosen: ${e.message}.`; this.drawDock(); });
    };
    return h('div', { class: 'chat-card ask grant-card' },
      h('div', { class: 'ask-head' }, h('span', { class: 'muted small' }, `${name} asks, in its terminal. It grants something: read what it shows, then tap your answer.`)),
      h('b', { class: 'ask-q grant-q' }, question),
      rows,
      this.pickSaid ? h('div', { class: 'warn-text grant-said', role: 'alert' }, `${this.pickSaid} Nothing was confirmed. Its screen is above: tap again, or answer with its keys.`) : null,
      h('div', { class: 'ask-opts grant-opts', role: 'group', 'aria-label': question },
        k.choices.map(c => h('button', { type: 'button', class: 'ask-opt grant-opt' + (c.marked ? ' on' : '') + (this.picking === c.text ? ' busy' : ''), disabled: busy, dataset: { text: String(c.text), marked: String(!!c.marked) }, onclick: () => pick(c) },
          h('span', { class: 'ask-mark grant-mark', 'aria-hidden': 'true' }, c.marked ? '❯' : ''),
          h('span', { class: 'ask-label' }, h('b', {}, (typeof c.number === 'number' ? c.number + '. ' : '') + join(c.text, c.detail)),
            this.picking === c.text ? h('span', { class: 'muted' }, 'choosing…') : c.marked ? h('span', { class: 'muted' }, `${name}'s marker is here. Chosen only if you tap it.`) : null)))),
      (Array.isArray(k.footer) ? k.footer : []).map(f => h('div', { class: 'muted small' }, String(f))),
      h('div', { class: 'row grant-foot' },
        h('button', { type: 'button', class: 'grant-cancel', disabled: busy, onclick: () => this.key1('\x1b') }, 'Cancel (Esc)'),
        h('button', { type: 'button', class: 'grant-keys', title: 'Its screen as it is, with its own keys', onclick: () => { this.listShut = null; this.drawDock(); } }, 'Its keys'),
        h('button', { type: 'button', class: 'grant-term', onclick: () => setFace(this.st, this.p, 'terminal') }, 'Open terminal')),
      h('div', { class: 'muted small grant-hint' }, `${name}'s own keys: ${String(k.hint || '')}`));
  }

  // A list the pane's program draws to choose from. A tap is `pane.pick`:
  // the station takes the program's marker to that row with the arrow
  // keys, reads the screen again, and confirms only when the marker is on
  // the row with the same words. What is drawn is text from a screen.
  listEl(P) {
    const k = P.picker, name = this.p.agent_name || 'The program', busy = !!this.picking;
    const pick = (c, key) => {
      if (this.picking) return;
      this.picking = c.text;
      this.drawDock();
      env.api.on(this.st, 'pane.pick', { pane: this.p.id, text: c.text, key }).then((r) => {
        this.picking = null;
        if (r && r.picked) toast(key === 'space' ? `Ticked ${c.text}` : `Chose ${c.text}`);
        else this.pickSaid = `Not chosen: ${r?.why || 'the list changed'}.`;
        this.drawDock();
      }).catch((e) => { this.picking = null; this.pickSaid = `Not chosen: ${e.message}`; this.drawDock(); });
    };
    const marked = k.choices.find(c => c.marked);
    const field = h('input', { class: 'ask-other list-filter', placeholder: k.free_text || 'Type to filter', 'aria-label': 'Type into its filter', autocapitalize: 'off', autocorrect: 'off', spellcheck: false, enterkeyhint: 'search' });
    // Typed through to the program as keys, a letter at a time (never as
    // a message); the list follows as the program draws it again.
    let typed = '';
    field.addEventListener('input', () => {
      const v = field.value.replace(/[\x00-\x1f\x7f]/g, '');
      let same = 0;
      while (same < typed.length && same < v.length && typed[same] === v[same]) same += 1;
      const bytes = '\x7f'.repeat(typed.length - same) + v.slice(same);
      typed = v;
      if (bytes) this.key1(bytes);
    });
    // A second column that is a setting's value stands at the right.
    const value = (c) => c.detail && c.detail.length <= 24 && !/[.!?]$/.test(c.detail) && k.choices.filter(x => x.detail && x.detail.length <= 24).length * 2 >= k.choices.length;
    // (Its effort, where its rows or its key names say ←/→ adjusts it.)
    const effort = (Array.isArray(k.footer) ? k.footer : []).find(f => f.includes('←/→')) || (/←\/→ Effort/.test(String(k.hint || '')) ? 'Effort' : undefined);
    return h('div', { class: 'list-window' },
      k.tabs?.length ? h('div', { class: 'chat-switch list-tabs', role: 'tablist', 'aria-label': `${name}'s tabs` }, k.tabs.map((t, i) => h('span', { class: 'list-tab' + (i === 0 ? ' on' : ''), role: 'tab' }, t))) : null,
      k.about ? h('p', { class: 'muted small' }, String(k.about)) : null,
      k.free_text !== null && k.free_text !== undefined ? field : null,
      k.more_above ? h('button', { type: 'button', class: 'mini list-more', onclick: () => this.key1('\x1b[A'.repeat(4)) }, '↑ earlier rows') : null,
      h('div', { class: 'list-rows', role: 'listbox', 'aria-label': String(k.title || 'Choices') },
        k.choices.map(c => h('button', { type: 'button', class: 'list-opt' + (c.marked ? ' on' : '') + (this.picking === c.text ? ' busy' : ''), role: 'option', 'aria-selected': String(!!c.marked), disabled: busy, dataset: { text: String(c.text) },
          onclick: () => pick(c, k.multi ? 'space' : P.session_key && this.pickMode !== 'default' ? 'session' : 'enter') },
          k.multi ? h('span', { class: 'ask-mark box', 'aria-hidden': 'true' }, c.checked ? '✓' : '') : null,
          h('span', { class: 'list-name' }, h('b', {}, (typeof c.number === 'number' ? c.number + '. ' : '') + String(c.text)),
            this.picking === c.text ? h('span', { class: 'muted' }, 'choosing…') : c.detail && !value(c) ? h('span', { class: 'muted' }, String(c.detail)) : null),
          value(c) ? h('span', { class: 'list-value' + (c.detail === 'on' ? ' is-on' : c.detail === 'off' ? ' is-off' : '') }, String(c.detail)) : null,
          c.current ? h('span', { class: 'model-tick', title: 'In use now', 'aria-label': 'in use now' }, '✓') : null,
          c.submenu ? h('span', { class: 'chev', 'aria-hidden': 'true' }, '›') : null))),
      k.more_below ? h('button', { type: 'button', class: 'mini list-more', onclick: () => this.key1('\x1b[B'.repeat(4)) }, '↓ more rows') : null,
      effort ? h('div', { class: 'list-effort' }, h('button', { type: 'button', class: 'key', 'aria-label': 'Less', onclick: () => this.key1('\x1b[D') }, '◀'), h('span', {}, effort.replace(/\s*←\/→ to adjust/, '')), h('button', { type: 'button', class: 'key', 'aria-label': 'More', onclick: () => this.key1('\x1b[C') }, '▶')) : null,
      (Array.isArray(k.footer) ? k.footer : []).filter(f => f !== effort).map(f => h('p', { class: 'muted small' }, String(f))),
      // What the program's own key names offer, where the adapter knows
      // them, for the row its marker is on.
      h('div', { class: 'row sheet-foot list-foot' },
        P.session_key && marked ? h('button', { type: 'button', class: 'primary list-session', disabled: busy, onclick: () => pick(marked, 'session') }, 'This session only') : null,
        P.session_key && marked ? h('button', { type: 'button', class: 'list-default', disabled: busy, onclick: () => pick(marked, 'enter') }, 'Set as default') : null,
        k.multi ? h('button', { type: 'button', class: 'primary list-done', disabled: busy, onclick: () => this.key1('\r') }, 'Done') : null,
        h('button', { type: 'button', class: 'list-cancel', disabled: busy, onclick: () => this.key1('\x1b') }, 'Back or cancel (Esc)')),
      P.session_key ? h('p', { class: 'muted small' }, `A tap on a row chooses it for this session only. "Set as default" is ${name}'s Enter: it keeps the marked row as the default for new sessions.`) : null,
      h('p', { class: 'muted small list-hint' }, `${name}'s own keys: ${String(k.hint || '')}`));
  }

  // ---- pictures and videos an agent made ----

  // The bytes of a picture or a video the agent's reply named, from the
  // station that holds it: asked for by the station's own id for it, in
  // pieces, and kept for the page's life. `said(done, of)`: how far.
  madeBlob(m, said) {
    const key = `${this.key}/made/${m.id}`;
    if (!pictures.has(key)) {
      pictures.set(key, (async () => {
        const parts = [];
        let offset = 0, got = 0;
        while (offset !== null && offset !== undefined) {
          const r = await env.api.on(this.st, 'pane.media.get', { pane: this.p.id, id: m.id, offset });
          const piece = Uint8Array.from(atob(r.data_b64 || ''), c => c.charCodeAt(0));
          parts.push(piece);
          got += piece.length;
          if (said) said(got, r.size || m.size);
          offset = r.next;
        }
        const ext = ((/\.([a-z0-9]+)$/i.exec(m.name || '') || [])[1] || '').toLowerCase();
        const type = m.kind === 'video' ? (ext === 'webm' ? 'video/webm' : ext === 'mov' ? 'video/quicktime' : 'video/mp4') : 'image/' + ({ jpg: 'jpeg' }[ext] || ext || 'png');
        return URL.createObjectURL(new Blob(parts, { type }));
      })().catch((e) => { pictures.delete(key); throw e; }));
    }
    return pictures.get(key);
  }

  // What the agent made, under what it said: pictures as the apps lay
  // them out (one large with its shape kept, several as a grid), fetched
  // when they come near; a video as a tile that loads and plays on a tap.
  // Names are text; what is drawn is bytes the station gave for an id of
  // its own, never an address or a path from the agent's words.
  madeEl(it) {
    const all = Array.isArray(it.media) ? it.media.filter(m => m && typeof m.id === 'string' && (m.kind === 'image' || m.kind === 'video')) : [];
    if (!all.length) return null;
    const gone = (el, m) => { el.replaceChildren(h('span', { class: 'made-gone' }, `${m.name}: not on ${this.st} any more`)); el.classList.add('gone'); el.disabled = true; };
    const one = all.filter(m => m.kind === 'image').length === 1;
    return h('div', { class: 'chat-made' + (one ? '' : ' many'), dataset: { made: String(all.length) } }, all.map((m) => {
      const name = String(m.name || 'file'), size = fileSize(Number(m.size) || 0);
      if (m.kind === 'video') {
        const tile = h('button', { type: 'button', class: 'made-video', title: `${name} · ${size}`, 'aria-label': `Video ${name}, ${size}: load and play`, dataset: { made: m.id } },
          h('span', { class: 'made-play', 'aria-hidden': 'true' }, '▶'), h('span', { class: 'att-what' }, h('b', {}, name), h('span', { class: 'muted made-says' }, `Video · ${size} · tap to load`)));
        tile.onclick = () => {
          if (tile.dataset.loading) return;
          tile.dataset.loading = '1';
          // (Drawn again, as an item is when the station says more of
          // it, a video that was opened is still open.)
          (this.madeOpen ||= new Set()).add(m.id);
          const says = tile.querySelector('.made-says');
          this.madeBlob(m, (got, of) => { says.textContent = `Loading… ${Math.round((got / Math.max(of, 1)) * 100)}% of ${size}`; }).then((url) => {
            const v = h('video', { class: 'made-player', controls: true, playsInline: true, preload: 'auto', title: name });
            v.setAttribute('playsinline', '');
            v.src = url;
            const wrap = h('div', { class: 'made-playing', dataset: { made: m.id } }, v, this.madeActs(m, url));
            tile.replaceWith(wrap);
          }).catch(() => gone(tile, m));
        };
        if (this.madeOpen?.has(m.id)) tile.onclick();
        return tile;
      }
      const img = h('img', { class: 'att-thumb', alt: name });
      const btn = h('button', { type: 'button', class: 'att-pic made-pic', title: `${name} · ${size}`, 'aria-label': `Picture ${name}, ${size}: show it large`, dataset: { made: m.id } }, img);
      // (Its shape is known before its bytes, where the file says it.)
      if (one && m.w > 0 && m.h > 0) btn.style.aspectRatio = `${m.w} / ${m.h}`;
      else if (one) img.addEventListener('load', () => { if (img.naturalWidth && img.naturalHeight) btn.style.aspectRatio = `${img.naturalWidth} / ${img.naturalHeight}`; });
      let url = null;
      const load = () => { if (btn.dataset.asked) return; btn.dataset.asked = '1'; this.madeBlob(m).then((u) => { url = u; img.src = u; }).catch(() => gone(btn, m)); };
      btn.onclick = () => { if (url) this.madeView(m, url); };
      // Fetched when it comes near what is in sight.
      if (typeof IntersectionObserver === 'function') {
        const io = new IntersectionObserver((seen) => { if (seen.some(e => e.isIntersecting)) { io.disconnect(); load(); } }, { root: this.log, rootMargin: '600px' });
        io.observe(btn);
        // (A log drawn before it is on the page is not watched: asked for soon.)
        setTimeout(() => { if (btn.isConnected) load(); }, 1500);
      } else load();
      return btn;
    }), it.media_more ? h('div', { class: 'muted small' }, `and ${plural(Number(it.media_more) || 0, 'more file')} named in this reply`) : null);
  }

  // What can be done with one: keep it, copy where it is, or send it back
  // with the next message ("now make it night-time").
  madeActs(m, url) {
    const name = String(m.name || 'file');
    const save = async () => {
      // A phone's share sheet where it takes a file; else a download.
      try {
        const file = new File([await (await fetch(url)).blob()], name);
        if (navigator.canShare && navigator.canShare({ files: [file] })) { await navigator.share({ files: [file] }); return; }
      } catch (e) { if (e && e.name === 'AbortError') return; }
      const a = h('a', { href: url, download: name, class: 'copy-buffer' });
      document.getElementById('overlays').append(a);
      a.click();
      a.remove();
    };
    return h('div', { class: 'row made-acts' },
      h('button', { type: 'button', class: 'made-save', onclick: save }, 'Save'),
      typeof m.path === 'string' && m.path ? h('button', { type: 'button', class: 'made-path', onclick: () => copyText(m.path, 'Copied where it is') }, 'Copy path') : null,
      h('button', { type: 'button', class: 'primary made-attach', title: 'It goes with your next message to this agent, from the station: nothing is sent up again.', onclick: () => this.attachMade(m, url) }, 'Attach to my next message'));
  }

  // A picture, large: a tap makes it larger still, to look closely.
  madeView(m, url) {
    const big = h('img', { class: 'att-large made-large', alt: String(m.name || ''), src: url, title: 'Tap to look closer' });
    big.onclick = () => big.classList.toggle('close');
    const box = dialog(String(m.name || 'Picture'), (close) => h('div', { class: 'att-view made-view' }, h('div', { class: 'made-zoom' }, big),
      h('p', { class: 'muted small' }, `${fileSize(Number(m.size) || 0)}${m.w && m.h ? ` · ${m.w} × ${m.h}` : ''} · where the agent saved it on ${this.st}`),
      this.madeActs(m, url),
      h('div', { class: 'row made-acts' }, h('button', { type: 'button', class: 'made-close', onclick: close }, 'Back to the chat'))));
    box.body.parentNode.classList.add('sheet', 'chat-sheet');
    this.madeBox = box;
  }

  // "Attach to my next message": the station makes it a file of the
  // message itself (it has it already), and it is a chip here.
  attachMade(m, url) {
    if (this.files.length >= FILES_MAX) return toast(`At most ${FILES_MAX} files go with one message.`, 'error');
    env.api.on(this.st, 'pane.media.attach', { pane: this.p.id, id: m.id }).then((f) => {
      this.files.push({ file: null, name: f.name, size: f.size, image: !!f.image, url: f.image ? url : null, keepUrl: true, state: 'done', sent: f.size, id: f.id });
      this.drawFiles();
      if (this.madeBox) { this.madeBox.close(); this.madeBox = null; }
      toast(`${f.name} goes with your next message`);
      this.box.focus();
    }).catch((e) => toast(`It could not be attached: ${e.message}`, 'error'));
  }

  // ---- a photo or a document with a message ----

  // A picture that was attached, from the station that holds it: asked for
  // by its pane and its id, in pieces, and kept for the page's life.
  picture(id) {
    const key = `${this.key}/${id}`;
    if (!pictures.has(key)) {
      pictures.set(key, (async () => {
        const parts = [];
        let offset = 0, name = '';
        while (offset !== null && offset !== undefined) {
          const r = await env.api.on(this.st, 'pane.attach.get', { pane: this.p.id, id, offset });
          parts.push(Uint8Array.from(atob(r.data_b64 || ''), c => c.charCodeAt(0)));
          name = r.name || name;
          offset = r.next;
        }
        const ext = (/\.([a-z0-9]+)$/i.exec(name) || [])[1] || 'png';
        return URL.createObjectURL(new Blob(parts, { type: 'image/' + ({ jpg: 'jpeg', heif: 'heic' }[ext.toLowerCase()] || ext.toLowerCase()) }));
      })().catch((e) => { pictures.delete(key); throw e; }));
    }
    return pictures.get(key);
  }

  // What went with a message of the owner's: pictures small, a tap shows
  // one large; documents as tiles with their name and size. Names are
  // text; a picture is drawn from bytes the station gave, never from a
  // path or an address in the message.
  attachedEl(files) {
    return h('div', { class: 'chat-attached' }, files.filter(f => f && typeof f.id === 'string').map((f) => {
      const name = String(f.name || 'file'), size = fileSize(Number(f.size) || 0);
      if (!f.image || f.size > PREVIEW_MAX) return h('div', { class: 'att-tile', title: `${name} · ${size}`, dataset: { file: f.id } }, h('span', { class: 'att-kind', 'aria-hidden': 'true' }, fileKind(name)), h('span', { class: 'att-what' }, h('b', {}, name), h('span', { class: 'muted' }, size)));
      const img = h('img', { class: 'att-thumb', alt: name, loading: 'lazy' });
      const btn = h('button', { type: 'button', class: 'att-pic', title: `${name} · ${size}`, 'aria-label': `Picture ${name}, ${size}: show it large`, dataset: { file: f.id },
        onclick: () => { const big = h('img', { class: 'att-large', alt: name }); big.src = img.src; const box = dialog(name, () => h('div', { class: 'att-view' }, big, h('p', { class: 'muted small' }, `${size} · kept on ${this.st}`))); box.body.parentNode.classList.add('sheet', 'chat-sheet'); } }, img);
      this.picture(f.id).then((url) => { img.src = url; }).catch(() => { btn.replaceChildren(h('span', { class: 'att-kind' }, fileKind(name))); btn.title = `${name}: it could not be fetched from ${this.st}`; });
      return btn;
    }));
  }

  // The files waiting to go with the message: a row of chips above what
  // is written. A picture is shown from the device's own copy.
  drawFiles() {
    const now = convs.get(this.key);
    if (now && now !== this) return now.drawFiles();
    const row = this.filesEl;
    row.hidden = !this.files.length;
    sync(row, this.files.map((a) => {
      // Keep the cancel button under the finger as each piece arrives.
      const percent = Math.min(99, Math.floor(a.sent * 100 / Math.max(1, a.size)));
      const progress = a.again ? 'Retrying…' : `${percent}%${a.rate ? ' · ' + fmtSize(a.rate) + '/s' : ''}`;
      const says = a.state === 'up' ? `Sending to ${this.st} · ${progress}` : a.state === 'failed' ? `Not sent to ${this.st}: ${a.why || 'it failed'}` : `${a.name} · ${fileSize(a.size)}`;
      if (a.el && a.sig === a.state) {
        if (a.state === 'up') {
          a.el.title = says;
          a.el.querySelector('.att-progress').textContent = progress;
          a.el.querySelector('.att-bar i').style.width = percent + '%';
          if (a.again !== a.retrying || Math.floor(percent / 10) !== a.tenth) {
            a.el.querySelector('[role=status]').textContent = says;
            a.tenth = Math.floor(percent / 10); a.retrying = a.again;
          }
        }
        return a.el;
      }
      a.sig = a.state;
      const action = a.state === 'up' ? 'Cancel upload' : 'Remove';
      a.el = h('div', { class: `att-chip ${a.state}` + (a.image && a.state === 'done' ? ' pic' : ''), title: says, dataset: { name: a.name } },
        a.image && a.url ? h('img', { class: 'att-thumb', src: a.url, alt: a.name }) : h('span', { class: 'att-kind', 'aria-hidden': 'true' }, fileKind(a.name)),
        a.image && a.state === 'done' ? null : h('span', { class: 'att-what' }, h('b', {}, a.name),
          h('span', { class: 'muted att-progress' }, a.state === 'failed' ? 'not sent' : a.state === 'up' ? progress : fmtSize(a.size))),
        a.state === 'up' ? h('span', { class: 'att-bar', 'aria-hidden': 'true' }, h('i', { style: { width: percent + '%' } })) : null,
        a.state === 'failed' ? h('button', { type: 'button', class: 'att-retry', title: says, 'aria-label': `Try ${a.name} again`, onclick: () => this.sendFile(a) }, 'Retry') : null,
        h('button', { type: 'button', class: 'att-x', 'aria-label': `${action} ${a.name}`, title: action, onclick: () => this.dropFile(a) }, '×'),
        h('span', { class: 'sr-only', role: 'status' }, says));
      return a.el;
    }));
    this.sendState();
    this.resized();
  }

  // Add files to the message: from the "+", pasted, or dropped. Each is
  // sent to the pane's station at once, in pieces, and waits there.
  addFiles(list) {
    for (const file of list) {
      if (this.files.length >= FILES_MAX) { toast(`At most ${FILES_MAX} files go with one message.`, 'error'); break; }
      if (file.size > FILE_MAX) { toast(`${file.name} is larger than 2 GiB.`, 'error'); continue; }
      const sized = file.size > 1024 * 1024 && env.hasCap(this.st, 'attach_large');
      if (!sized && file.size > PREVIEW_MAX) {
        toast(`Update ${this.st} for Chat files over 64 MB, or use Files → Upload.`, 'error');
        continue;
      }
      const name = file.name || (isImage('', file.type) ? `picture.${(file.type.split('/')[1] || 'png').replace('jpeg', 'jpg')}` : 'file');
      const a = { file, name, sized, size: file.size, image: file.size <= PREVIEW_MAX && isImage(name, file.type), url: null, state: 'up', sent: 0, id: null };
      if (a.image) { try { a.url = URL.createObjectURL(file); } catch (e) { a.url = null; } }
      this.files.push(a);
      this.sendFile(a);
    }
    this.drawFiles();
  }

  // One file to the station, a piece at a time: no single call is large,
  // so a key typed or an answer given meanwhile is not kept waiting.
  //
  // The owner's three pictures from a phone, 22 Nov 2026: "they were slow
  // and finally errored", twice. All three went up at once, in pieces of
  // 180 KB, and the first piece that failed ended its file, which then
  // began again from nothing. So:
  // - Files go one after another: three at once made every piece three
  //   times as slow on the phone's line, and held up everything else said
  //   on the connection.
  // - A piece starts small and grows only while the line carries it
  //   quickly.
  // - A piece that fails is tried again, for most of a minute, from where
  //   the station has the file (by offset or an empty piece): a
  //   connection that dropped and came back costs one piece.
  // "Retry" carries on from there too.
  sendFile(a) {
    const run = (a.run = (a.run || 0) + 1);
    a.state = 'up'; a.why = ''; a.again = false; a.rate = 0;
    if (!a.id) a.sent = 0;
    this.drawFiles();
    const turn = (upTurns.get(this.key) || Promise.resolve()).then(() => this.sendPieces(a, run));
    upTurns.set(this.key, turn);
    return turn;
  }

  async sendPieces(a, run) {
    const stale = () => a.run !== run || !this.files.includes(a);
    const chunks = uploadChunks(this.st, a.file, !a.sized);
    const put = (params) => env.api.on(this.st, 'pane.attach.put', {
      pane: this.p.id, name: a.name, id: a.id || undefined, ...params,
    }, a.sized ? { within: chunks.within } : {});
    const accept = (r) => {
      if (stale()) {
        env.api.on(this.st, 'pane.attach.remove', { pane: this.p.id, id: r.id }).catch(() => {});
        return false;
      }
      a.id = r.id;
      a.sent = r.size;
      return true;
    };
    let fails = 0, ask = !!a.id, since = performance.now(), from = a.sent;
    for (;;) {
      if (stale()) return;
      try {
        // Reserve an id before the first large piece. All data writes then
        // have an offset, even when the first or last answer was lost.
        if (a.sized && !a.id) {
          if (!accept(await put({ total: a.size, data_b64: '' }))) return;
        } else if (ask && a.id && !a.sized) {
          if (!accept(await put({ data_b64: '', last: false }))) return;
          ask = false;
        }
        const began = performance.now();
        const { data_b64, last } = await chunks.read(a.sent);
        if (stale()) return;
        const r = await put({ data_b64, last, ...(a.sized ? { offset: a.sent } : {}) });
        if (!accept(r)) return;
        if (r.whole) {
          if (a.sent !== a.size) throw Object.assign(new Error('Incomplete attachment'), { code: 'invalid' });
          break;
        }
        a.again = false; fails = 0;
        const now = performance.now();
        chunks.received(now - began);
        if (now - since >= 400 || !a.rate) {
          a.rate = Math.max(0, Math.round((a.sent - from) * 1000 / Math.max(1, now - since)));
          since = now; from = a.sent;
        }
        this.drawFiles();
      } catch (e) {
        if (stale()) return;
        const gone = !!a.id && /upload/i.test(e.message || '') && (e.code === 'not_found' || /not found/i.test(e.message));
        const never = !gone && ['invalid', 'not_found', 'denied', 'forbidden'].includes(e.code);
        if (never || ++fails > PIECE_TRIES) {
          a.state = 'failed'; a.again = false;
          a.why = /method/i.test(e.message || '') && e.code === 'not_found' ? `${this.st} runs a spandeck from before files could go with a message` : e.message;
          this.drawFiles();
          return;
        }
        if (gone) {
          // The station no longer takes pieces for it (it restarted the
          // upload's record, or the last piece did arrive and only its
          // answer was lost): what is there goes, and it begins again.
          env.api.on(this.st, 'pane.attach.remove', { pane: this.p.id, id: a.id }).catch(() => {});
          a.id = null; from = 0; a.sent = 0;
        }
        ask = true; chunks.retry(); a.again = true;
        this.drawFiles();
        await new Promise((go) => setTimeout(go, Math.min(8000, 500 * 2 ** fails)));
      }
    }
    a.state = 'done';
    this.drawFiles();
  }

  dropFile(a) {
    if (!this.files.includes(a)) return;
    this.files.splice(this.files.indexOf(a), 1);
    a.run = (a.run || 0) + 1;
    if (a.id) env.api.on(this.st, 'pane.attach.remove', { pane: this.p.id, id: a.id }).catch(() => {});
    if (a.url && !a.keepUrl) URL.revokeObjectURL(a.url);
    this.drawFiles();
  }

  approvalEl(a) {
    const reason = h('input', { placeholder: 'reason (optional)', 'aria-label': 'Reason' });
    const answer = (allow) => env.rpc(this.st, 'approval.answer', { id: a.approval, allow, reason: reason.value || undefined }).then(() => toast(allow ? 'Allowed' : 'Denied'));
    const what = a.what === 'route' ? 'It asks to reach another station' : 'It asks before it runs this';
    return h('div', { class: 'approval chat-card' },
      h('div', { class: 'approval-what' }, h('b', {}, what),
        h('button', { type: 'button', class: 'mini approval-diff', title: 'Show changes in ' + this.p.name, onclick: () => env.diffPanel(this.st, this.p) }, 'Diff'),
        h('div', { class: 'mono' }, String(a.summary || ''))),
      h('div', { class: 'row approval-answer' }, reason,
        h('button', { type: 'button', class: 'primary', onclick: () => answer(true) }, 'Allow'),
        h('button', { type: 'button', class: 'danger', onclick: () => answer(false) }, 'Deny')));
  }

  // The question the station holds for the owner here, if any.
  heldQuestion() {
    const qs = this.live?.questions;
    return (Array.isArray(qs) && qs.find(q => q && q.kind === 'question' && typeof q.id === 'string')) || null;
  }

  // "Cancel" on a question, and Esc while one is held: the agent is told
  // the owner did not answer. (The program's own dialog is not on its
  // screen while the station holds the question, so an Esc typed into the
  // pane reaches nothing.)
  cancelQuestion(q) {
    const s = this.askState(q);
    this.answerHeld(q, s, { cancel: true }, 'Cancelled: the agent is told you did not answer');
  }

  key1(bytes) {
    if (bytes === '\x1b' && this.heldQuestion()) return this.cancelQuestion(this.heldQuestion());
    env.api.on(this.st, 'pane.input', { pane: this.p.id, data: bytes }).then(() => setTimeout(() => this.peek(), 250)).catch(e => toast(e.message, 'error'));
  }

  // The elapsed time, by the station's clock (docs/conversation-api.md).
  tick() {
    const waited = performance.now() - this.liveAt;
    for (const c of this.clocks) if (c.el) c.el.textContent = ' · ' + dur(Math.max(0, c.base + waited));
    // How much longer a held question waits here: the station's deadline,
    // by the station's clock.
    const now = (this.live?.now_ms || 0) + waited;
    for (const w of this.waits) {
      if (!w.el || typeof w.until !== 'number') continue;
      const left = w.until - now;
      w.el.textContent = left > 0 ? `Waits here for ${moreTime(left)}, then moves to the terminal.` : 'Its time here is up: it moves to the terminal.';
    }
  }

  async peek() {
    this.peeked = true;
    try {
      const lines = (await env.api.on(this.st, 'pane.text', { pane: this.p.id })).lines.map(l => String(l).replace(/\s+$/, ''));
      while (lines.length && !lines[lines.length - 1]) lines.pop();
      this.peekEl.textContent = lines.slice(-8).join('\n') || '(the terminal is empty)';
      this.peekEl.scrollTop = this.peekEl.scrollHeight;
    } catch (e) { this.peekEl.textContent = 'The terminal could not be read: ' + e.message; }
  }

  // What the agent has running beside its turn, and what of it is over:
  // as the station says (`live.tasks`: from the agent's own session file,
  // its program's own records of its sub-agents, its hooks, and the panes
  // it started through spandeck). A station from before lists no row for
  // a sub-agent only its hooks report: those are rows here, with what the
  // hook said: a kind and since when.
  tasksNow() {
    const L = this.live || {}, T = L.tasks && typeof L.tasks === 'object' ? L.tasks : {};
    const rows = (a) => (Array.isArray(a) ? a.filter(t => t && typeof t.id === 'string') : []);
    const running = rows(T.running), finished = rows(T.finished);
    if (!running.some(t => t.kind === 'agent')) {
      for (const [i, s] of (Array.isArray(L.subagents) ? L.subagents : []).entries()) running.push({ id: 'hook:' + i, kind: 'agent', name: String(s.kind || ''), title: '', status: 'running', started_ms: s.since_ms, from: 'hooks' });
    }
    return { running, finished, total: Math.max(Number(T.finished_total) || 0, finished.length) };
  }

  // The sub-agents the chip counts and the drawer lists first: those at
  // work, and those of the turn now that are over (`current`: they leave
  // with the owner's next message): those at work first, then in the
  // order they were begun. A sub-agent's own sub-agents come under it.
  // Beside them: what else runs (a command left running, a
  // helper pane), and everything from before.
  subsNow() {
    const T = this.tasksNow(), run = (t) => t.status === 'running';
    const shown = [...T.running, ...T.finished].filter(t => t.kind === 'agent' && (run(t) || t.current === true));
    const ids = new Set(shown.map(t => t.id)), cur = [];
    const under = (parent, depth) => {
      const kids = shown.filter(t => (typeof t.parent === 'string' && ids.has(t.parent) ? t.parent : null) === parent)
        .sort((a, b) => (run(b) - run(a)) || ((a.started_ms || 0) - (b.started_ms || 0)) || (idOrder(a.id)[0] - idOrder(b.id)[0]) || (idOrder(a.id)[1] - idOrder(b.id)[1]));
      for (const t of kids) { if (cur.length >= 60 || depth > 4) return; cur.push({ t, depth }); under(t.id, depth + 1); }
    };
    under(null, 0);
    const earlier = T.finished.filter(t => !ids.has(t.id));
    return { T, cur, working: cur.filter(c => run(c.t)).length, others: T.running.filter(t => t.kind !== 'agent'),
      earlier, earlierTotal: Math.max(earlier.length, T.total - (T.finished.length - earlier.length)) };
  }

  // "3 sub-agents · 2 working": the chip's words. Open, the drawer says
  // the rest.
  subsWords(S, open) {
    return plural(S.cur.length, 'sub-agent') + (open ? '' : S.working ? ` · ${S.working} working` : ' · finished');
  }
  subsSig() {
    if (env.isPhone() || this.available !== true) return '';
    const S = this.subsNow();
    return S.cur.length ? `${S.cur.length}|${S.working}|${this.subsShown() ? 1 : 0}` : '';
  }

  // The chip in the pane's header: there only while there is a sub-agent
  // to show. It opens the drawer, and closes it.
  subsChip() {
    if (env.isPhone() || this.available !== true) return null;
    const S = this.subsNow();
    if (!S.cur.length) return null;
    const open = this.subsShown();
    return h('button', { type: 'button', class: 'chat-subs' + (open ? ' on' : ''), 'aria-expanded': String(open), title: open ? 'Close the list of sub-agents' : `What ${this.p.name}'s sub-agents are working on`,
      onclick: (e) => { e.currentTarget.blur(); this.subsToggle(!open); } },
      h('span', { class: 'dot ' + (S.working ? 'working' : 'done'), 'aria-hidden': 'true' }), this.subsWords(S, open));
  }

  // Open or closed is remembered for this pane, in this browser.
  subsOpen() {
    if (this.subsWant === undefined) { try { this.subsWant = JSON.parse(localStorage.getItem(SUBS) || '{}')[this.key] === 1; } catch (e) { this.subsWant = false; } }
    return this.subsWant;
  }
  subsToggle(open, all) {
    this.subsWant = open; this.subsAll = open && all === true;
    try {
      const kept = JSON.parse(localStorage.getItem(SUBS) || '{}');
      if (open) kept[this.key] = 1; else delete kept[this.key];
      const keys = Object.keys(kept);
      for (const k of keys.slice(0, Math.max(0, keys.length - 200))) delete kept[k];
      localStorage.setItem(SUBS, JSON.stringify(kept));
    } catch (e) { /* private browsing: remembered for this page only */ }
    this.barSig = null;
    this.drawBar(); this.drawSubs();
  }
  // Whether the drawer is in the pane now: on a computer, wanted, and
  // with something to list (asked for from the pane's menu, anything).
  subsShown() {
    if (env.isPhone() || this.available !== true || !this.subsOpen()) return false;
    return this.subsAll === true || this.subsNow().cur.length > 0;
  }

  // "Background tasks" of the pane's menu, and the link above the message
  // box: the drawer on a computer, a sheet on a phone, with the same rows.
  tasksSheet() {
    if (!env.isPhone()) return this.subsToggle(true, true);
    if (this.tasksClose) return;
    const list = this.subsList();
    const box = dialog('Sub-agents and background tasks', () => list.el, { onClose: () => { this.tasksBox = null; this.tasksClose = null; } });
    box.body.parentNode.classList.add('sheet', 'chat-sheet');
    this.tasksBox = () => { if (!list.el.isConnected) { this.tasksBox = null; return; } list.draw(); };
    this.tasksClose = box.close;
    list.draw();
  }

  // The rows: each sub-agent (how it is, what it is called, how long,
  // what it was asked, and its latest step or what it said last), then
  // what else runs, then what is from before, folded. Everything a row
  // says is the station's, put on the page as text.
  subsList() {
    const el = h('div', { class: 'task-list subs-list' });
    let showDone = false;
    const HOW = { lost: 'no longer running (its program ended or was started again)', ok: 'finished', completed: 'completed', done: 'finished', error: 'failed', failed: 'failed', interrupted: 'stopped', ended: 'its pane has ended' };
    const took = (t, now) => (typeof t.started_ms === 'number' ? (t.status === 'running' ? now - t.started_ms : typeof t.ended_ms === 'number' ? t.ended_ms - t.started_ms : null) : null);
    // A row is made again only when what it says is other than it was:
    // one that is focused stays focused while its time goes on.
    const made = new Map();
    const keep = (key, sig, make, when) => {
      let n = made.get(key);
      if (!n || n.sig !== sig) { n = { sig, el: make() }; made.set(key, n); }
      const at = n.el.querySelector('.sub-time, .task-when');
      if (at && at.textContent !== when) at.textContent = when;
      return n.el;
    };
    const sub = (t, depth, now) => {
      const run = t.status === 'running';
      const state = run ? 'working' : ['done', 'failed', 'stopped'].includes(t.state) ? t.state : ({ error: 'failed', failed: 'failed', interrupted: 'stopped', denied: 'stopped', lost: 'stopped' }[t.status] || 'done');
      const ms = took(t, now), time = ms !== null && ms >= 0 ? dur(ms) : '';
      const name = String(t.name || '') || 'Sub-agent', asked = String(t.title || '');
      const when = [run ? '' : state, time, t.status === 'lost' ? 'its program ended' : '', t.sure === false ? (run ? 'written to just now' : 'not written to lately') : ''].filter(Boolean).join(' · ');
      return keep(t.id, JSON.stringify([state, name, asked, t.now, t.said, !!t.transcript, depth, this.reading?.id === t.id]), () => subEl(t, depth, run, state, name, asked), when);
    };
    const subEl = (t, depth, run, state, name, asked) => {
      // Where the program says less the row says less: never a guess.
      const last = run ? (t.now ? `Now: ${t.now}` : '') : t.said ? `Reported back: ${t.said}` : state === 'done' ? 'Reported back' : '';
      const kids = [
        h('span', { class: 'sub-top' }, h('span', { class: 'dot ' + { working: 'working', done: 'done', failed: 'error', stopped: 'exited' }[state], 'aria-hidden': 'true' }), h('b', {}, name), h('span', { class: 'sub-time muted' })),
        h('span', { class: 'sub-w' }, asked || (run ? 'A sub-agent is running. What it was asked is not reported.' : 'What it was asked is not reported.')),
        last ? h('span', { class: 'sub-w sub-now' }, last) : null,
      ].filter(Boolean);
      const at = { class: `sub-row ${state}` + (this.reading?.id === t.id ? ' sel' : ''), dataset: { task: t.id, state, depth: String(depth) }, style: depth ? `--sub-depth: ${Math.min(depth, 4)}` : null };
      const says = `${name}, ${state}${asked ? ': ' + asked : ''}`;
      return t.transcript
        ? h('button', { type: 'button', ...at, 'aria-label': `${says}. Read its conversation.`, onclick: () => this.subRead(t) }, ...kids)
        : h('div', { ...at, 'aria-label': says }, ...kids);
    };
    const row = (t, now) => {
      if (t.kind === 'agent') return sub(t, 0, now);
      const [mark, kind] = TASK_KIND[t.kind] || ['·', String(t.kind || 'task')];
      const run = t.status === 'running', ms = took(t, now);
      const how = run ? '' : HOW[t.status] || String(t.status || '');
      const title = String(t.title || '') || (t.kind === 'helper' ? String(t.name || '') : kind);
      const when = [t.kind === 'helper' && t.title ? `${kind} ${t.name || ''}`.trim() : kind, ms !== null && ms >= 0 ? dur(ms) : '', how].filter(Boolean).join(' · ');
      return keep(t.id, JSON.stringify([t.kind, run, title, t.pane, !!t.can_stop, t.name]), () => h('div', { class: 'task-row' + (run ? ' running' : ''), dataset: { task: t.id, kind: String(t.kind || '') } },
        h('span', { class: 'task-mark', 'aria-hidden': 'true' }, mark),
        h('div', { class: 'task-what' },
          h('b', {}, title),
          h('span', { class: 'muted task-when' }),
          t.kind === 'helper' && t.pane ? h('button', { type: 'button', class: 'mini task-open', onclick: () => { this.tasksClose?.(); env.go(env.paneUrl(this.st, t.pane)); } }, 'Open its pane') : null),
        // Only a helper's turn can be stopped by itself: it is a pane,
        // and the station stops a pane's turn. An agent's own sub-agents
        // and commands stop with its turn.
        t.kind === 'helper' && t.can_stop && t.pane ? h('button', { type: 'button', class: 'task-stop', 'aria-label': `Stop ${t.name || 'this helper'}'s turn`, title: 'Stop this helper\'s turn. Its pane stays.',
          onclick: () => env.rpc(this.st, 'pane.stop', { pane: t.pane }).then(() => toast(`Stopped ${t.name || 'the helper'}`)).catch(() => {}) }, '■') : null), when);
    };
    // (What does not change between two answers is the same node.)
    const fixed = new Map(), one = (key, sig, make) => { let n = fixed.get(key); if (!n || n.sig !== sig) { n = { sig, el: make() }; fixed.set(key, n); } return n.el; };
    const draw = () => {
      const S = this.subsNow(), now = (this.live?.now_ms || 0) + (performance.now() - this.liveAt);
      sync(el, [
        ...(S.cur.length ? S.cur.map(c => sub(c.t, c.depth, now)) : [one('none', this.p.name, () => h('p', { class: 'muted sub-none' }, `${this.p.name} has no sub-agent at work.`))]),
        S.others.length ? one('also', S.others.length, () => h('h3', {}, `Also running · ${S.others.length}`)) : null,
        ...S.others.map(t => row(t, now)),
        S.earlierTotal ? one('fold', `${S.earlierTotal}|${showDone}`, () => h('button', { type: 'button', class: 'task-fold', 'aria-expanded': String(showDone), onclick: () => { showDone = !showDone; draw(); el.querySelector('.task-fold')?.focus(); } }, `Earlier · ${S.earlierTotal}`, h('span', { class: 'chev', 'aria-hidden': 'true' }, showDone ? '▾' : '›'))) : null,
        ...(showDone ? S.earlier.map(t => row(t, now)) : []),
        showDone && S.earlierTotal > S.earlier.length ? one('newest', S.earlier.length, () => h('p', { class: 'muted small' }, `The ${S.earlier.length} newest are listed.`)) : null,
        one('note', '', () => h('p', { class: 'muted small sub-note' }, 'Where the agent program says less, a row shows only that a sub-agent is running and what it was asked. A sub-agent stops when its agent\'s turn is stopped; a helper pane has a stop of its own.')),
      ].filter(Boolean));
      for (const k of [...made.keys()]) if (!el.querySelector(`[data-task="${CSS.escape(k)}"]`)) made.delete(k);
    };
    return { el, draw };
  }

  // The drawer, in the pane beside the conversation; and one sub-agent's
  // own conversation over it while one is read. Drawn again with every
  // answer of the station.
  drawSubs() {
    if (this.tasksBox) this.tasksBox();
    const shown = this.subsShown();
    if (shown && !this.drawer) {
      const list = this.subsList();
      this.drawer = h('aside', { class: 'chat-drawer', 'aria-label': `${this.p.name}'s sub-agents` },
        h('div', { class: 'drawer-head' }, h('b', {}, 'Sub-agents'), h('button', { type: 'button', class: 'mini drawer-close', 'aria-label': 'Close sub-agents', onclick: () => this.subsToggle(false) }, 'Close')),
        h('div', { class: 'drawer-body' }, list.el));
      this.drawer.list = list;
      // A narrow pane has no room beside its conversation: the drawer
      // lies over it there.
      if (typeof ResizeObserver === 'function') { this.drawerSized = new ResizeObserver(() => this.body.classList.toggle('subs-over', this.body.clientWidth < 620)); this.drawerSized.observe(this.body); }
      clearInterval(this.subsClock);
      this.subsClock = setInterval(() => { if (this.disposed || !this.drawer) clearInterval(this.subsClock); else if (this.drawer.isConnected) this.drawer.list.draw(); }, 1000);
    }
    if (!shown && this.drawer) { this.drawer.remove(); this.drawer = null; if (this.drawerSized) this.drawerSized.disconnect(); clearInterval(this.subsClock); }
    this.body.classList.toggle('subs-open', shown);
    if (shown) {
      this.body.classList.toggle('subs-over', this.body.isConnected && this.body.clientWidth < 620);
      if (this.drawer.parentNode !== this.body) this.body.append(this.drawer);
      this.drawer.list.draw();
    }
    const sig = this.subsSig();
    if (sig !== this.subsDrawn) { this.subsDrawn = sig; this.drawBar(); }
    if (this.reading) this.subFresh();
  }

  // A sub-agent's own conversation, drawn by what draws every
  // conversation, to read only: nothing can be sent to it or answered,
  // and while it is open nothing can be typed into the pane under it.
  subRead(t) {
    this.tasksClose?.();
    this.subBack(false);
    const name = String(t.name || '') || 'Sub-agent', who = this.p.name;
    const log = h('div', { class: 'chat-log side-log', role: 'log', tabIndex: 0, 'aria-label': `${name}'s conversation, to read only` }, quiet('Loading…'));
    const about = h('span', { class: 'muted sub-about' });
    const dotEl = h('span', { class: 'dot', 'aria-hidden': 'true' });
    const view = h('section', { class: 'sub-view', 'aria-label': `${name}, a sub-agent of ${who}`, onkeydown: (e) => { if (e.key === 'Escape') { e.stopPropagation(); this.subBack(true); } } },
      h('header', { class: 'sub-head' },
        h('button', { type: 'button', class: 'mini sub-back', 'aria-label': `Back to ${who}`, onclick: () => this.subBack(true) }, '‹ ' + who),
        dotEl, h('b', {}, name), about, h('span', { class: 'sub-ro' }, 'read only')),
      log,
      h('p', { class: 'sub-foot', role: 'note' }, `You cannot write to a sub-agent. Write to ${who} to steer it.`));
    this.reading = { id: t.id, t, view, log, about, dotEl, sig: '', at: 0, phone: env.isPhone() };
    for (const el of [this.log, this.dock]) el.inert = true;
    this.body.classList.add('sub-reading');
    this.body.append(view);
    view.querySelector('.sub-back').focus();
    this.subFresh();
    if (this.drawer) this.drawer.list.draw();
  }

  // Back to the agent's own conversation (on a phone, to the list).
  subBack(list) {
    const R = this.reading;
    if (!R) return;
    this.reading = null;
    clearTimeout(R.timer);
    R.view.remove();
    for (const el of [this.log, this.dock]) el.inert = false;
    this.body.classList.remove('sub-reading');
    if (this.drawer) this.drawer.list.draw();
    if (list && R.phone) this.tasksSheet();
  }

  // What is read is read again when its row says something new (its
  // step, how it is), no more often than every second and a half.
  subFresh() {
    const R = this.reading;
    if (!R) return;
    const S = this.subsNow(), now = (this.live?.now_ms || 0) + (performance.now() - this.liveAt);
    const t = [...S.T.running, ...S.T.finished].find(x => x.id === R.id) || R.t;
    const run = t.status === 'running', state = run ? 'working' : String(t.state || 'done');
    const ms = typeof t.started_ms === 'number' ? (run ? now - t.started_ms : typeof t.ended_ms === 'number' ? t.ended_ms - t.started_ms : null) : null;
    R.dotEl.className = 'dot ' + ({ working: 'working', done: 'done', failed: 'error', stopped: 'exited' }[state] || 'done');
    R.about.textContent = [`sub-agent of ${this.p.name}`, run ? '' : state, ms !== null && ms >= 0 ? dur(ms) : ''].filter(Boolean).join(' · ');
    const sig = `${t.status}|${t.now || ''}|${t.said || ''}|${t.ended_ms || ''}`;
    if (sig === R.sig && R.at) return;
    const wait = 1500 - (performance.now() - R.at);
    if (R.at && wait > 0) { clearTimeout(R.timer); R.timer = setTimeout(() => this.subFresh(), wait); return; }
    R.sig = sig; R.at = performance.now();
    this.subLoad(R);
  }

  async subLoad(R) {
    let r;
    try { r = await env.api.on(this.st, 'pane.conversation.detail', { pane: this.p.id, task: R.id, session: this.session }); } catch (e) {
      if (this.reading === R && !R.drawn) R.log.replaceChildren(quiet('Its conversation could not be read: ' + e.message, 'warn'));
      return;
    }
    if (this.reading !== R) return;
    const items = (Array.isArray(r.items) ? r.items : []).filter(x => x && typeof x.id === 'string');
    // The same drawing, with nothing behind it to ask: a row opens to
    // nothing more, and no note is cleared from here.
    const v = R.v || (R.v = Object.assign(Object.create(this), { open: new Set(), revs: new Map(), full: new Map(), details: new Map(), nodes: new Map(), showCleared: true, heldFor: () => null, whole: () => {},
      detailEl: () => h('div', { class: 'chat-detail muted' }, 'What a sub-agent\'s call was given and what came back are in its own record, not shown here.'),
      clearNote: () => {} }));
    const draw = () => {
      const out = [];
      if (r.cut) out.push(quiet('The start of this conversation is too far back to show here.'));
      if (!items.length) out.push(quiet('Nothing is written in its record yet.'));
      for (let i = 0; i < items.length;) {
        if (RUN.has(items[i].kind)) { let j = i; while (j < items.length && RUN.has(items[j].kind)) j += 1; out.push(v.runEl(items.slice(i, j))); i = j; continue; }
        out.push(v.itemEl(items[i], true));
        i += 1;
      }
      R.log.replaceChildren(...out);
    };
    v.touch = (id) => { v.revs.set(id, (v.revs.get(id) || 0) + 1); draw(); };
    v.drawLog = draw;
    // (Someone reading further up stays there; at its end, it follows.)
    const atEnd = !R.drawn || R.log.scrollHeight - R.log.scrollTop - R.log.clientHeight < 40;
    draw();
    R.drawn = true;
    if (atEnd) R.log.scrollTop = R.log.scrollHeight;
  }

  // ---- the model, and how hard it thinks ----

  // The chip says what the agent last reported, never what was asked for.
  modelState() {
    const M = this.live?.model, b = this.modelBtn;
    b.hidden = !M || typeof M !== 'object' || this.available !== true;
    if (b.hidden) return;
    const model = M.model || this.p.usage?.model || '';
    // (A model a command has just set is named by the program before the
    // agent has answered on it: `set`.)
    const saved = M.opencode?.saved;
    const shown = saved ? (M.models?.find(m => m.id === saved)?.name || modelName(saved))
      : this.modelWord(M) || (model ? modelName(model) : '');
    const label = shown ? [shown, M.effort ? cap1(String(M.effort)) : ''].filter(Boolean).join(' · ') : 'Model';
    b.classList.toggle('unconfirmed', !!this.modelWord(M));
    b.classList.toggle('failed', !!this.modelLast?.bad);
    const waits = this.modelQueued ? ' · queued' : '';
    if (b.textContent !== label + waits) b.textContent = label + waits;
    b.title = shown ? `${this.modelSays(M)} Tap to change.` : 'Choose the model';
    b.setAttribute('aria-label', (shown ? `Model ${label}` : 'Choose the model') + (waits ? ', a change is queued' : ''));
    // A choice made in the middle of a turn goes when the turn is over.
    if (this.modelQueued && this.live.state !== 'working') { const q = this.modelQueued; this.modelQueued = null; this.setModel(q, true); }
  }

  // The model that holds before the agent has answered on it: what the
  // owner chose for this pane (it was started again on it), or what the
  // program said when a command set it. The station says which holds, by
  // the order of the conversation.
  modelWord(M) {
    if (typeof M.chosen === 'string' && M.chosen) return /^[a-z]+$/.test(M.chosen) ? cap1(M.chosen) : modelName(M.chosen);
    return typeof M.set === 'string' && M.set ? M.set : '';
  }

  // The state of the model in a sentence, so that after a change the
  // owner is never left wondering whether it worked.
  modelSays(M) {
    if (M.opencode?.saved) return `Saved in this conversation · ${M.opencode.saved}.`;
    const name = this.p.agent_name || 'The agent', last = M.model || this.p.usage?.model || '';
    const before = last ? ` Its last reply was by ${last}.` : '';
    const effort = M.effort ? ` Effort: ${M.effort}${M.effort_from === 'chosen' ? ' (as it was started)' : M.effort_from === 'said' ? ` (as ${name} said when it was set)` : ''}.` : '';
    if (typeof M.chosen === 'string' && M.chosen) return `${this.modelWord(M)}, as you chose for this pane: ${name} was started again on it and has not answered on it yet.${before}${effort}`;
    if (typeof M.set === 'string' && M.set) return `${M.set}, as ${name} said when it was set. It has not answered on it yet.${before}${effort}`;
    return last ? `In use now, as ${name} last reported: ${last}.${effort}` : `${name} has not reported its model yet.${effort}`;
  }

  // `pane.model`: the station types the agent program's own command into
  // the pane, as the owner would, and only while the agent is idle. What
  // came of it is said at once and kept for the sheet: sent, refused, or
  // failed. Never silently.
  setModel(params, late) {
    const what = params.model ? `the model ${params.model}` : `the effort ${params.effort}`;
    const said = (text, bad) => { this.modelLast = { text, bad: !!bad }; toast(text, bad ? 'error' : 'info'); this.modelState(); };
    return env.api.on(this.st, 'pane.model', { pane: this.p.id, ...params }).then((r) => {
      if (r && r.restarted) said(`${this.p.name} was started again on ${what}, for this pane alone, and resumes its conversation.`);
      else if (r && r.session_only) said(`${this.p.name} is on ${r.picked} for this session only. The chip follows what it reports.`);
      else if (r && r.sent && r.why) said(`Not changed to ${what}: ${r.why}.`, true);
      else if (r && r.sent) {
        // (Until the agent answers on it, the sheet offers the levels of
        // the model that was sent, where the program's own list has them.)
        if (params.model) this.modelPicked = { id: params.model, was: String(this.live?.model?.model || '') };
        said(`Sent ${r.command} to ${this.p.name}. The chip follows what it reports.`);
      }
      else if (r && r.busy && !late) { this.modelQueued = params; said(`${this.p.name} is in the middle of a turn: ${what} will be sent when this turn ends, while this page stays open.`); }
      else said(`Not changed to ${what}: ${this.p.name} is ${r?.why || 'not ready'}.`, true);
    }).catch((e) => said(`Not changed to ${what}: ${e.message}`, true));
  }

  // OpenCode has no inline model switch. Its own picker knows the live
  // providers, and the conversation can remember a different provider
  // from Agent setup. Keep the final choice in that picker.
  openCodeModels(M, models, close, toPicker) {
    const info = M.opencode, saved = info?.saved, preferred = info?.default;
    const known = models.find(m => m.id === saved);
    const label = id => models.find(m => m.id === id)?.name || id;
    const search = h('input', { type: 'search', class: 'ask-other', placeholder: 'Filter by model or provider',
      'aria-label': 'Filter OpenCode models', autocomplete: 'off', autocapitalize: 'off', spellcheck: false });
    const empty = h('p', { class: 'muted small', role: 'status', hidden: true }, 'No matching models.');
    const open = async (m) => {
      if (!info) {
        toPicker();
        toast(`Search for ${m.name || m.id} in OpenCode.`);
        return;
      }
      close();
      try {
        const r = await env.api.on(this.st, 'pane.model', { pane: this.p.id, search_model: m.id });
        if (this.disposed || this.parked) return;
        this.keysOpen = true;
        setFace(this.st, this.p, 'terminal');
        toast(r.filtered ? 'Confirm the provider and any variant, then send a message to save your choice.'
          : `Search for ${m.name || m.id} in OpenCode. Check the provider before choosing.`);
      } catch (e) { toast(e.message, 'error'); }
    };
    const rows = models.map(m => h('button', {
      type: 'button', class: 'ask-opt model-opt' + (m === known ? ' on' : ''), dataset: { model: m.id },
      onclick: () => open(m)
    }, h('span', { class: 'ask-label' }, h('b', {}, String(m.name || m.id)),
      h('span', { class: 'muted' }, String(m.says || m.id)),
      m.says ? h('span', { class: 'small muted' }, m.id) : null,
      (m === known || m.id === preferred) ? h('span', { class: 'small' },
        [m === known && 'Saved in this conversation', m.id === preferred && 'Default for new panes'].filter(Boolean).join(' · ')) : null),
    h('span', { 'aria-hidden': 'true' }, '›')));
    search.addEventListener('input', () => {
      const q = search.value.toLowerCase().trim();
      rows.forEach((row, i) => { row.hidden = ![models[i].id, models[i].name, models[i].says].join(' ').toLowerCase().includes(q); });
      empty.hidden = rows.some(row => !row.hidden);
    });
    return h('div', { class: 'model-sheet oc-models' },
      saved && !known ? h('p', { class: 'warn-text model-missing' },
        `This conversation saved ${saved}, which is outside the station’s current list. Check OpenCode’s picker or choose another profile.`) : null,
      preferred ? h('p', { class: 'small' }, 'Default for new panes · ', h('b', {}, label(preferred))) : null,
      h('p', { class: 'muted small' }, 'Choose a profile, then confirm the provider and any variant in OpenCode. Send a message to save it for this conversation.'),
      models.length ? [search, empty, h('div', { class: 'ask-opts model-list', role: 'group', 'aria-label': 'OpenCode models' }, rows)] : null,
      h('button', { type: 'button', class: 'model-picker', onclick: toPicker }, `Open its picker in the terminal (${M.picker})`));
  }

  modelSheet() {
    const M = this.live?.model || {}, name = this.p.agent_name || 'The agent';
    // (What is ticked is what holds now: the owner's choice or the
    // program's word when the agent has not answered on it yet.)
    const current = String(M.chosen || M.set || M.model || this.p.usage?.model || '');
    const models = Array.isArray(M.models) ? M.models.filter(m => m && typeof m.id === 'string') : [];
    const words = (a) => (Array.isArray(a) ? a.filter(e => typeof e === 'string' && e) : []);
    // An alias is ticked when the model in use is of its family
    // ("fable" for claude-fable-5-2); "default" is a way back, not a model.
    // A name from the program's own list on its station (Codex's) is
    // ticked only when it is the very model in use.
    const own = M.models_from === 'program';
    const is = (m) => m.id !== 'default' && current !== '' && (current === m.id || (!own && modelShort(current).toLowerCase().split(/[-. ]/).includes(m.id)));
    // The levels are the ones the station gives for the model in use; and,
    // after a model was sent from here and before the agent has answered on
    // it, the ones that list gives the model that was sent.
    const sent = this.modelPicked && this.modelPicked.was === String(M.model || '') && this.modelPicked.id !== current ? models.find(m => m.id === this.modelPicked.id && words(m.efforts).length) : null;
    const efforts = sent ? words(sent.efforts) : words(M.efforts);
    const box = dialog('Model', (close, body) => {
      const go = (params) => { close(); this.setModel(params); };
      // Said before anything is typed: what the program's own command
      // changes beyond this pane, and the way that changes this pane only.
      const only = M.only_pane && typeof M.only_pane === 'object' ? M.only_pane : {};
      const pick = (params) => {
        const what = params.model ? 'model' : 'effort', value = params.model || cap1(params.effort);
        if (!M.saves && !only[what]) return go(params);
        body.replaceChildren(h('div', { class: 'model-sheet model-confirm' },
          h('b', { class: 'ask-q' }, params.model ? `Switch ${this.p.name} to ${value}?` : `Set ${this.p.name}'s effort to ${value}?`),
          M.saves ? h('p', { class: 'model-saves' }, String(M.saves)) : null,
          M.only_session && params.model ? h('button', { type: 'button', class: 'primary model-session', onclick: () => go({ ...params, session_only: true }) }, 'For this session only') : null,
          M.only_session && params.model ? h('p', { class: 'muted small' }, `${name}'s own list of models is opened, its marker is taken to ${value} and its key for "this session only" is pressed. No default changes and nothing is started again.`) : null,
          h('button', { type: 'button', class: (M.only_session && params.model ? '' : 'primary ') + 'model-go', onclick: () => go(params) }, M.saves ? 'Switch, and keep it as the default' : 'Switch'),
          only[what] ? h('button', { type: 'button', class: 'model-only', onclick: () => go({ ...params, only_pane: true }) }, 'Only this pane: start it again and resume') : null,
          only[what] ? h('p', { class: 'muted small' }, `"Only this pane" types nothing and changes no default: ${name} is started again on ${value} and picks its conversation up where it was. What it left running in the background stops, and it must be idle.`) : null,
          h('button', { type: 'button', class: 'model-back', onclick: close }, 'Cancel')));
      };
      const other = h('input', { class: 'ask-other model-other', placeholder: 'A model\'s name, as the program takes it', 'aria-label': 'Another model\'s name', maxLength: 120, autocapitalize: 'off', autocorrect: 'off', spellcheck: false, enterkeyhint: 'send' });
      const set = h('button', { type: 'button', class: 'primary model-set', onclick: () => { const v = other.value.trim(); if (v) pick({ model: v }); } }, 'Set');
      other.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); set.click(); } });
      const toPicker = () => { close(); env.rpc(this.st, 'agents.command', { pane: this.p.id, command: M.picker }).then((r) => {
        const skipped = r?.stations?.[0]?.skipped?.[0];
        if (skipped) toast(`${name} is ${skipped.why}: its picker was not opened. Type ${M.picker} in the terminal when it is free.`, 'error');
        this.keysOpen = true;
        setFace(this.st, this.p, 'terminal');
      }).catch(() => {}); };
      if (this.p.agent === 'opencode' && M.picker && (models.length || M.opencode?.saved)) {
        return this.openCodeModels(M, models, close, toPicker);
      }
      return h('div', { class: 'model-sheet' },
        h('p', { class: 'small model-now' + (this.modelWord(M) ? ' unconfirmed' : ' muted') }, this.modelSays(M)),
        this.modelLast ? h('p', { class: 'small model-last' + (this.modelLast.bad ? ' warn-text' : ' muted'), role: this.modelLast.bad ? 'alert' : 'note' }, 'The last change from here: ' + this.modelLast.text) : null,
        M.can_set ? h('div', { class: 'ask-opts model-list', role: 'radiogroup', 'aria-label': 'Models' },
          models.map(m => h('button', { type: 'button', class: 'ask-opt model-opt' + (is(m) ? ' on' : ''), role: 'radio', 'aria-checked': String(is(m)), dataset: { model: m.id }, onclick: () => pick({ model: m.id }) },
            h('span', { class: 'ask-label' }, h('b', {}, String(m.name || m.id)), m.says ? h('span', { class: 'muted' }, String(m.says)) : null),
            h('span', { class: 'model-tick', 'aria-hidden': 'true' }, is(m) ? '✓' : '')))) : null,
        M.can_set ? h('div', { class: 'model-other-row' }, h('label', { class: 'muted small' }, 'Other…'), h('div', { class: 'row' }, other, set)) : null,
        !M.can_set && M.picker ? h('button', { type: 'button', class: 'primary model-picker', onclick: toPicker }, `Open its picker in the terminal (${M.picker})`) : null,
        efforts.length ? h('div', { class: 'model-effort' }, h('h3', {}, 'Effort'),
          h('div', { class: 'chat-switch effort-switch', role: 'radiogroup', 'aria-label': 'Effort' },
            efforts.map(e => h('button', { type: 'button', class: M.effort === e ? 'on' : '', role: 'radio', 'aria-checked': String(M.effort === e), dataset: { effort: e }, onclick: () => pick({ effort: e }) }, cap1(e)))),
          sent ? h('p', { class: 'muted small model-levels' }, `The levels of ${String(sent.name || sent.id)}, which was sent from here: ${name} has not answered on it yet.`) : null) : null,
        M.note ? h('p', { class: 'muted small' }, String(M.note)) : null,
        h('p', { class: 'muted small' }, `spandeck types ${name}'s own command into the pane, as you would, and only while it is idle.`));
    });
    box.body.parentNode.classList.add('sheet', 'chat-sheet');
  }

  // ---------------------------------------------------------- the message box

  buildComposer() {
    const p = this.p;
    this.keysEl = h('div', { class: 'wait-keys chat-keys', role: 'group', 'aria-label': 'Keys for the terminal', hidden: true },
      SCREEN_KEYS.map(([label, bytes]) => h('button', { type: 'button', class: 'key', 'aria-label': SCREEN_KEY_SAYS[label] || label, onclick: () => this.key1(bytes) }, label)));
    this.box = h('textarea', { class: 'chat-box', rows: 1, placeholder: 'Message', 'aria-label': 'Message', enterkeyhint: 'send', dataset: { keep: 'chat:' + this.key } });
    this.box.value = draftFor(this.key);
    this.box.addEventListener('input', () => this.typed());
    // On a computer Enter sends and Shift+Enter starts a line. On a screen
    // used with a finger Return starts a line, at every width, and Send is
    // the button: a folding phone sent an unfinished message when it was
    // opened out, where it was no longer "a phone" by its width (found in
    // a review of 0.4.39, 17 Dec 2026). Ctrl or Cmd with Enter sends
    // anywhere, for a keyboard joined to such a screen.
    this.box.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter' || e.shiftKey || e.isComposing) return;
      const finger = env.isPhone() || (env.isTouch && env.isTouch());
      if (!finger || e.ctrlKey || e.metaKey) { e.preventDefault(); this.send(); }
    });
    this.sendBtn = h('button', { type: 'submit', class: 'primary chat-send' }, 'Send');
    // Esc, Tab, the arrows, Enter and Ctrl-C for the pane: one tap away, in
    // every pane's message box, and out of the way until asked for.
    // The model in use and how hard it thinks, as the agent reports them.
    this.modelBtn = h('button', { type: 'button', class: 'chat-model', hidden: true, 'aria-haspopup': 'dialog', onclick: (e) => { e.currentTarget.blur(); this.modelSheet(); } }, 'Model');
    this.keysBtn = h('button', { type: 'button', class: 'chat-keys-btn', title: 'Keys for the terminal: Esc, Tab, the arrows, Enter, Ctrl-C', 'aria-label': 'Keys for the terminal', 'aria-expanded': 'false',
      onclick: (e) => { e.currentTarget.blur(); this.keysOpen = !this.keysOpen; this.drawDock(); this.resized(); } }, 'Keys');
    // A message that was not sent: why, while its text stays in the box.
    this.sendSaid = h('p', { class: 'send-said', role: 'alert', hidden: true });
    this.slash = h('div', { class: 'chat-slash', role: 'group', 'aria-label': 'Commands', hidden: true });

    // Dictation fills the box; nothing is sent until Send. A tap starts and
    // stops it; holding the button talks for as long as it is held (mic.js).
    this.mic = micFor({ box: this.box, changed: () => this.typed(), st: this.st, chat: true });
    const mic = this.mic.button;
    this.stopTalking = () => this.mic.stop();

    // The files that wait with the message, and the ways in beside "+":
    // pasted into the box, or dropped on the conversation.
    this.files = draftFiles.get(this.key) || [];
    draftFiles.set(this.key, this.files);
    this.filesEl = h('div', { class: 'chat-atts', role: 'list', 'aria-label': 'Attached to this message', hidden: true });
    this.box.addEventListener('paste', (e) => {
      const files = [...(e.clipboardData?.files || [])];
      if (!files.length) return;
      e.preventDefault();
      this.addFiles(files);
    });
    const over = (e) => [...(e.dataTransfer?.types || [])].includes('Files');
    this.dropInit = () => {
    this.body.addEventListener('dragover', (e) => { if (over(e)) { e.preventDefault(); this.body.classList.add('dropping'); } });
    this.body.addEventListener('dragleave', (e) => { if (!this.body.contains(e.relatedTarget)) this.body.classList.remove('dropping'); });
    this.body.addEventListener('drop', (e) => { if (!over(e)) return; e.preventDefault(); this.body.classList.remove('dropping'); this.addFiles([...e.dataTransfer.files]); });
    };
    const plus = h('button', { type: 'button', class: 'chat-plus', title: 'Attach a photo or a file', 'aria-label': 'Attach a photo or a file', 'aria-haspopup': 'menu' }, '+');
    plus.onclick = () => {
      const b = plus.getBoundingClientRect();
      const pick = (camera) => {
        const inp = h('input', { type: 'file', class: 'copy-buffer', tabIndex: -1, 'aria-hidden': 'true' });
        if (camera) { inp.accept = 'image/*'; inp.setAttribute('capture', 'environment'); } else inp.multiple = true;
        inp.addEventListener('change', () => { this.addFiles([...(inp.files || [])]); inp.remove(); });
        document.getElementById('overlays').append(inp);
        inp.click();
      };
      showMenu(b.left, b.top - 120, [{ title: `Send to ${p.name}` },
        { label: 'A photo or a file…', action: () => pick(false) },
        { label: 'Take a photo', action: () => pick(true) },
        env.compactPane() && this.where !== 'leaf' ? { label: 'Hide message box to read', action: () => {
          this.stopTalking(); this.box.blur(); this.readOnlyView = true; this.draw(); this.resized();
        } } : null,
        !this.modelBtn.hidden && !this.modelBtn.offsetWidth ? { label: 'Model…', action: () => this.modelSheet() } : null,
        !this.keysBtn.offsetWidth ? { label: this.keysOpen ? 'Hide terminal keys' : 'Show terminal keys', action: () => this.keysBtn.click() } : null,
        { note: `It waits with your message and goes when you send it. Up to ${FILES_MAX} files, ${env.hasCap(this.st, 'attach_large') ? '2 GiB' : '64 MB'} each, kept on ${this.st}.` }]);
    };
    // One card: what is written above, and under it what can be added on
    // the left and how it is sent on the right. The same in every pane.
    this.composer = h('form', { class: 'chat-composer', onsubmit: (e) => { e.preventDefault(); this.working && !this.box.value.trim() && !this.files.length ? this.stopTurn() : this.send(); } },
      this.keysEl, this.slash, this.sendSaid, this.mic.said,
      h('div', { class: 'chat-row', onclick: (e) => { if (e.target === e.currentTarget || e.target.classList.contains('chat-tools')) this.box.focus(); } },
        this.filesEl, this.box, h('div', { class: 'chat-tools' }, plus, this.keysBtn, this.modelBtn, h('span', { class: 'grow' }), mic, this.sendBtn)));
  }

  // The box is as tall as what is written, up to a limit: 240px, and never
  // more than three tenths of the room in sight, so that with a keyboard
  // up a long draft scrolls inside the box and Send keeps its place under
  // it (four lines put Send under the keyboard of a folding phone's outer
  // screen, and eight the box itself: a review of 0.4.39, 17 Dec 2026).
  fitBox() {
    const room = window.visualViewport?.height || innerHeight;
    // Account for the header, keys and attachments, even in a split pane.
    const height = Math.min(room, this.body?.clientHeight || room);
    const fixed = Math.max(0, this.composer.offsetHeight - this.box.offsetHeight) + 10;
    const most = Math.max(40, Math.min(240, Math.round(room * 0.3), height - fixed - Math.max(90, Math.floor(height * 0.55))));
    this.box.style.height = 'auto';
    this.box.style.height = Math.min(this.box.scrollHeight + 2, most) + 'px';
  }

  typed() {
    const v = this.box.value;
    saveDraft(this.key, v);
    if (!this.sending) this.sendSaid.hidden = true;
    this.fitBox();
    const cmds = SLASH[this.p.agent] || [];
    const show = /^\/[a-z-]*$/.test(v) ? cmds.filter(([c]) => c.startsWith(v)) : [];
    const sig = show.map(([c]) => c).join(' ');
    if (sig !== this.slashSig) {
      this.slashSig = sig;
      this.slash.hidden = !show.length;
      this.slash.replaceChildren(...show.map(([c, says]) => h('button', { type: 'button', class: 'chip slash', title: says, onclick: () => { this.box.value = c; this.typed(); this.box.focus(); } }, c.trim())));
    }
    this.sendState();
  }

  // While the agent works and nothing is written, the button stops the turn.
  sendState() {
    const stop = !!this.working && !this.box.value.trim() && !this.files.length;
    // (A message waits for its files: Send is off while one is on its way.)
    const busy = this.files.some(a => a.state === 'up');
    if (!this.sending) { this.sendBtn.disabled = busy; this.sendBtn.title = busy ? 'A file is still on its way to the station' : stop ? 'Stop this turn. The agent stays.' : 'Send'; }
    if (this.sendBtn.dataset.stop === String(stop)) return;
    this.sendBtn.dataset.stop = String(stop);
    this.sendBtn.textContent = stop ? 'Stop' : 'Send';
    this.sendBtn.className = (stop ? 'danger' : 'primary') + ' chat-send';
    this.sendBtn.title = stop ? 'Stop this turn. The agent stays.' : 'Send';
  }

  // Sent the way the phone's message box sends: as one paste, then Enter.
  // One deliberate act (typed.js): sent now or not at all, and refused by
  // the station when it arrives more than ten seconds late. Not sent, or
  // not known to be: what was written stays in the box, which says why.
  async send() {
    const draft = this.box.value, text = draft.trim();
    // What goes with it: the files that arrived. One that failed is said,
    // and never leaves anything of itself in the message.
    if (this.files.some(a => a.state === 'up')) return;
    const failed0 = this.files.filter(a => a.state === 'failed');
    if (failed0.length) { this.sendSaid.textContent = `${failed0[0].name} did not reach ${this.st}: try it again or remove it, then send.`; this.sendSaid.hidden = false; return; }
    const files = this.files.filter(a => a.state === 'done' && a.id);
    if ((!text && !files.length) || this.sending) return;
    // Show the station list first. Leave an open native prompt alone.
    const models = text === '/model' || (text === '/models' && this.p.agent === 'opencode');
    if (models && this.live?.model && !this.modelBtn.hidden && !this.live.prompt) {
      this.box.value = '';
      this.typed();
      return this.modelSheet();
    }
    this.stopTalking();
    this.sending = true;
    this.sendSaid.hidden = true;
    this.sendBtn.disabled = true;
    this.sendBtn.dataset.stop = 'sending';
    this.sendBtn.textContent = 'Sending…';
    let failed = null;
    try {
      await sendAct(env.api, this.st, 'pane.paste', { pane: this.p.id, text, enter: true, ...(files.length ? { files: files.map(a => a.id) } : {}) });
      for (const a of files) if (a.url && !a.keepUrl) URL.revokeObjectURL(a.url);
      for (const file of files) {
        const i = this.files.indexOf(file);
        if (i !== -1) this.files.splice(i, 1);
      }
      this.drawFiles();
      // A command of the program's own: what it draws for it is in no
      // conversation, so the terminal's last rows are shown for a while.
      if (/^\/[a-z-]+/i.test(text) && this.p.agent !== 'shell') this.sentSlash = { text: text.split(/\s/)[0], n: this.items.length, until: performance.now() + 20000 };
      if (this.box.value === draft) this.box.value = '';
      this.stuck = true;
      this.placed();
    } catch (e) { failed = e; } finally {
      this.sending = false;
      this.sendBtn.disabled = false;
      this.typed();
      this.sendState();
    }
    if (failed) { this.sendSaid.textContent = `${failed.message} Your message is still in the box.`; this.sendSaid.hidden = false; }
  }

  stopTurn() { env.rpc(this.st, 'pane.stop', { pane: this.p.id }).then(() => toast('Stopped. It takes no mail until you release it or send it a message.')).catch(() => {}); }

  // -------------------------------------------------------------- on the page

  // The whole screen of a phone.
  phoneMain() {
    this.main ||= h('main', { class: 'phone phone-chat' });
    sync(this.main, [this.bar, this.body]);
    return this.main;
  }

  // A pane's frame on a computer: where its terminal would be.
  frame() {
    this.frameEl ||= h('div', { class: 'pane chat-pane', dataset: { pane: this.p.id } });
    sync(this.frameEl, [this.bar, this.body]);
    return this.frameEl;
  }

  // The look this pane is shown in, as its terminal is given it (term.js):
  // its frame and its bar carry the look's deck colours, and what is said is
  // drawn on the terminal's background in the terminal's text (look.js).
  setLook(look, page) {
    for (const el of [this.frameEl, this.bar]) if (el) applyPaneFrame(el, look, page);
    applyChatFrame(this.body, look, page);
  }

  dispose() {
    this.disposed = true;
    // (Its window for what the program shows goes with it.)
    if (this.listBox) { const b = this.listBox; this.listBox = null; b.quiet = true; b.close(); }
    if (this.sized) this.sized.disconnect();
    this.offGlance();
    clearTimeout(this.retry);
    this.unwatch();
    this.stopTalking();
    // The input handler already saved the draft, including any later terminal edits.
    convs.delete(this.key);
  }
}

// There is, or is no longer, a conversation for a pane: the page decides
// again which face to show. On a computer a pane that turned out to have none
// goes back to its terminal and says why.
function settle(c) {
  if (c.available === false && !env.isPhone() && faces[c.key] === 'chat') {
    delete faces[c.key];
    try { localStorage.setItem(FACES, JSON.stringify(faces)); } catch (e) { /* nothing kept */ }
    toast(c.reason, 'error');
  }
  env.update();
}

let speaking = null;
function readAloud(el, btn) {
  const synth = window.speechSynthesis, was = speaking;
  if (was) { synth.cancel(); was.done(); }
  if (was && was.btn === btn) return;
  // Code is not read out: a block of it is noise to listen to.
  const copy = el.cloneNode(true);
  for (const c of copy.querySelectorAll('.md-code')) c.replaceWith(document.createTextNode(' (a block of code) '));
  const u = new window.SpeechSynthesisUtterance(copy.textContent || '');
  u.lang = navigator.language || 'en-US';
  const me = { btn, done: () => { if (speaking === me) speaking = null; btn.textContent = btn.title = 'Read aloud'; btn.setAttribute('aria-pressed', 'false'); } };
  u.onend = me.done;
  u.onerror = me.done;
  speaking = me;
  btn.textContent = btn.title = 'Stop reading';
  btn.setAttribute('aria-pressed', 'true');
  synth.speak(u);
}

// ---- for the page (app.js) ----

export function initChat(e) {
  env = e;
  // Esc always means cancel, and it always works: in the window for what
  // a program shows it is the program's own Esc (the window then goes
  // with the program's list), and on a held question's card it cancels
  // the question. (Before anything else that listens for Esc.)
  window.addEventListener('keydown', (ev) => {
    if (ev.key !== 'Escape' || ev.isComposing) return;
    for (const c of convs.values()) {
      const inWindow = c.listBox && c.listBox.body.isConnected;
      const onCard = !inWindow && c.cards.isConnected && c.cards.contains(document.activeElement) && c.heldQuestion() && !document.querySelector('.backdrop, .menu');
      if (!inWindow && !onCard) continue;
      ev.preventDefault(); ev.stopImmediatePropagation();
      if (inWindow) env.api.on(c.st, 'pane.input', { pane: c.p.id, data: '\x1b' }).catch(err => toast(err.message, 'error'));
      else c.cancelQuestion(c.heldQuestion());
      return;
    }
  }, true);
  env.api.onEvent((ev) => { if (ev.kind === 'connection.restored') for (const c of convs.values()) c.restored(); });
  document.addEventListener('visibilitychange', () => { for (const c of convs.values()) c.maybeRead(); });
  setInterval(() => {
    for (const c of convs.values()) {
      if (!c.body.isConnected) continue;
      // A question that waits and is not held (yet): its card is due.
      if (c.askSoon) c.drawDock();
      c.tick();
      if (c.peekOpen && c.peekEl.isConnected && document.visibilityState === 'visible') c.peek();
    }
  }, 1000);
}

// What the conversation adds to its pane's menu.
export function chatMenu(st, p) {
  const c = convs.get(keyOf(st, p));
  if (!c || !c.body.isConnected) return [];
  const T = c.tasksNow(), cleared = Array.isArray(c.live?.cleared) ? c.live.cleared.length : 0;
  return [
    T.running.length || T.total ? { label: 'Sub-agents and background tasks', hint: T.running.length ? `${T.running.length} running` : `${T.total} finished`, action: () => c.tasksSheet() } : null,
    cleared || c.showCleared ? { label: c.showCleared ? 'Hide cleared notes again' : 'Show cleared notes', hint: cleared ? String(cleared) : undefined, action: () => { c.showCleared = !c.showCleared; c.drawLog(); } } : null,
    cleared ? { label: 'Bring cleared notes back', action: () => c.restoreNotes() } : null,
    { label: 'About this screen', hint: 'layout numbers', action: () => aboutScreen(c) },
  ].filter(Boolean);
}

// The numbers that say where the message box is and where the browser
// says the screen ends, for when the two do not agree on a phone (the
// owner's report of 17 Nov 2026: a gap under the message box with the
// keyboard up). Shown, copied on a tap, and sent to the station's log
// (`client.report`), where it is read with
// spandeck rpc log.query '{"kind":"client.report"}'. Temporary.
export function screenNumbers(c) {
  const vv = window.visualViewport, r = (el) => { if (!el || !el.isConnected) return null; const b = el.getBoundingClientRect(); return [Math.round(b.top), Math.round(b.bottom), Math.round(b.height)]; };
  const probe = h('div', { style: { position: 'fixed', visibility: 'hidden', paddingTop: 'env(safe-area-inset-top)', paddingBottom: 'env(safe-area-inset-bottom)', paddingLeft: 'env(safe-area-inset-left)', paddingRight: 'env(safe-area-inset-right)' } });
  document.body.append(probe);
  const cs = getComputedStyle(probe), safe = [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map(x => Math.round(parseFloat(x) || 0));
  probe.remove();
  const app = document.getElementById('app'), dock = c?.dock, card = c?.composer;
  return {
    what: 'layout-numbers', build: env.api.build,
    inner: [window.innerWidth, window.innerHeight], client: [document.documentElement.clientWidth, document.documentElement.clientHeight], screen: [window.screen.width, window.screen.height], dpr: window.devicePixelRatio,
    vv: vv ? { w: Math.round(vv.width), h: Math.round(vv.height * 10) / 10, top: Math.round(vv.offsetTop * 10) / 10, left: Math.round(vv.offsetLeft), page_top: Math.round(vv.pageTop), scale: vv.scale } : null,
    scroll: [window.scrollX, window.scrollY], app: r(app), bar: r(c?.bar), log: r(c?.log), dock: r(dock), card: r(card), box: r(c?.box),
    dock_pad_bottom: dock && dock.isConnected ? getComputedStyle(dock).paddingBottom : null,
    under_card: vv && card && card.isConnected ? Math.round((vv.offsetTop + vv.height - card.getBoundingClientRect().bottom) * 10) / 10 : null,
    safe, kbd: [app.classList.contains('kbd'), document.documentElement.classList.contains('kbd')],
    focus: document.activeElement ? document.activeElement.tagName + '.' + String(document.activeElement.className).split(' ')[0] : null,
    standalone: !!(navigator.standalone || window.matchMedia?.('(display-mode: standalone)').matches), secure: window.isSecureContext, ua: navigator.userAgent.slice(0, 160),
  };
}

function aboutScreen(c) {
  const out = h('pre', { class: 'chat-out about-out', tabIndex: 0 });
  let n = null;
  // Read while the keyboard is up too: the box below can be typed in, and
  // the numbers are taken again each second.
  const take = () => { n = screenNumbers(c); out.textContent = JSON.stringify(n, null, 1); };
  const send = () => { copyText(JSON.stringify(n), 'Copied the numbers'); env.api.call('client.report', n).catch(() => {}); };
  const timer = setInterval(() => { if (!out.isConnected) return clearInterval(timer); take(); }, 1000);
  const box = dialog('About this screen', (close) => h('div', { class: 'about-screen' },
    h('p', { class: 'muted small' }, 'Where the browser says the screen is, and where the message box is. "under_card" is the room between the message box and the bottom of what the browser says is in sight: it should be 0 with the keyboard up. Tap the numbers to copy them; they are also sent to this station\'s log.'),
    h('input', { class: 'ask-other', placeholder: 'Tap here to bring the keyboard up, then tap the numbers', 'aria-label': 'A box to bring the keyboard up' }),
    out,
    h('div', { class: 'row end' }, h('button', { type: 'button', class: 'primary about-copy', onclick: send }, 'Copy and send'), h('button', { type: 'button', onclick: close }, 'Close'))));
  out.addEventListener('click', send);
  take();
  return box;
}

// The conversation of a pane that is on the page in this draw. `where`:
// 'phone', 'zoom' (a pane at full size) or 'leaf' (a pane of a layout).
export function conversation(st, p, where) {
  const key = keyOf(st, p);
  let c = convs.get(key);
  if (!c) { c = new Conv(st, p); convs.set(key, c); }
  c.p = p;
  c.where = where;
  c.used = true;
  c.parked = false;
  if (c.state === 'off' && !c.retry && !c.old) c.watch();
  c.drawBar();
  c.drawDock();
  return c;
}

// Every conversation on the page is shown in its pane's look. `lookOf(st,
// pane)` gives { look, page }: the pane's look and the page's around it.
export function chatLooks(lookOf) {
  for (const c of convs.values()) {
    if (!c.body.isConnected) continue;
    const { look, page } = lookOf(c.st, c.p);
    c.setLook(look, page);
  }
}

// What is in sight changed its size (a phone's keyboard): every log on the
// page keeps its place. Called by the page as soon as it knows, since a
// browser tells a log of its new size only with its next frame.
export function chatWillResize() {
  // Capture a user scroll before intermediate toolbar/height changes can
  // clamp scrollTop. Those browser adjustments must not become user input.
  for (const c of convs.values()) if (c.log.isConnected && c.log.scrollTop !== c.top) c.note();
}
export function chatResized(measured = false) {
  for (const c of convs.values()) c.resized(measured);
}

// (Only a log that moved since it was last told of: one that grew under an
// owner reading its end stays at its end.)
export function chatBeforeRender() {
  for (const c of convs.values()) {
    if (c.log.isConnected && c.log.scrollTop !== c.top) c.note();
    c.used = false;
  }
}
// After the page was drawn: a conversation that left the page is let go of,
// and each one still on it is where it was scrolled to.
export function chatAfterRender() {
  for (const c of [...convs.values()]) {
    if (!c.used) c.dispose();
    else if (c.parked) c.park();
    else c.placed();
  }
}

// A pane of the layout a phone is stepping through, while another of its
// panes is the one on screen: its conversation is kept (what was read, where,
// and the draft) and not watched. It is let go of with the layout's view.
export function chatPark(st, p) {
  const c = convs.get(keyOf(st, p));
  if (c) { c.p = p; c.used = true; c.parked = true; }
}

// ---- the phone's list of sessions ----

const HOME = 'spandeck.home';
export function homeMode() { try { return localStorage.getItem(HOME) === 'stations' ? 'stations' : 'recent'; } catch (e) { return 'recent'; } }
export function homeSwitch() {
  const mode = homeMode();
  const pick = (to, label) => h('button', { type: 'button', class: mode === to ? 'on' : '', 'aria-pressed': String(mode === to), dataset: { keep: 'home:' + to },
    onclick: () => { try { localStorage.setItem(HOME, to); } catch (e) { /* this time only */ } env.update(); } }, label);
  return h('div', { class: 'chat-switch home-switch', role: 'group', 'aria-label': 'List the sessions' }, pick('recent', 'Recent'), pick('stations', 'By station'));
}

// Each station is asked for its sessions' titles: the owner's call, since a
// title is made from what was said. A station from before this is not asked
// again for a while, and its panes go by their names.
function loadTitles() {
  // Asked when the sessions on the list change, and every few seconds
  // besides: an agent names its session a while after it starts.
  const now = env.panes().map(x => `${x.st}/${x.p.id}/${x.p.session_id || ''}`).join(' ');
  if (now === titlesFor && Date.now() - titlesAt < 4000) return;
  titlesFor = now;
  titlesAt = Date.now();
  for (const st of env.onlineStations()) {
    if ((noTitles.get(st) || 0) > Date.now()) continue;
    env.api.on(st, 'pane.titles', {}).then((r) => {
      let changed = false;
      const got = r && r.titles && typeof r.titles === 'object' ? r.titles : {};
      for (const [id, t] of Object.entries(got)) {
        if (typeof t !== 'string' || !t || titles.get(`${st}/${id}`) === t) continue;
        titles.set(`${st}/${id}`, t.slice(0, 200));
        changed = true;
      }
      if (changed) env.update();
    }).catch(() => noTitles.set(st, Date.now() + 600000));
  }
}

const rowDoes = (p) => {
  const s = stateOf(p);
  // Held for the owner in its conversation: said short, so that it fits.
  if (s === 'needs_you' && p.asks) return asksWords(p);
  if (s === 'needs_you') return p.needs_reason ? 'needs you: ' + p.needs_reason : 'needs you';
  if (s === 'working') return 'working ' + since(p.state_since_ms);
  if (s === 'exited') return 'ended';
  if (s === 'error') return 'error' + (p.needs_reason ? ': ' + p.needs_reason : '');
  return `${STATE_LABEL[s] || s} ${since(p.state_since_ms)} ago`;
};

// One pane as a row of the list: its session's title when it has one, where
// it is and what it is doing, and a dot when it has said something not read.
export function sessionRow(st, p) {
  const title = titles.get(keyOf(st, p)) || p.name;
  const where = [st, p.project, rowDoes(p)].filter(Boolean).join(' · ');
  return h('a', { class: 'phone-row session-row' + (p.unread ? ' unread' : ''), href: env.paneUrl(st, p.id), dataset: { pane: p.id },
    'aria-label': `${title}, ${p.agent_name || p.agent}, ${where}${p.unread ? ', not read' : ''}` },
    dot(p), env.paneMark(p),
    h('div', { class: 'grow session-text' }, h('b', {}, title), h('div', { class: 'muted small' }, where), rapidLine(p)),
    p.unread ? h('span', { class: 'unread-dot', title: 'It has said something you have not read' }) : null,
    h('span', { 'aria-hidden': 'true' }, '›'));
}

// Every agent pane in the fleet, the one that changed last first.
export function recentRows() {
  loadTitles();
  const rows = env.panes().filter(x => x.p.agent !== 'shell').sort((a, b) => (b.p.state_since_ms || 0) - (a.p.state_since_ms || 0));
  return rows.length ? rows.map(x => sessionRow(x.st, x.p)) : [h('p', { class: 'muted' }, 'No agent is running. Start one below.')];
}

// A new session, as a sheet: which agent, where, and what to say first.
export function newSession() {
  const stations = env.stations(), up = env.onlineStations();
  if (!up.length) return toast('No station is answering', 'error');
  let lastAgent = null;
  try { lastAgent = localStorage.getItem('spandeck.newSession.agent'); } catch (e) { /* none */ }
  const agents = env.AGENTS.slice().sort((a, b) => (b[0] === lastAgent) - (a[0] === lastAgent));
  const S = { agent: agents[0][0], st: up.includes(env.api.station) ? env.api.station : up[0] };
  const box = dialog('New session', (close) => {
    const tiles = h('div', { class: 'tile-row', role: 'group', 'aria-label': 'Agent' });
    const chips = h('div', { class: 'tile-row', role: 'group', 'aria-label': 'Station' });
    const proj = h('select', { 'aria-label': 'Project' });
    const cwd = h('input', { placeholder: 'default: the project folder, or your home folder', 'aria-label': 'Folder' });
    const last = h('input', { type: 'checkbox', checked: env.pref('newPane.resumeLast', false) === true, style: { width: 'auto' } });
    last.addEventListener('change', () => env.setPref('newPane.resumeLast', last.checked));
    const lastNote = h('small', { class: 'muted' });
    const lastRow = h('div', {}, h('label', { class: 'row' }, last, 'Continue the last conversation in this folder'), lastNote);
    const trust = trustTick((q) => env.api.on(S.st, 'foldertrust.choice', q), () => ({ agent: S.agent, project: proj.value, cwd: cwd.value.trim() }));
    const hooks = hooksTick((q) => env.api.on(S.st, 'hookstrust.choice', q), () => ({ agent: S.agent }));
    const role = rolePick({ api: env.api, hasCap: env.hasCap, station: () => S.st, isAgent: () => S.agent !== 'shell' });
    const first = h('textarea', { rows: 3, class: 'chat-first', placeholder: 'Optional: what to say first', 'aria-label': 'First message' });
    const firstRow = h('label', { class: 'field' }, h('span', {}, 'First message'), first);
    let asked = 0, canContinue = true, timer = null;
    const ask = async () => {
      const n = ++asked, agent = S.agent !== 'shell';
      trust.refresh();
      hooks.refresh();
      role.refresh();
      lastRow.hidden = !(agent && canContinue);
      firstRow.hidden = !agent;
      if (!agent || !canContinue) return;
      lastNote.textContent = '';
      try {
        const r = await env.api.on(S.st, 'pane.last_session', { agent: S.agent, project: proj.value || undefined, cwd: cwd.value.trim() || undefined });
        if (n === asked) lastNote.textContent = env.lastSessionNote(r, env.AGENTS.find(([v]) => v === S.agent)[1]);
      } catch (e) { if (n === asked && (e.code === 'not_found' || /method pane\.last_session/.test(e.message || ''))) { canContinue = false; lastRow.hidden = true; } }
    };
    const draw = () => {
      tiles.replaceChildren(...agents.map(([v, label]) => h('button', { type: 'button', class: 'tile-pick' + (S.agent === v ? ' on' : ''), 'aria-pressed': String(S.agent === v), onclick: () => { S.agent = v; draw(); ask(); } }, env.agentMark(v), label)));
      chips.replaceChildren(...stations.map((s) => {
        const on = s.state === 'online';
        return h('button', { type: 'button', class: 'tile-pick station' + (S.st === s.station ? ' on' : ''), disabled: !on, 'aria-pressed': String(S.st === s.station), title: on ? '' : `${s.station} is not answering`,
          onclick: () => { S.st = s.station; projects(); draw(); ask(); } }, s.station, on ? null : h('span', { class: 'muted small' }, ' · away'));
      }));
    };
    const projects = () => proj.replaceChildren(h('option', { value: '' }, '(no project)'), ...env.projects(S.st).map(pr => h('option', { value: pr.name }, pr.name)));
    proj.addEventListener('change', ask);
    cwd.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(ask, 350); });
    projects();
    draw();
    ask();
    const start = async () => {
      clearTimeout(timer);
      const agent = S.agent !== 'shell', resume = agent && canContinue && last.checked;
      const name = env.freeName(S.agent, env.panesOf(S.st).filter(x => !x.exited && (x.project || '') === proj.value).map(x => x.name));
      const pane = await env.rpc(S.st, 'pane.spawn', { agent: S.agent, name, project: proj.value || undefined, cwd: cwd.value.trim() || undefined,
        trust_folder: trust.value(), trust_hooks: hooks.value(), resume_last: resume || undefined, prompt: agent && first.value.trim() ? first.value.trim() : undefined, role: role.value() });
      if (role.value()) toast(`Started ${pane.name}. It is being sent its role: ${role.title() || role.value()}`);
      try { localStorage.setItem('spandeck.newSession.agent', S.agent); } catch (e) { /* not kept */ }
      close();
      if (resume && !pane.resumed) toast('No saved conversation to continue here: a new one was started');
      env.go(env.paneUrl(S.st, pane.id));
    };
    return h('form', { class: 'new-session-form', onsubmit: (e) => { e.preventDefault(); start().catch(() => {}); } },
      h('h3', {}, 'Agent'), tiles, h('h3', {}, 'Station'), chips,
      h('label', { class: 'field' }, h('span', {}, 'Project'), proj), h('label', { class: 'field' }, h('span', {}, 'Folder'), cwd),
      role.row, lastRow, trust.row, hooks.row, firstRow,
      h('div', { class: 'row end sheet-foot' }, h('button', { type: 'button', onclick: close }, 'Cancel'), h('button', { class: 'primary', type: 'submit' }, 'Start')));
  });
  box.body.parentNode.classList.add('sheet');
}
