// An iPhone user reported that starting dictation left the page unresponsive.
// See "The microphone" in DECISIONS.md for the recovery requirements.
//
// What is said becomes text in the box, and nothing more: it is never sent
// from here. Two ways to the text:
//
//   'speech'  the browser's own dictation (the Web Speech API), where the
//             page is a secure one and the browser has it;
//   'record'  a short recording, turned into text by a program of the
//             owner's on a station that says it can (`caps`: `speech`).
//
// Nothing here trusts the browser to answer. This file's own state decides
// what the button is, never an event that may not come:
//
//   - a start that throws, or that is answered by nothing within 1.5 s, is
//     given up and said in words (30 s while the browser may be asking the
//     owner for permission, with Stop on the button meanwhile);
//   - the button stops whatever is going on, at once, in every state;
//   - a session ends by itself after two minutes, when the page is hidden
//     or loses its window, when the finger that held the button is lifted
//     or lost, and when the owner types in the box;
//   - what is heard is written at most eight times a second, however fast
//     the browser reports it;
//   - nothing is ever disabled, covered or focused from here.
//
// Each attempt is told to the station (`client.report`, `what: "mic"`),
// with what was tried, which events came and when. One that the page did
// not survive is told by the next page that opens. Read with:
//   spandeck rpc log.query '{"kind":"client.report"}'

import { h } from './ui.js';

// In milliseconds. A test may shorten them (`window.spandeckMicTimes`).
export const TIMES = {
  hold: 220,       // held this long, the button talks until it is let go
  start: 1500,     // a start is answered within this, or given up
  ask: 30000,      // … or within this while the browser may be asking
  cap: 120000,     // a session of dictation ends by itself
  stop: 1500,      // after Stop, the last words are waited for this long
  flush: 120,      // what is heard is written this often at most
  said: 12000,     // a line of explanation stays this long
  record: 60000,   // a recording ends by itself
  answer: 75000,   // a station is given this long to turn it into text
  stall: 4000,     // the page's own clock missed this much while in sight
};
const times = () => ({ ...TIMES, ...(window.spandeckMicTimes || {}) });

const CRUMB = 'spandeck.mic.crumb';
const KEYBOARD = 'Use the microphone key on the keyboard.';
const WORDS = {
  insecure: `The microphone is not available on this address: a browser gives it only to a secure (HTTPS) page. ${KEYBOARD}`,
  absent: `This browser has no dictation. ${KEYBOARD}`,
  'not-allowed': 'Dictation was not allowed. On an iPhone: Settings → Apps → Safari → Microphone, or "Website Settings" in the address bar\'s menu.',
  'service-not-allowed': `The phone's speech service refused. It needs Siri & Dictation turned on (Settings → General → Keyboard → Enable Dictation), and Safari does not offer it to a deck opened from the home screen. ${KEYBOARD}`,
  'audio-capture': 'No microphone was found.',
  network: `The browser could not reach its speech service. ${KEYBOARD}`,
  'language-not-supported': `The browser's dictation does not know this language. ${KEYBOARD}`,
  'no-speech': 'Nothing was heard.',
};

let ctx = null;
const live = new Set();   // the buttons with something going on
const now = () => performance.now();

export const standalone = () => !!(navigator.standalone || window.matchMedia?.('(display-mode: standalone)').matches);

