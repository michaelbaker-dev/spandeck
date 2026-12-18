// The workflow diagram connects agent panes and assigns project roles.
//
// A box is one of the project's agent panes, and one more is the owner. A
// line says who may hand work to whom; the station keeps the record in the
// project's file and refuses an agent's message that no line allows
// (core/src/workflow.rs). It is a diagram of what there is, not a drawing
// tool: boxes are placed for the owner, and the only things made are lines.
// Under it the same lines are a list, which is the whole of it on a phone.
//
// And the workflow as it is being used (from a review of 0.4.39, the same
// day: "who has the work, verdicts, rounds"): a strip of words over the
// diagram and over Watch, and the line last used lit on the drawing. It is
// what the station counted (`live` in `workflow.get`) and is only read
// here, but for one thing (the owner's decision, the same day): where a
// review line is stopped at its limit, the strip offers "Allow 1 more
// round" and a menu of other numbers (`workflow.allow`, the owner's
// alone). A name and a verdict are an agent's words, and are put in as
// text.
import { h, dialog, toast, showMenu } from './ui.js';

const SHAPES = [['pair', 'Builder and reviewer'], ['pipeline', 'Plan, build, review'], ['lead', 'Lead and workers'], ['free', 'Free']];
const KINDS = [['hand', 'One-way', 'hands work to'], ['both', 'Two-way', 'talks with'], ['review', 'Review', 'is reviewed by']];
const shapeName = (s) => (SHAPES.find(x => x[0] === s) || [s, s])[1];
// Boxes stand from left to right in the order of the panes they were
// opened from (a layout's, or Watch's rows), on two rows by turns where
// there are three or more, with the owner under them. A line that would
// run through a third box bends round it.
const BOX = { w: 170, h: 72 };

// What each project's workflow was when last asked, for the button that
// says it in a few words.
const seen = new Map();
const key = (st, project) => `${st}/${project}`;
function ask(ctx, st, project) {
  const k = key(st, project), c = seen.get(k) || {};
  if (c.asking) return c.asking;
  c.asking = ctx.api.on(st, 'workflow.get', { project }).then((v) => { seen.set(k, { v, at: Date.now() }); return v; }, (e) => { seen.set(k, { v: null, at: Date.now() }); throw e; });
  seen.set(k, c);
  return c.asking;
}
export function workflowChanged(st, project) { if (project) seen.delete(key(st, project)); else for (const k of [...seen.keys()]) if (k.startsWith(st + '/')) seen.delete(k); }
// Asked once more after an answer that is on its way: that one may be older
// than what has just happened.
function askAgain(ctx, st, project) {
  const c = seen.get(key(st, project)), go = () => ask(ctx, st, project);
  return c?.asking ? c.asking.then(go, go) : go();
}
// The projects whose button is to be drawn again soon (workflowButton).
const due = new Map();
// Diagrams that are open, to be told when their project's workflow is used.
const watchers = new Set();
// A message passed along a line of a project's workflow at this page's
// station (its event `workflow.passed`), or a round ran over its minutes.
export function workflowPassed(ctx, st, project) {
  if (!project || !seen.has(key(st, project))) return;
  askAgain(ctx, st, project).then(() => { for (const f of watchers) f(st, project); ctx.update(); }, () => {});
}

// How long ago, by the station's own clock: `live.now` is its clock when it
// answered, and `c.at` this page's when the answer came.
const msSince = (c, at) => Math.max(0, (c.v.live.now - at) + (Date.now() - c.at));
const since = (c, at) => { const sec = Math.round(msSince(c, at) / 1000); return sec < 60 ? `${sec}s` : sec < 3600 ? `${Math.floor(sec / 60)} min` : `${Math.floor(sec / 3600)}h ${Math.floor((sec % 3600) / 60)}m`; };
// The line a message last passed along.
const lastUsed = (live) => (live?.lines || []).reduce((m, l) => (l.at && (!m || l.at > m.at) ? l : m), null);

// The owner allows a stopped review line more rounds in the count it is in
// (`workflow.allow`): the workflow itself is not changed. Then the strip
// and an open diagram are brought up to date, as when a message passes.
const ALLOW = [2, 3, 5, 10, 20];
const rounds = (n) => `${n} more ${n === 1 ? 'round' : 'rounds'}`;
function allow(ctx, st, project, l, n) {
  return ctx.rpc(st, 'workflow.allow', { project, from: l.from, to: l.to, rounds: n }).then(() => {
    toast(`Allowed ${rounds(n)} from ${l.from} to ${l.to}.`);
    return askAgain(ctx, st, project).then(() => { for (const f of watchers) f(st, project); ctx.update(); }, () => {});
  }, () => { /* the call has said why */ });
}
function allowButtons(ctx, st, project, l) {
  return h('span', { class: 'wf-allow' },
    h('button', { type: 'button', class: 'mini wf-allow-one', onclick: () => allow(ctx, st, project, l, 1) }, 'Allow 1 more round'),
    h('button', { type: 'button', class: 'mini wf-allow-more', 'aria-haspopup': 'menu', title: `Allow ${l.from} and ${l.to} another number of rounds`, onclick: (e) => { const r = e.currentTarget.getBoundingClientRect(); showMenu(r.left, r.bottom + 2, [{ title: `More rounds from ${l.from} to ${l.to}` }, ...ALLOW.map(n => ({ label: `Allow ${rounds(n)}`, action: () => allow(ctx, st, project, l, n) })), { note: 'For the job they are on. The workflow keeps its own number.' }]); } }, 'More…'));
}