// "ios-safari 26.0", "chrome 141": enough to tell the browsers apart.
export function uaFamily(ua = navigator.userAgent || '') {
  const v = (re) => (ua.match(re) || [])[1] || '';
  const ios = /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1);
  if (ios) return /CriOS|FxiOS|EdgiOS/.test(ua) ? `ios-other ${v(/OS (\d+(?:_\d+)?)/)}` : `ios-safari ${v(/Version\/([\d.]+)/)}`;
  if (/Edg\//.test(ua)) return `edge ${v(/Edg\/(\d+)/)}`;
  if (/Chrome\//.test(ua)) return `chrome ${v(/Chrome\/(\d+)/)}`;
  if (/Firefox\//.test(ua)) return `firefox ${v(/Firefox\/(\d+)/)}`;
  if (/Safari\//.test(ua)) return `safari ${v(/Version\/([\d.]+)/)}`;
  return 'other';
}

const where = () => ({ secure: window.isSecureContext === true, standalone: standalone(), shell: typeof window.spandeckShell === 'object' && !!window.spandeckShell, ua: uaFamily(), lang: navigator.language || '' });

function tell(report) {
  try { ctx?.api?.call('client.report', { build: ctx.api.build, ...report, ...where() }).catch(() => {}); } catch (e) { /* told next time */ }
}

// The station that turns a recording into text: the pane's own, else the
// one this page works through, else any that says it can.
function recordStation(st) {
  if (!ctx?.hasCap) return null;
  const all = [st, ctx.api?.station, ...(ctx.stationsWith ? ctx.stationsWith('speech') : [])];
  return all.find(s => s && ctx.hasCap(s, 'speech')) || null;
}

// What a tap would do here, without doing it.
export function plan(st) {
  const secure = window.isSecureContext === true;
  if (!secure) return { engine: null, why: 'insecure' };
  const station = typeof window.MediaRecorder === 'function' && navigator.mediaDevices?.getUserMedia ? recordStation(st) : null;
  if (station) return { engine: 'record', station };
  const Speech = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (typeof Speech !== 'function') return { engine: null, why: 'absent' };
  return { engine: 'speech', Speech };
}

const crumb = (s) => {
  try {
    if (!s) return localStorage.removeItem(CRUMB);
    localStorage.setItem(CRUMB, JSON.stringify({ t: s.wall, alive: Date.now(), engine: s.engine, how: s.how, state: s.state, events: s.events, results: s.n }));
  } catch (e) { /* not kept: the report of a page that lived says it */ }
};

// One microphone button for one message box. `box`: the textarea.
// `changed`: called after the box was written. `st`: the pane's station.
export function micFor({ box, changed = () => {}, st = null, chat = false }) {
  const IDLE = 'Dictate: tap to start and stop, or hold to talk';
  const btn = h('button', { type: 'button', class: 'mic' + (chat ? ' chat-mic' : ''), title: IDLE, 'aria-label': 'Dictate', 'aria-pressed': 'false' }, '🎤');
  // What is going on, and why it could not: a line by the box.
  const said = h('p', { class: 'send-said mic-said', role: 'status', hidden: true });
  let S = null, held = false, holdTimer = null, saidTimer = null, skipClick = false, writing = false, queued = null;

  // Keep the draft editable while capturing audio. Remember the user's range
  // before touch focus moves to the microphone. Programmatic updates to the
  // terminal box also dispatch input, so distinguish those from real edits.
  const range = () => ({ before: box.value, from: box.selectionStart, end: box.selectionEnd, wrote: box.value });
  function insert(s, text) {
    if (!text || box.value !== s.wrote) return false;
    const left = s.before.slice(0, s.from), right = s.before.slice(s.end);
    const space = s.from === s.end && /\S$/.test(left) && !/^[\s.,!?;:]/.test(text) ? ' ' : '';
    const tail = s.from === s.end && /^\S/.test(right) && !/\s$/.test(text) && !/^[.,!?;:]/.test(right) ? ' ' : '';
    const next = left + space + text + tail + right;
    if (next !== s.wrote) {
      writing = true;
      try {
        box.value = s.wrote = next;
        const caret = next.length - right.length;
        box.setSelectionRange(caret, caret);
        changed();
      } finally { writing = false; }
    }
    return true;
  }
  box.addEventListener('input', () => {
    if (writing || !S) return;
    if (S.engine === 'speech') { queued = null; close('typed', 'Dictation stopped when you typed.'); }
    else Object.assign(S, range());
  });

  const say = (words, action) => {
    clearTimeout(saidTimer);
    said.replaceChildren(...(words ? [words] : []), ...(action ? [' ', h('button', { type: 'button', class: 'mini', onclick: () => { say(''); action.run(); } }, action.label)] : []));
    said.hidden = !words;
    said.classList.toggle('live', !!S && !S.closing);
    if (words && !(S && !S.closing)) saidTimer = setTimeout(() => say(''), action ? 60000 : times().said);
  };
  const face = (state) => {
    const on = !!state;
    btn.classList.toggle('on', on);
    btn.setAttribute('aria-pressed', String(on));
    btn.setAttribute('aria-label', on ? 'Stop dictating' : 'Dictate');
    btn.title = on ? 'Stop' : IDLE;
    if (on) btn.dataset.mic = state; else delete btn.dataset.mic;
    if (!chat) btn.textContent = on ? '■' : '🎤';
  };
  const STATE_WORDS = {
    starting: () => 'Starting the microphone… Tap it again to stop.',
    asking: () => 'Waiting for the browser to allow microphone access…',
    listening: () => 'Listening · Tap mic to finish',
    recording: (s) => `Recording, for ${s.station} · Tap mic to finish`,
    transcribing: (s) => `Transcribing on ${s.station}… Tap the microphone to cancel.`,
  };
  function monitor(s) {
    const began = now();
    const clock = h('span', { class: 'mic-time', 'aria-hidden': 'true' });
    const meter = h('meter', { min: 0, max: 1, value: 0, 'aria-label': 'Microphone level' });
    const cancel = h('button', { type: 'button', class: 'mic-cancel', 'aria-label': 'Cancel voice input',
      onclick: () => { if (S === s) close('cancelled', 'Voice input stopped.'); } }, '×');
    // Browser dictation owns its audio. Only analyse a stream we already
    // have, without asking for a second microphone or playing it back.
    if (s.stream && window.AudioContext && s.stream instanceof MediaStream) {
      try {
        const audio = s.audio = new AudioContext();
        s.level = audio.createAnalyser();
        s.level.fftSize = 256;
        s.samples = new Uint8Array(s.level.fftSize);
        s.source = audio.createMediaStreamSource(s.stream);
        s.source.connect(s.level);
        audio.resume().catch(() => {});
      } catch { s.level = null; }
    }
    // Keep the live controls in the composer, in place of secondary actions.
    const controls = s.controls = h('span', { class: 'mic-live' }, cancel, clock, s.level ? meter : null);
    btn.before(controls);
    let last = -1;
    const tick = () => {
      const seconds = Math.floor((now() - began) / 1000);
      if (seconds !== last) {
        last = seconds;
        clock.textContent = Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
      }
      if (s.level) {
        s.level.getByteTimeDomainData(s.samples);
        meter.value = Math.min(1, Math.max(...s.samples.map(n => Math.abs(n - 128))) / 70);
      }
    };
    tick();
    s.tick = setInterval(tick, 150);
  }
  function unmonitor(s) {
    clearInterval(s.tick);
    s.controls?.remove();
    if (s.audio) { s.audio.close().catch(() => {}); s.audio = null; }
  }
  const mark = (s, name) => { if (s.events.length < 40) s.events.push([name, Math.round(now() - s.t0)]); crumb(s); };
  const to = (s, state) => { s.state = state; mark(s, state); face(state); say(STATE_WORDS[state](s)); if (state === 'listening' || state === 'recording') monitor(s); };

  // The end of a session, whatever it was doing: this file's state first,
  // then the browser is told, and what it does about it is not waited for.
  const close = (why, words, action) => {
    const s = S;
    if (!s) return;
    if (s.engine === 'speech' && !['typed', 'cancelled', 'left', 'gone'].includes(why)) flush(s);
    if (why === 'cancelled' && s.engine === 'speech' && s.chars && box.value === s.wrote) {
      S = null;
      box.value = s.before;
      box.setSelectionRange(s.from, s.end);
      changed();
    }
    if (s.engine === 'speech' && !words && !s.chars && (why === 'ended' || why === 'tap' || why === 'aborted' || why === 'lifted' || why === 'release')) words = WORDS['no-speech'];
    unmonitor(s);
    S = null;
    live.delete(ctl);
    for (const t of [s.wd, s.capT, s.stopT, s.flushT]) clearTimeout(t);
    if (s.r) {
      for (const k of ['onstart', 'onaudiostart', 'onspeechstart', 'onresult', 'onerror', 'onend', 'onnomatch']) { try { s.r[k] = null; } catch (e) { /* its own */ } }
      try { s.r.abort(); } catch (e) { /* already ended */ }
    }
    if (s.rec) { try { s.rec.ondataavailable = s.rec.onstop = s.rec.onerror = null; if (s.rec.state !== 'inactive') s.rec.stop(); } catch (e) { /* already ended */ } }
    if (s.stream) { try { s.stream.getTracks().forEach(t => t.stop()); } catch (e) { /* gone */ } }
    face(null);
    say(words || '', action);
    crumb(null);
    tell({ what: 'mic', engine: s.engine, how: s.how, ended: why, state: s.state, error: s.error || undefined, perm: s.perm, station: s.station, ms: Math.round(now() - s.t0), events: s.events, results: s.n, first_result_ms: s.first, chars: s.chars, bytes: s.bytes });
    if (queued) { const how = queued; queued = null; start(how); }
  };

  // ---- the browser's own dictation

  // What was heard so far is written to the box: here and nowhere else,
  // and not more often than `flush`.
  function flush(s) {
    clearTimeout(s.flushT);
    s.flushT = null;
    if (!s.results) return;
    // The owner typed meanwhile: what is in the box is theirs.
    if (box.value !== s.wrote) return;
    let text = '';
    try {
      const n = Math.min(s.results.length, 400);
      for (let i = 0; i < n && text.length < 20000; i++) text += s.results[i]?.[0]?.transcript || '';
    } catch (e) { return; }
    // A service may withdraw an interim result with an empty final list.
    if (text && insert(s, text)) s.chars = text.length;
  }

  function speech(s, Speech) {
    const mine = (f) => (e) => { if (S === s) f(e); };
    const heard = () => { if (s.state === 'starting' || s.state === 'asking') { clearTimeout(s.wd); to(s, 'listening'); s.capT = setTimeout(() => S === s && soft('cap', 'Dictation stops by itself after two minutes. Tap the microphone to carry on.'), times().cap); } };
    try {
      const r = s.r = new Speech();
      r.lang = navigator.language || 'en-US';
      r.interimResults = true;
      r.continuous = true;
      r.onstart = mine(() => { mark(s, 'onstart'); heard(); });
      r.onaudiostart = mine(() => { mark(s, 'onaudiostart'); heard(); });
      r.onspeechstart = mine(() => mark(s, 'onspeechstart'));
      r.onnomatch = mine(() => mark(s, 'onnomatch'));
      // As little as can be done per result: a browser may report hundreds.
      r.onresult = mine((e) => {
        s.n += 1;
        // A final empty list can arrive before the pending flush.
        const results = e.results;
        if (results?.length && (results.length > 1 || results[0]?.[0]?.transcript)) s.results = results;
        if (s.n === 1) { s.first = Math.round(now() - s.t0); mark(s, 'onresult'); heard(); }
        if (!s.flushT) s.flushT = setTimeout(() => { if (S !== s) return; if (box.value !== s.wrote) return close('typed', 'Dictation stopped when you typed.'); flush(s); }, times().flush);
      });
      r.onerror = mine((e) => {
        const err = String(e?.error || 'error').slice(0, 40);
        mark(s, 'onerror:' + err);
        if (err === 'aborted') return close(s.why || 'aborted');
        s.error = err;
        close('error', WORDS[err] || `Dictation stopped: ${err}.`);
      });
      r.onend = mine(() => { mark(s, 'onend'); close(s.why || 'ended', s.words); });
      r.start();
      mark(s, 'start()');
    } catch (e) {
      s.error = String(e?.name || e).slice(0, 40);
      mark(s, 'threw:' + s.error);
      return close('threw', s.error === 'NotAllowedError' ? WORDS['not-allowed'] : `Dictation could not start here (${s.error}). ${KEYBOARD}`);
    }
  }

  // Stop, and the last words: the box is the owner's again at once, and
  // what the browser still has to say is taken for a moment.
  function soft(why, words) {
    const s = S;
    if (!s || s.closing) return;
    if (s.engine !== 'speech' || s.state !== 'listening') return close(why, words);
    s.closing = true; s.why = why; s.words = words;
    mark(s, 'stop()');
    clearTimeout(s.capT);
    unmonitor(s);
    face(null);
    say(words || 'Finishing dictation…');
    try { s.r.stop(); } catch (e) { return close(why, words); }
    s.stopT = setTimeout(() => S === s && close(why, words), times().stop);
  }

  // ---- a recording, for a station to turn into text

  async function record(s) {
    let stream;
    try { stream = await navigator.mediaDevices.getUserMedia({ audio: true }); } catch (e) {
      if (S !== s) return;
      s.error = String(e?.name || e).slice(0, 40);
      mark(s, 'refused:' + s.error);
      return close('error', s.error === 'NotAllowedError' ? WORDS['not-allowed'] : s.error === 'NotFoundError' ? WORDS['audio-capture'] : `The microphone could not be opened (${s.error}).`);
    }
    // Given up on while the browser was asking: the microphone is let go.
    if (S !== s) { try { stream.getTracks().forEach(t => t.stop()); } catch (e) { /* gone */ } return; }
    clearTimeout(s.wd);
    s.stream = stream;
    try {
      const kind = ['audio/mp4', 'audio/webm;codecs=opus', 'audio/webm'].find(m => window.MediaRecorder.isTypeSupported?.(m));
      const rec = s.rec = new window.MediaRecorder(stream, kind ? { mimeType: kind, audioBitsPerSecond: 64000 } : {});
      s.kind = kind || '';
      s.chunks = [];
      rec.ondataavailable = (e) => { if (S === s && e.data && e.data.size) s.chunks.push(e.data); };
      rec.onerror = (e) => { if (S !== s) return; s.error = String(e?.error?.name || 'error').slice(0, 40); if (s.state === 'recording') finish('interrupted'); };
      const lost = () => { if (S === s && s.state === 'recording') finish('interrupted'); };
      stream.getTracks().forEach(t => t.addEventListener?.('ended', lost, { once: true }));
      stream.addEventListener?.('inactive', lost, { once: true });
      rec.onstop = () => {
        if (S !== s) return;
        lost();
        mark(s, 'onstop');
        clearTimeout(s.stopT);
        upload(s);
      };
      rec.start();
    } catch (e) {
      s.error = String(e?.name || e).slice(0, 40);
      return close('threw', `This browser could not record (${s.error}). ${KEYBOARD}`);
    }
    s.recAt = now();
    to(s, 'recording');
    s.capT = setTimeout(() => S === s && finish('cap'), times().record);
  }

  // Done talking: the recording goes to the station.
  function finish(why) {
    const s = S;
    if (!s || s.state !== 'recording') return;
    clearTimeout(s.capT);
    s.secs = (now() - s.recAt) / 1000;
    s.why = why;
    unmonitor(s);
    to(s, 'transcribing');
    if (why === 'interrupted') say('Microphone interrupted. Recovering the recording…');
    try { if (s.rec.state !== 'inactive') s.rec.stop(); } catch (e) { /* what there is, is sent */ }
    // A recorder that never says it stopped: what it gave is sent.
    s.stopT = setTimeout(() => S === s && upload(s), times().stop);
  }

  async function upload(s) {
    if (s.sent) return;
    s.sent = true;
    try { s.stream.getTracks().forEach(t => t.stop()); } catch (e) { /* gone */ }
    const blob = new Blob(s.chunks, { type: s.rec.mimeType || s.kind || 'audio/mp4' });
    s.bytes = blob.size;
    if (!blob.size) return close('empty', s.error ? `Recording interrupted (${s.error}). No audio was recovered.` : 'Nothing was recorded. Tap once, wait for the timer and speak.');
    if (s.defer) return retryOffer(s, 'hidden', 'Recording stopped when you left the page.', blob);
    transcribe(s, blob);
  }

  // One recoverable clip in this box, in memory only, until the status is
  // dismissed, expires, or is replaced. Never send it to a different station.
  function retryOffer(s, why, words, blob) {
    const station = s.station, secs = s.secs;
    close(why, words, { label: 'Retry on ' + station, run: () => {
      if (S || !btn.isConnected) return;
      const again = S = { ...range(), engine: 'record', station, how: 'retry', secs,
        t0: now(), wall: Date.now(), events: [], n: 0, bytes: blob.size };
      live.add(ctl);
      to(again, 'transcribing');
      transcribe(again, blob);
    } });
  }

  async function transcribe(s, blob) {
    try {
      const data = await new Promise((ok, no) => { const f = new FileReader(); f.onload = () => ok(String(f.result).split(',')[1] || ''); f.onerror = () => no(new Error('the recording could not be read')); f.readAsDataURL(blob); });
      if (S !== s) return;
      mark(s, 'sent');
      const deadline = now() + times().answer;
      let res, delay = 300;
      // Cancelling drops the reply but the speech program may still be
      // busy. Only retry an explicit refusal, never an ambiguous timeout.
      while (S === s) {
        let timer;
        try {
          res = await Promise.race([
            ctx.api.on(s.station, 'speech.transcribe', { data_b64: data, mime: blob.type, seconds: Math.round(s.secs * 10) / 10 }),
            new Promise((_, no) => { timer = setTimeout(() => no(new Error('No answer from ' + s.station)), Math.max(1, deadline - now())); }),
          ]);
          break;
        } catch (e) {
          if (S !== s) return;
          if (!e.message?.includes('is transcribing another recording') || now() + delay >= deadline) throw e;
          say('Waiting for ' + s.station + '… Tap the microphone to cancel.');
          await new Promise(resolve => setTimeout(resolve, delay));
          delay = Math.min(3000, delay * 2);
        } finally { clearTimeout(timer); }
      }
      // Cancelled meanwhile: what comes back is dropped.
      if (S !== s) return;
      const text = String(res?.text || '').trim();
      s.chars = text.length;
      if (!text) return retryOffer(s, 'empty', WORDS['no-speech'], blob);
      if (!insert(s, text)) return retryOffer(s, 'changed', 'Your draft changed.', blob);
      if (s.why === 'interrupted') close('interrupted', 'Microphone interrupted. Check the partial transcript.');
      else close(s.why === 'cap' ? 'cap' : 'done', s.why === 'cap' ? 'A recording stops by itself after a minute. Read it over before you send it.' : '');
    } catch (e) {
      if (S !== s) return;
      s.error = 'transcribe';
      retryOffer(s, 'error', `Not turned into text: ${e.message}`, blob);
    }
  }

  // ---- the button

  function start(how) {
    if (S?.closing) {
      // Finish the previous utterance before starting another recognizer.
      queued = queued ? null : how;
      face(queued ? 'starting' : null);
      say(queued ? 'Waiting for the last words…' : '');
      return;
    }
    if (S) close('again');
    const p = plan(st && typeof st === 'function' ? st() : st);
    if (!p.engine) {
      const deck = p.why === 'insecure' && ctx?.secureDeck ? ctx.secureDeck() : null;
      say(WORDS[p.why], deck ? { label: 'Open the secure deck', run: () => ctx.hopTo(deck.origin, deck.what) } : null);
      tell({ what: 'mic', engine: 'none', how, ended: p.why, offered: !!deck });
      return;
    }
    const s = S = { ...range(), engine: p.engine, station: p.station, how, t0: now(), wall: Date.now(), events: [], n: 0, state: 'starting' };
    live.add(ctl);
    to(s, 'starting');
    const t = times();
    // No answer: given up, unless the browser may be asking the owner.
    s.wd = setTimeout(() => {
      if (S !== s || s.state !== 'starting') return;
      if (s.perm === 'denied') return close('watchdog', WORDS['not-allowed']);
      if (s.perm === 'granted' && !s.blurred) return close('watchdog', `The microphone did not start: the browser gave no answer within ${t.start / 1000} s. ${KEYBOARD}`);
      to(s, 'asking');
      s.wd = setTimeout(() => S === s && s.state === 'asking' && close('unanswered', `The microphone was not given within ${Math.round(t.ask / 1000)} s. ${KEYBOARD}`), Math.max(0, t.ask - t.start));
    }, t.start);
    try { navigator.permissions?.query({ name: 'microphone' }).then((q) => { if (S === s) { s.perm = q.state; mark(s, 'perm:' + q.state); } }).catch(() => {}); } catch (e) { /* not known */ }
    if (p.engine === 'speech') speech(s, p.Speech); else record(s);
  }

  // The button, while something is going on: it stops it.
  function tapStop() {
    const s = S;
    if (!s) return;
    if (s.state === 'listening') return soft('tap');
    if (s.state === 'recording') return finish('tap');
    close(s.state === 'transcribing' ? 'cancelled' : 'tap', s.state === 'transcribing' ? 'Cancelled: nothing was added.' : '');
  }
  // The finger that held it was lifted, or lost.
  function release(why) {
    const s = S;
    if (!s || s.closing) return;
    if (s.state === 'listening') return soft(why);
    if (s.state === 'recording') return finish(why);
    if (s.state !== 'transcribing') close(why, 'Let go before the microphone started. Hold it until it listens, or tap it once.');
  }
  const up = (why) => { clearTimeout(holdTimer); if (held) { held = false; skipClick = true; if (queued === 'hold') queued = null; release(why); } };
  btn.addEventListener('pointerdown', () => {
    skipClick = false;
    clearTimeout(holdTimer);
    held = false;
    // Something is going on: this touch is the tap that stops it.
    if (S && !S.closing) return;
    holdTimer = setTimeout(() => { held = true; start('hold'); }, times().hold);
  });
  btn.addEventListener('pointerup', () => up('release'));
  btn.addEventListener('pointercancel', () => up('pointercancel'));
  btn.addEventListener('pointerleave', () => up('pointerleave'));
  btn.addEventListener('contextmenu', (e) => e.preventDefault());
  // The tap, and the keyboard's way to the same thing.
  btn.addEventListener('click', (e) => { if (skipClick && e.detail) { skipClick = false; return; } S && !S.closing ? tapStop() : start('tap'); });

  const ctl = {
    button: btn,
    said,
    can: () => !!plan(st && typeof st === 'function' ? st() : st).engine,
    // Away from this box: whatever was going on is over, and nothing more
    // is written.
    stop: (why = 'left') => { clearTimeout(holdTimer); held = false; queued = null; close(why); if (!said.hidden) say(''); },
    // The page is no longer in front (`hidden`), or its window is not.
    away: (why) => {
      queued = null;
      const s = S;
      if (!s) return;
      if (why === 'blur' && (s.state === 'starting' || s.state === 'asking')) { if (!s.blurred) { s.blurred = true; mark(s, 'blur'); } return; }
      if (s.state === 'transcribing' && why !== 'pagehide') return;
      if (why === 'hidden' && s.state === 'recording') {
        s.defer = true;
        held = false;
        return finish('hidden');
      }
      held = false;
      if (why === 'blur') return s.state === 'recording' ? finish('blur') : soft('blur', 'Dictation stopped when the page was left.');
      close(why, 'Dictation stopped when the page was left.');
    },
    lifted: () => up('lifted'),
    beat: () => { if (S && !btn.isConnected) return ctl.stop('gone'); if (S) crumb(S); },
    state: () => (S ? S.state : null),
  };
  return ctl;
}

// Once, for the page: what ends every session, the page's own clock, and
// what a page that did not live left behind.
export function initMic(c) {
  ctx = c;
  let sawHidden = document.visibilityState !== 'visible', last = now(), lastWall = Date.now(), stalls = 0, input = null;
  document.addEventListener('visibilitychange', () => { sawHidden = true; if (document.visibilityState !== 'visible') for (const m of [...live]) m.away('hidden'); });
  addEventListener('pagehide', () => { for (const m of [...live]) m.away('pagehide'); });
  addEventListener('blur', () => { for (const m of [...live]) m.away('blur'); });
  // A finger lifted anywhere ends a hold, when the button never heard of it.
  for (const ev of ['pointerup', 'pointercancel', 'touchend', 'touchcancel']) addEventListener(ev, () => { for (const m of [...live]) m.lifted(); }, { capture: true, passive: true });
  for (const ev of ['pointerdown', 'keydown']) addEventListener(ev, (e) => { const t = e.target; input = [ev, now(), t && t.tagName ? `${t.tagName.toLowerCase()}.${String(t.className || '').split(' ')[0]}` : '']; }, { capture: true, passive: true });
  // The page's own clock. A second that took more than four, with the page
  // in sight all the while, is a page that stopped answering: said when it
  // answers again, with what it was doing.
  setInterval(() => {
    const t = now(), wall = Date.now(), gap = t - last, limit = times().stall;
    const doing = [...live].map(m => m.state());
    for (const m of [...live]) m.beat();
    if (gap > limit && gap < 600000 && !sawHidden && document.visibilityState === 'visible' && stalls < 5) {
      stalls += 1;
      const a = document.activeElement;
      tell({ what: 'page-stall', gap_ms: Math.round(gap), wall_gap_ms: wall - lastWall, mic: doing, route: location.hash.slice(0, 80),
        focus: a && a.tagName ? `${a.tagName.toLowerCase()}.${String(a.className || '').split(' ')[0]}` : '', last_input: input ? [input[0], Math.round(last - input[1]), input[2]] : null });
    }
    last = t; lastWall = wall; sawHidden = document.visibilityState !== 'visible';
  }, 1000);
  // A session that never ended: its page was closed, or stopped for good.
  // (Another window that is still at it keeps its note fresh.)
  const left = (again) => {
    let was = null;
    try { was = JSON.parse(localStorage.getItem(CRUMB) || 'null'); } catch (e) { /* nothing left */ }
    if (!was || typeof was !== 'object') return;
    if (Date.now() - (was.alive || 0) < 5000) { if (again) setTimeout(() => left(false), 6000); return; }
    try { localStorage.removeItem(CRUMB); } catch (e) { /* told twice, then */ }
    tell({ what: 'mic', died: true, engine: was.engine, how: was.how, state: was.state, events: Array.isArray(was.events) ? was.events.slice(0, 40) : [], results: was.results, alive_ms: (was.alive || 0) - (was.t || 0), ago_s: Math.round((Date.now() - (was.alive || 0)) / 1000) });
  };
  setTimeout(() => left(true), 3000);
}