// The workflow as it is being used, in words: who was last handed work; for
// each review line its round, whether it waits for its answer and for how
// long, and whether it is at its limit; and the last verdict. Read only,
// but for "allow more rounds" on a line that is stopped, where the station
// has that call (`act`: {ctx, st, project}).
// Every word here that is an agent's (a name, a verdict) is put in as text.
function strip(c, act) {
  const v = c?.v, live = v?.live, w = v?.workflow;
  if (!w || !live) return null;
  const has = live.has, rows = [];
  rows.push(h('div', { class: 'wf-strip-row wf-turn' }, has
    ? [h('span', { class: 'wf-dot', 'aria-hidden': 'true' }), h('b', {}, has.name), h('span', {}, 'has the work'), h('span', { class: 'muted' }, `from ${has.from}, ${since(c, has.at)} ago`)]
    : h('span', { class: 'muted' }, 'Nothing has passed along a line since the workflow was saved.')));
  for (const l of live.lines || []) {
    if (l.kind !== 'review' || (!l.round && !l.stopped && !l.again)) continue;
    // `limit`: the workflow's number and what was allowed on top of it.
    const limit = l.limit ?? w.rounds, job = l.again ? `a new job from ${l.again.by === 'you' ? 'you' : l.again.by}` : '';
    const parts = l.round || l.stopped
      ? [h('b', {}, `Round ${l.round}${limit ? ` of ${limit}` : ''}`), h('span', { class: 'muted' }, `${l.from} to ${l.to}${l.more ? ` · ${l.more} more allowed by you` : ''}${job ? ` · counted since ${job}` : ''}`)]
      : [h('b', {}, 'No round yet'), h('span', { class: 'muted wf-again' }, `${l.from} to ${l.to} · the count started again ${since(c, l.again.at)} ago, with ${job}`)];
    if (l.open_since) parts.push(h('span', {}, `${l.to} is to answer`), h('span', { class: 'muted' }, w.minutes ? `${Math.floor(msSince(c, l.open_since) / 60000)} of ${w.minutes} min` : `for ${since(c, l.open_since)}`));
    if (l.stopped) {
      const can = act && act.ctx.hasCap(act.st, 'workflow_allow');
      parts.push(h('span', { class: 'wf-stopped' }, l.stopped === 'minutes' ? `Stopped: a round ran over its ${w.minutes} min.` : 'Stopped: the rounds are done.'),
        h('span', { class: 'muted' }, `Nothing more goes to ${l.to} for review until you give ${l.from} a new job (write to ${l.from})${can ? ' or allow more rounds' : ''}.`),
        can ? allowButtons(act.ctx, act.st, act.project, l) : null);
    }
    rows.push(h('div', { class: 'wf-strip-row wf-round' + (l.stopped ? ' stopped' : ''), dataset: { line: `${l.from}>${l.to}` } }, parts.filter(Boolean)));
    if (l.verdict) rows.push(h('div', { class: 'wf-strip-row wf-verdict' },
      h('span', { class: 'muted' }, `Last verdict, ${l.verdict.by} to ${l.from}, ${since(c, l.verdict.at)} ago:`),
      h('span', { class: 'wf-verdict-text', title: l.verdict.text || '' }, l.verdict.text ?? '(the message is no longer kept)')));
  }
  return h('div', { class: 'workflow-strip', role: 'group', 'aria-label': `The workflow of ${v.project} as it is being used` }, rows);
}
// The strip for Watch, from what the button last asked.
export function workflowStrip(ctx, st, project) { return ctx.hasCap(st, 'workflow') ? strip(seen.get(key(st, project)), { ctx, st, project }) : null; }

// The button on a project's layout and over its Watch: the workflow in a
// few words, and the way to the diagram.
export function workflowButton(ctx, st, project, order) {
  if (!ctx.hasCap(st, 'workflow')) return null;
  const c = seen.get(key(st, project));
  // Asked again after 20 seconds; after 5 where the station counts what
  // passes (a station other than this page's sends it no event). The page
  // is drawn again for an answer that says something new, or while a round
  // waits for its answer (its minutes are counted on the strip).
  const said = (v) => JSON.stringify([v?.workflow, v?.panes, v?.problem, v?.live?.has, v?.live?.lines]);
  if (!c || (!c.asking && Date.now() - c.at > (c.v?.live ? 5000 : 20000))) { const was = said(c?.v); ask(ctx, st, project).then((v) => { if (said(v) !== was || v?.live?.lines?.some(l => l.open_since)) ctx.update(); }, () => {}); }
  // While a button whose workflow is counted is on the page, the page is
  // drawn again five seconds on, which asks again: one timer a project,
  // and none once the button is gone.
  const k = key(st, project);
  if (c?.v?.live && !due.has(k)) due.set(k, setTimeout(() => { due.delete(k); ctx.update(); }, 5200));
  const w = c?.v?.workflow, live = c?.v?.live, stopped = live?.lines?.find(l => l.stopped);
  const now = stopped ? ` · stopped: ${stopped.from} to ${stopped.to}` : live?.has ? ` · ${live.has.name} has the work` : '';
  const says = !c?.v ? '' : !w ? 'not set' : `${shapeName(w.shape)}${w.line?.length ? ` · ${w.line.length} ${w.line.length === 1 ? 'line' : 'lines'}` : ''}${w.writer ? ` · ${w.writer} writes` : ''}${now}`;
  return h('button', { type: 'button', class: 'toggle workflow-btn' + (w ? ' on' : '') + (stopped ? ' stopped' : ''), title: 'Who hands work to whom in this project: roles, lines between agents, review rounds and your sign-off', onclick: () => workflowPanel(ctx, st, project, order) },
    'Workflow', says ? h('span', { class: 'workflow-says' }, says) : null);
}

// The lines a shape starts with, from the agents there are and their roles.
function preset(shape, names, roleOf) {
  const by = (r) => names.find(n => roleOf(n) === r);
  // Two different agents, whichever of the two roles is given: with a
  // critic first and no builder, both were the critic, and "critic is
  // reviewed by critic" could not be saved (found in a review of 0.4.39).
  const said = by('critic'), builder = by('builder') || names.find(n => n !== said), critic = said || names.find(n => n !== builder);
  if (shape === 'free' || names.length < 2) return { shape, line: [] };
  if (shape === 'pair') return { shape, writer: builder, rounds: 3, line: [{ from: builder, to: critic, kind: 'review' }, { from: critic, to: 'you', kind: 'hand' }] };
  if (shape === 'lead') return { shape, writer: names[0], line: names.slice(1).map(n => ({ from: names[0], to: n, kind: 'both' })) };
  // A chain in the order the roles are worked in, then the names.
  const rank = (n) => { const i = ['planner', 'architect', 'builder', 'critic', 'tester', 'user'].indexOf(roleOf(n) || ''); return i < 0 ? 99 : i; };
  const order = [...names].sort((a, b) => rank(a) - rank(b));
  const line = order.slice(1).map((n, i) => ({ from: order[i], to: n, kind: order[i] === builder && n === critic ? 'review' : 'hand' }));
  line.push({ from: order[order.length - 1], to: 'you', kind: 'hand' });
  return { shape, writer: builder, rounds: 3, line };
}

export function workflowPanel(ctx, st, project, order) {
  let w = { shape: 'free', line: [] }, panes = [], chosen = -1, armed = null, drag = null, dirty = false, problem = '', stop = () => {};
  dialog(`Workflow for ${project}`, (close, body) => {
    let expected;
    const root = h('div', { class: 'workflow' }, h('p', { class: 'muted' }, 'Asking the station…'));
    // `order` says how the panes stand where the diagram was opened: a
    // function that gives a layout's names from the left (an agent it does
    // not name comes after), or 'name' for Watch, whose rows are by name.
    const names = () => {
      const all = panes.filter(p => !p.helper).map(p => p.name);
      if (order === 'name') return [...all].sort((a, b) => a.localeCompare(b));
      const o = (typeof order === 'function' ? order() : order) || [];
      const rank = (n) => { const i = o.indexOf(n); return i < 0 ? o.length + all.indexOf(n) : i; };
      return [...all].sort((a, b) => rank(a) - rank(b));
    };
    const roleOf = (n) => panes.find(p => p.name === n)?.role;
    const boxes = () => [...names(), 'you'];
    // Saved shapes use positions, never a project's names or check command.
    const templateKey = 'spandeck.workflow.templates.v1';
    function templates() {
      try {
        const list = JSON.parse(localStorage.getItem(templateKey) || '[]');
        return Array.isArray(list) ? list.filter(t => t && typeof t.name === 'string' && Array.isArray(t.line)) : [];
      } catch { return []; }
    }
    function storeTemplates(list) {
      try { localStorage.setItem(templateKey, JSON.stringify(list)); draw(); }
      catch { toast('This browser could not save the templates.', 'error'); }
    }
    function remember() {
      if (!numbersValid()) return;
      const name = prompt('Name this template on this device. Agents are assigned by position. The check command stays with the project.')?.trim();
      if (!name) return;
      const list = templates();
      if (list.some(t => t.name === name) && !confirm('Replace the template ' + name + '?')) return;
      const ns = names();
      const slot = n => n === 'you' ? -1 : ns.indexOf(n);
      if (w.line.some(l => [l.from, l.to].some(n => n !== 'you' && !ns.includes(n))) || (w.writer && !ns.includes(w.writer))) {
        return toast('Remove missing agents before saving a template.', 'error');
      }
      const template = { name, shape: w.shape, count: ns.length, rounds: w.rounds, minutes: w.minutes,
        writer: w.writer ? slot(w.writer) : null,
        line: w.line.map(l => ({ from: slot(l.from), to: slot(l.to), kind: l.kind })) };
      storeTemplates([...list.filter(t => t.name !== name), template]);
    }
    function applyTemplate(t) {
      const ns = names(), name = i => i === -1 ? 'you' : ns[i];
      if (ns.length < t.count) return toast('This template needs ' + t.count + ' agents.', 'error');
      if (dirty && !confirm('Replace your unsaved diagram with this template?')) return;
      w = { shape: t.shape, rounds: t.rounds, minutes: t.minutes, check: w.check,
        writer: t.writer == null ? undefined : name(t.writer),
        line: t.line.map(l => ({ from: name(l.from), to: name(l.to), kind: l.kind })) };
      chosen = -1;
      armed = null;
      touch();
    }
    function numbersValid() {
      return [...root.querySelectorAll('input[type=number]')].every(input => input.reportValidity());
    }
    const TOP = 14, GAP = 34;
    const size = () => { const m = names().length, two = m >= 3; return { W: Math.max(760, 32 + m * (BOX.w + 24)), H: TOP + BOX.h + (two ? GAP + BOX.h : 0) + 64 + BOX.h + TOP, m, two }; };
    const at = (name) => {
      const { W, H, m, two } = size();
      if (name === 'you') return { x: Math.round(W / 2 - BOX.w / 2), y: H - BOX.h - TOP };
      const i = names().indexOf(name);
      return { x: Math.round(16 + (i + 0.5) * (W - 32) / Math.max(m, 1) - BOX.w / 2), y: two && i % 2 ? TOP + BOX.h + GAP : TOP };
    };
    const mid = (n) => { const p = at(n); return { x: p.x + BOX.w / 2, y: p.y + BOX.h / 2 }; };
    // Where the line from a box's middle toward another leaves the box.
    const edge = (a, b) => { const dx = b.x - a.x, dy = b.y - a.y, t = Math.min(dx ? (BOX.w / 2 + 4) / Math.abs(dx) : 9, dy ? (BOX.h / 2 + 4) / Math.abs(dy) : 9); return { x: a.x + dx * t, y: a.y + dy * t }; };
    // The way a line goes from one box to another: straight where nothing
    // is in the way, and bent round a box that is.
    const route = (from, to) => {
      const A = mid(from), B = mid(to), { H } = size();
      const others = boxes().filter(n => n !== from && n !== to).map(at);
      const inBox = (q) => others.some(o => q.x > o.x - 8 && q.x < o.x + BOX.w + 8 && q.y > o.y - 8 && q.y < o.y + BOX.h + 8);
      const len = Math.hypot(B.x - A.x, B.y - A.y) || 1, nx = -(B.y - A.y) / len, ny = (B.x - A.x) / len;
      for (const off of [0, 70, -70, 120, -120, 180, -180, 250, -250]) {
        const C = { x: (A.x + B.x) / 2 + nx * off, y: (A.y + B.y) / 2 + ny * off };
        const a = edge(A, off ? C : B), b = edge(B, off ? C : A);
        const pt = (t) => ({ x: (1 - t) * (1 - t) * a.x + 2 * (1 - t) * t * C.x + t * t * b.x, y: (1 - t) * (1 - t) * a.y + 2 * (1 - t) * t * C.y + t * t * b.y });
        let clear = true;
        for (let k = 1; k < 32 && clear; k++) { const q = off ? pt(k / 32) : { x: a.x + (b.x - a.x) * k / 32, y: a.y + (b.y - a.y) * k / 32 }; if (inBox(q) || q.y < 3 || q.y > H - 3) clear = false; }
        if (!clear && off !== -250) continue;
        const half = off ? pt(0.5) : { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
        // How far it reaches: the last bend is taken even when it leaves
        // the drawing, and the drawing is then made to hold it.
        const reach = { x0: Math.min(a.x, b.x), y0: Math.min(a.y, b.y), x1: Math.max(a.x, b.x), y1: Math.max(a.y, b.y) };
        if (off) for (let k = 1; k < 32; k++) { const q = pt(k / 32); reach.x0 = Math.min(reach.x0, q.x); reach.y0 = Math.min(reach.y0, q.y); reach.x1 = Math.max(reach.x1, q.x); reach.y1 = Math.max(reach.y1, q.y); }
        return { reach, d: off ? `M${a.x.toFixed(1)} ${a.y.toFixed(1)} Q${C.x.toFixed(1)} ${C.y.toFixed(1)} ${b.x.toFixed(1)} ${b.y.toFixed(1)}` : `M${a.x.toFixed(1)} ${a.y.toFixed(1)} L${b.x.toFixed(1)} ${b.y.toFixed(1)}`, half };
      }
    };
    const between = (a, b) => w.line.findIndex(l => (l.from === a && l.to === b) || (l.from === b && l.to === a));
    const touch = () => { dirty = true; draw(); };
    const join = (a, b) => {
      if (a === b) return;
      const i = between(a, b);
      if (i >= 0) chosen = i; else { w.line.push({ from: a, to: b, kind: b === 'you' || a === 'you' ? 'hand' : 'both' }); chosen = w.line.length - 1; if (w.shape === 'free') w.shape = 'pair'; }
      armed = null;
      touch();
    };
    const says = (l) => `${l.from} ${KINDS.find(k => k[0] === l.kind)[2]} ${l.to}`;

    const svg = (tag, attrs) => { const el = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v); return el; };
    // A running agent is the station's word (workflow.get), not this page's
    // list of panes: a pane started a moment ago is in the first before
    // the second, and its role could not be pressed.
    const picture = () => {
      const all = boxes(), { W, H } = size();
      // The drawing holds every line whole, with its arrowhead and its
      // word: with ten agents six lines bent out of the top, by up to
      // 95px, and were cut off there (found in a review of 0.4.39). `ox`
      // and `oy` are how far the boxes are moved to make the room.
      const routes = w.line.map(l => (all.includes(l.from) && all.includes(l.to) ? route(l.from, l.to) : null));
      const far = routes.filter(Boolean).reduce((m, r) => ({ x0: Math.min(m.x0, r.reach.x0 - 14), y0: Math.min(m.y0, r.reach.y0 - 22), x1: Math.max(m.x1, r.reach.x1 + 14), y1: Math.max(m.y1, r.reach.y1 + 14) }), { x0: 0, y0: 0, x1: W, y1: H });
      const ox = Math.ceil(-far.x0), oy = Math.ceil(-far.y0), FW = Math.ceil(far.x1) + ox, FH = Math.ceil(far.y1) + oy;
      const art = svg('svg', { class: 'workflow-lines', width: FW, height: FH, viewBox: `${-ox} ${-oy} ${FW} ${FH}`, 'aria-hidden': 'true' });
      const defs = svg('defs', {});
      for (const k of ['hand', 'both', 'review', 'on', 'lit', 'stopped']) { const m = svg('marker', { id: 'wf-head-' + k, orient: 'auto-start-reverse', markerUnits: 'userSpaceOnUse', markerWidth: 10, markerHeight: 10, refX: 9, refY: 5 }); m.append(svg('path', { d: 'M0 0 L10 5 L0 10 Z', class: 'wf-head ' + k })); defs.append(m); }
      art.append(defs);
      w.line.forEach((l, i) => {
        const r = routes[i], k = i === chosen ? 'on' : l.kind;
        if (!r) return;
        const line = svg('path', { d: r.d, 'data-from': l.from, 'data-to': l.to, 'data-i': i, class: `wf-line ${l.kind}` + (i === chosen ? ' on' : ''), 'marker-end': `url(#wf-head-${k})` });
        if (l.kind !== 'hand') line.setAttribute('marker-start', `url(#wf-head-${k})`);
        // A wider line nobody sees, to press.
        const hit = svg('path', { d: r.d, class: 'wf-hit' });
        hit.addEventListener('click', () => { chosen = i; draw(); });
        art.append(line, hit);
        if (l.kind === 'review') { const t = svg('text', { x: r.half.x, y: r.half.y - 6, class: 'wf-word', 'text-anchor': 'middle' }); t.textContent = 'review'; art.append(t); }
      });
      const rubber = svg('line', { class: 'wf-line rubber', x1: 0, y1: 0, x2: 0, y2: 0, visibility: 'hidden' });
      art.append(rubber);
      const stage = h('div', { class: 'workflow-stage', style: { width: FW + 'px', height: FH + 'px' } }, art);
      const point = (e) => { const r = stage.getBoundingClientRect(); return { x: e.clientX - r.left - ox, y: e.clientY - r.top - oy }; };
      for (const n of all) {
        const p = at(n), pane = panes.find(x => x.name === n), live = pane?.running && pane.pane ? { ...(ctx.findPane(st, pane.pane) || { agent: 'agent' }), id: pane.pane, name: pane.name, role: pane.role || undefined } : null;
        const box = h('div', { class: 'workflow-box' + (n === 'you' ? ' you' : '') + (armed === n ? ' armed' : '') + (w.writer === n ? ' writer' : ''), dataset: { box: n }, style: { left: p.x + ox + 'px', top: p.y + oy + 'px', width: BOX.w + 'px', height: BOX.h + 'px' }, tabIndex: 0, role: 'button',
          'aria-label': n === 'you' ? 'You, the owner. Press, then press an agent, to connect them' : `${n}${pane?.role ? ', ' + pane.role : ''}. Press, then press another box, to connect them`,
          // (A key pressed on the role inside the box is the role's own.)
          onkeydown: (e) => { if (e.target !== e.currentTarget) return; if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (armed && armed !== n) join(armed, n); else { armed = armed === n ? null : n; draw(); } } } },
          h('b', { title: n === 'you' ? '' : n }, n === 'you' ? 'You' : n),
          n === 'you' ? h('span', { class: 'muted small' }, 'sign off before any push')
            : live && ctx.canGiveRole(st, live) ? h('button', { type: 'button', class: 'chip role-chip' + (pane.role ? '' : ' none'), dataset: { role: n }, 'aria-haspopup': 'menu', 'aria-label': `${n}'s role: ${pane.role || 'none'}. Change it`, onpointerdown: (e) => e.stopPropagation(), onpointerup: (e) => e.stopPropagation(), onkeydown: (e) => e.stopPropagation(), onclick: (e) => { e.stopPropagation(); ctx.roleMenu(e, st, live, load); } }, (pane.role || 'role') + ' ▾')
            : h('span', { class: 'chip' }, pane?.role || 'no role'),
          n !== 'you' ? h('span', { class: 'muted small' }, w.writer === n ? 'the writer' : pane?.running ? '' : 'not running') : null);
        box.addEventListener('pointerdown', (e) => { if (e.button) return; drag = { from: n, start: point(e), moved: false }; box.setPointerCapture?.(e.pointerId); });
        box.addEventListener('pointermove', (e) => {
          if (!drag || drag.from !== n) return;
          const q = point(e), m = mid(n);
          if (Math.hypot(q.x - drag.start.x, q.y - drag.start.y) > 6) drag.moved = true;
          if (drag.moved) { for (const [k, v] of Object.entries({ x1: m.x, y1: m.y, x2: q.x, y2: q.y, visibility: 'visible' })) rubber.setAttribute(k, v); }
        });
        box.addEventListener('pointerup', (e) => {
          if (!drag || drag.from !== n) return;
          const d = drag; drag = null; rubber.setAttribute('visibility', 'hidden');
          box.releasePointerCapture?.(e.pointerId);
          const over = document.elementFromPoint(e.clientX, e.clientY)?.closest?.('[data-box]')?.dataset.box;
          if (d.moved && over && over !== n) return join(n, over);
          if (d.moved) return;
          // A press and no drag: the first of two presses, or the second.
          if (armed && armed !== n) join(armed, n); else { armed = armed === n ? null : n; draw(); }
        });
        stage.append(box);
      }
      return h('div', { class: 'workflow-scroll' }, stage);
    };

    const lineRow = (l, i) => h('div', { class: 'workflow-row' + (i === chosen ? ' on' : ''), onclick: () => { if (chosen !== i) { chosen = i; draw(); } } },
      h('b', {}, l.from),
      h('select', { 'aria-label': `The line from ${l.from} to ${l.to}`, onchange: (e) => { l.kind = e.target.value; touch(); }, onclick: (e) => e.stopPropagation() }, KINDS.map(([k, , verb]) => h('option', { value: k, selected: k === l.kind }, verb))),
      h('b', {}, l.to),
      h('span', { class: 'chip wf-row-live', hidden: true }),
      h('span', { class: 'grow' }),
      l.kind === 'both' ? null : h('button', { type: 'button', class: 'mini', title: 'Turn it round', onclick: (e) => { e.stopPropagation(); [l.from, l.to] = [l.to, l.from]; touch(); } }, 'Turn round'),
      h('button', { type: 'button', class: 'mini danger', 'aria-label': `Remove the line: ${says(l)}`, onclick: (e) => { e.stopPropagation(); w.line.splice(i, 1); chosen = -1; touch(); } }, 'Remove'));
    const addRow = () => {
      const opt = (sel) => boxes().map(n => h('option', { value: n, selected: n === sel }, n));
      const a = h('select', { 'aria-label': 'From' }, opt(boxes()[0])), b = h('select', { 'aria-label': 'To' }, opt(boxes()[1]));
      return h('div', { class: 'workflow-row add' }, h('span', { class: 'muted' }, 'Add a line from'), a, h('span', { class: 'muted' }, 'to'), b,
        h('button', { type: 'button', class: 'mini', onclick: () => { if (a.value === b.value) return toast('A line joins two different boxes.', 'error'); join(a.value, b.value); } }, 'Add'));
    };
    const num = (label, k, hint) => h('label', { class: 'field' }, h('span', {}, label), h('input', { type: 'number', min: 1, max: 99, inputmode: 'numeric', placeholder: hint, value: w[k] ?? '', oninput: (e) => { if (e.target.value === '') delete w[k]; else w[k] = e.target.valueAsNumber; dirty = true; } }));

    const save = async () => {
      if (!numbersValid()) return;
      const body = { shape: w.shape, line: w.line };
      for (const k of ['writer', 'rounds', 'minutes', 'check']) if (w[k]) body[k] = w[k];
      const v = await ctx.rpc(st, 'workflow.set', { project, expected, workflow: body });
      workflowChanged(st, project);
      dirty = false;
      close(true);
      toast(v.changed === false ? 'Nothing was changed.' : `Saved the workflow for ${project}${v.told?.length ? `; ${v.told.join(', ')} ${v.told.length === 1 ? 'was' : 'were'} told` : ''}.`);
      ctx.update();
    };
    const clear = async () => { await ctx.rpc(st, 'workflow.set', { project, expected, workflow: null }); workflowChanged(st, project); dirty = false; close(true); toast(`${project} has no workflow now: its agents may write to each other freely.`); ctx.update(); };

    function draw() {
      const ns = names(), enforced = w.shape !== 'free' && w.line.length > 0, counted = enforced && w.line.some(l => l.kind === 'review');
      // Drawn anew at every change: where the diagram was scrolled to and
      // which box or role had the keys are kept (pressing a box at the
      // right put the diagram back at its left, found in a review of 0.4.39).
      const was = root.querySelector('.workflow-scroll'), place = was ? [was.scrollLeft, was.scrollTop] : null;
      const had = root.contains(document.activeElement) ? document.activeElement : null;
      const keys = had?.dataset?.role ? `[data-role="${CSS.escape(had.dataset.role)}"]` : had?.dataset?.box ? `[data-box="${CSS.escape(had.dataset.box)}"]` : null;
      root.replaceChildren(...[
        problem ? h('p', { class: 'warn-text' }, `The workflow in the project's file could not be used: ${problem}`) : null,
        h('div', { class: 'workflow-shapes' }, h('span', { class: 'muted' }, 'Start from'),
          SHAPES.map(([k, label]) => h('button', { type: 'button', class: 'mini' + (w.shape === k ? ' on' : ''), 'aria-pressed': String(w.shape === k), onclick: () => { const keep = { minutes: w.minutes, check: w.check }; w = { ...keep, ...preset(k, ns, roleOf) }; chosen = -1; armed = null; touch(); } }, label))),
        ns.length < 2 ? null : h('div', { class: 'workflow-shapes workflow-templates' },
          h('button', { type: 'button', class: 'mini', onclick: remember }, 'Save template…'),
          templates().map(t => h('span', { class: 'row' },
            h('button', { type: 'button', class: 'mini', onclick: () => applyTemplate(t) }, t.name + ' (' + t.count + ')'),
            h('button', { type: 'button', class: 'mini', 'aria-label': 'Delete template ' + t.name, onclick: () => {
              if (confirm('Delete the template ' + t.name + '?')) storeTemplates(templates().filter(item => item.name !== t.name));
            } }, '×')))),
        ns.length < 2 ? h('p', { class: 'muted' }, ns.length ? `${ns[0]} is the only agent in ${project}: a workflow is between two or more. Start another agent in the project.` : `No agent is running in ${project}, and its file defines none.`) : null,
        ns.length < 2 ? null : h('p', { class: 'muted small workflow-how' }, armed ? `Now press the box ${armed} should be joined to.` : 'A box is one of the project\'s agents. Drag from a box to another to join them, or press one and then the other. Press a line, or its row below, to change it. Press a role to give the agent another.'),
        h('div', { class: 'workflow-strip-slot' }),
        picture(),
        h('div', { class: 'workflow-list' }, w.line.length ? w.line.map(lineRow) : h('p', { class: 'muted' }, 'No lines: every agent of the project may write to every other.'), ns.length > 1 ? addRow() : null),
        h('p', { class: 'small ' + (enforced ? 'workflow-held' : 'muted') }, enforced
          ? 'Held to by the station: an agent\'s message to another agent of this project is delivered only along a line. Anyone may always write to you.'
          : 'Nothing is held to: with no lines, or as Free, agents write to each other as they do without a workflow.'),
        h('div', { class: 'workflow-limits' },
          h('label', { class: 'field' }, h('span', {}, 'The one writer'), h('select', { onchange: (e) => { if (e.target.value) w.writer = e.target.value; else delete w.writer; touch(); } }, h('option', { value: '' }, '(not said)'), ns.map(n => h('option', { value: n, selected: n === w.writer }, n)))),
          num('Review rounds', 'rounds', 'no limit'), num('Minutes a round', 'minutes', 'no limit'),
          h('label', { class: 'field grow' }, h('span', {}, 'Must pass before a stage moves on'), h('input', { class: 'mono', maxlength: 400, placeholder: 'a command, such as your tests', value: w.check || '', oninput: (e) => { if (e.target.value.trim()) w.check = e.target.value.trim(); else delete w.check; dirty = true; } }))),
        h('p', { class: 'muted small workflow-told' }, (counted
          ? 'The station counts the review rounds along a review line and times each one: a round is work handed for review and the answer to it. After the last round, or once a round has run over its minutes, it hands nothing more on for review along that line and tells you; the answer to work already handed over is still delivered. The rounds are a job\'s: the count starts again when you write to the agent whose work is reviewed, when an agent that is not one of its reviewers gives it a task, and when you save a change here. You can also allow a stopped line more rounds, where the workflow is shown. Neither agent on a review line can start its count again or allow itself more. '
          : 'The rounds and the minutes are counted by the station along a review line that is held to. What is drawn here has none, so they are only told to the agents. ')
          + 'The writer is told to the agents and not held to. Of the command they are told only that there is one, and to ask you for it: its text stays with you and the project\'s file, and it is never run.'),
        h('div', { class: 'row end' },
          seen.get(key(st, project))?.v?.workflow ? h('button', { type: 'button', class: 'danger', onclick: () => clear().catch(() => { /* the call has said why (one error, not two) */ }) }, 'Remove the workflow') : null,
          h('span', { class: 'grow' }),
          h('button', { type: 'button', onclick: () => close() }, 'Cancel'),
          h('button', { type: 'button', class: 'primary', onclick: () => save().catch(() => { /* the call has said why; what was drawn is kept, to try again */ }) }, 'Save and tell the agents')),
      ].filter(Boolean));
      const now = root.querySelector('.workflow-scroll');
      if (now && place) { now.scrollLeft = place[0]; now.scrollTop = place[1]; }
      if (keys) root.querySelector(keys)?.focus({ preventScroll: true });
      paint();
    }
    // What the station has seen pass along the saved lines, put onto what
    // is drawn: the strip's words, the line last used lit, the box that
    // has the work, a line at its limit. Nothing is drawn anew for it, so
    // a box being typed in keeps its keys.
    function paint() {
      const c = seen.get(key(st, project)), live = c?.v?.live, last = lastUsed(live);
      const of = (l) => (l && live?.lines?.find(x => x.from === l.from && x.to === l.to)) || null;
      root.querySelector('.workflow-strip-slot')?.replaceChildren(...[strip(c, { ctx, st, project })].filter(Boolean));
      for (const path of root.querySelectorAll('path.wf-line[data-i]')) {
        const i = Number(path.dataset.i), l = w.line[i], lv = of(l), lit = !!lv && lv === last;
        if (!l) continue;
        path.classList.toggle('lit', lit);
        path.classList.toggle('fresh', lit && msSince(c, lv.at) < 10000);
        path.classList.toggle('stopped', !!lv?.stopped);
        const head = `url(#wf-head-${i === chosen ? 'on' : lv?.stopped ? 'stopped' : lit ? 'lit' : l.kind})`;
        path.setAttribute('marker-end', head);
        if (l.kind !== 'hand') path.setAttribute('marker-start', head);
      }
      for (const box of root.querySelectorAll('.workflow-box')) box.classList.toggle('has', !!live?.has && live.has.name === box.dataset.box);
      root.querySelectorAll('.workflow-row:not(.add)').forEach((row, i) => {
        const chip = row.querySelector('.wf-row-live'), lv = of(w.line[i]);
        if (!chip) return;
        const limit = lv?.limit ?? c.v.workflow?.rounds, words = [lv?.round ? `round ${lv.round}${limit ? ` of ${limit}` : ''}` : '', lv?.stopped ? 'stopped at its limit' : lv?.open_since ? 'waits for its answer' : '', lv && lv === last ? 'last used' : ''].filter(Boolean);
        chip.textContent = words.join(' · ');
        chip.hidden = !words.length;
        chip.classList.toggle('stopped', !!lv?.stopped);
      });
    }
    // While the diagram is open: told when the project's workflow is used
    // (this page's station), and asked every five seconds (any station;
    // and the minutes on the strip go on).
    const used = (s, p) => { if (s === st && p === project && root.isConnected) paint(); };
    watchers.add(used);
    const tick = setInterval(() => { if (!root.isConnected) return; const c = seen.get(key(st, project)); if (c?.v?.live) askAgain(ctx, st, project).then(paint, () => {}); }, 5000);
    stop = () => { watchers.delete(used); clearInterval(tick); };
    // Asked again after a role was given in the diagram: the roles are the
    // station's, and what was drawn and not saved is kept.
    function load(first) {
      seen.delete(key(st, project));
      return ask(ctx, st, project).then((v) => {
        panes = v.panes || [];
        problem = v.problem || '';
        if (first === true) expected = v.workflow ?? null;
        if (first === true) w = v.workflow ? JSON.parse(JSON.stringify({ line: [], ...v.workflow })) : { shape: 'free', line: [] };
        draw();
      }, (e) => root.replaceChildren(h('p', { class: 'warn-text' }, e.message)));
    }
    load(true);
    return root;
  }, { wide: true, mayClose: () => !dirty || confirm('Close without saving what you drew?'), onClose: () => stop() });
}
