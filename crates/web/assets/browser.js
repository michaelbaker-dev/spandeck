// A web browser in a pane (DECISIONS.md, "A web browser in a pane"; the
// station's part is core/browser.rs).
//
// The browser itself is a Chrome on the pane's station. This is its face
// in the deck: the pictures that Chrome sends, drawn in the pane, and what
// the owner does over them (the mouse, the keys, a finger, an address)
// sent back. The pane is a pane like any other, with the same bar and the
// same menu; this covers its terminal, which only says what the pane is.
//
// Rules kept here:
//   - What a page says of itself (its address, its title, the words of a
//     question it asks, an error) is data: put on this page as text, never
//     as HTML. A page is only ever drawn as a picture, so nothing a page
//     holds runs here or can act as the owner in the deck.
//   - Nothing is read from the owner's clipboard, and nothing is put on
//     it, but when the owner pastes or copies.
//   - The station is asked for a picture only while the pane is on screen.
//   - Sound is the owner's to turn on, in each pane: the page's picture and
//     sound then come as one stream, straight from the station's browser
//     (DECISIONS.md, "Sound in a browser pane"). Where the two machines
//     cannot reach each other directly, the pane stays as it was: pictures.

import { h } from './ui.js';

const MOD = (e) => (e.altKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.metaKey ? 4 : 0) | (e.shiftKey ? 8 : 0);
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const coarse = () => matchMedia('(pointer: coarse)').matches;
// What Ctrl or Cmd with a letter does to what is being typed, said to the
// page's browser by name: its own keys for these differ from one system to
// the next, and the deck's keyboard may not be the station's.
const EDITS = { a: 'selectAll', z: 'undo', y: 'redo' };

// `env`: { call(method, params) → the station's answer, toast(text, kind),
//   copy(text), onFocus() }. Returns the view; `el` covers the pane's body.
export function browserFace(pane, env) {
  const v = { pane, rev: 0, seq: 0, state: null, mine: null, stopped: false, running: false, noted: null, queue: [], sending: false };

  const back = h('button', { type: 'button', class: 'web-btn', 'aria-label': 'Back', title: 'Back', disabled: true, onclick: () => act('back') }, '←');
  const fwd = h('button', { type: 'button', class: 'web-btn', 'aria-label': 'Forward', title: 'Forward', disabled: true, onclick: () => act('forward') }, '→');
  const again = h('button', { type: 'button', class: 'web-btn', 'aria-label': 'Load this page again', title: 'Load this page again', onclick: () => act(v.state?.loading ? 'stop' : 'reload') }, '↻');
  const url = h('input', { class: 'web-url', type: 'text', inputmode: 'url', autocapitalize: 'off', autocomplete: 'off', spellcheck: false, 'aria-label': 'Address', placeholder: 'An address, or words to search for' });
  const form = h('form', { class: 'web-go', onsubmit: (e) => { e.preventDefault(); const to = url.value.trim(); if (!to) return; act('navigate', { url: to }); keys.focus({ preventScroll: true }); } }, url);
  url.setAttribute('spellcheck', 'false');
  // Come to by the owner, the address is selected whole, to be typed over.
  // Given back after the deck drew itself again, it is as it was left: what
  // was typed stays, and the place in it (the owner's report, 16 Dec 2026:
  // "it highlights the text and next letter I press erases the url I started
  // typing").
  let givingBack = false, place = null;
  const keepPlace = () => { if (document.activeElement === url) place = [url.selectionStart, url.selectionEnd]; };
  for (const ev of ['input', 'keyup', 'pointerup', 'select']) url.addEventListener(ev, keepPlace);
  url.addEventListener('focus', () => {
    if (!givingBack) { url.select(); place = null; return; }
    if (place) { try { url.setSelectionRange(place[0], place[1]); } catch (e) {} }
  });
  // Where typing goes: a box nobody sees, so that a phone's keyboard, a
  // keyboard that composes letters and dictation all arrive as text.
  const keys = h('textarea', { class: 'web-keys', 'aria-label': 'Type into the page', autocapitalize: 'off', autocomplete: 'off', autocorrect: 'off', spellcheck: false, rows: 1 });
  const kbd = coarse() ? h('button', { type: 'button', class: 'web-btn web-kbd', 'aria-label': 'Keyboard', title: 'Type into the page', onclick: () => keys.focus({ preventScroll: true }) }, '⌨') : null;
  const loud = h('button', { type: 'button', class: 'web-btn web-loud', hidden: true, 'aria-pressed': 'false', onclick: () => (v.pc ? hush() : listen()) }, '\u{1F507}');
  const bar = h('div', { class: 'web-bar' }, back, fwd, again, form, loud, kbd);

  const img = h('img', { class: 'web-img', alt: '', draggable: false });
  // The page as a stream, over the pictures, while its sound is on. The
  // player is kept out of the pane, where nobody sees it, and what it plays
  // is drawn here: the deck puts a pane into the page anew whenever it draws
  // itself again, and a player that is moved goes blank until its next
  // picture (the owner, 17 Dec 2026: "with the audio on though the page is
  // flashing randomly, like redrawing"). What is drawn stays as it was.
  const video = h('video', { playsinline: '', disablepictureinpicture: '' });
  video.playsInline = true;
  const park = h('div', { class: 'web-park', 'aria-hidden': 'true' }, video);
  const canvas = h('canvas', { class: 'web-img web-video', hidden: true });
  let drawn = -1, pumping = false;
  const pump = () => {
    if (!v.pc || v.stopped) { pumping = false; return; }
    if (video.videoWidth && video.currentTime !== drawn) {
      drawn = video.currentTime;
      if (canvas.width !== video.videoWidth || canvas.height !== video.videoHeight) { canvas.width = video.videoWidth; canvas.height = video.videoHeight; }
      try { canvas.getContext('2d').drawImage(video, 0, 0); canvas.hidden = false; } catch (e) {}
    }
    requestAnimationFrame(pump);
  };
  const savedBar = h('div', { class: 'web-saved', role: 'status', hidden: true });
  const msg = h('div', { class: 'web-msg', hidden: true });
  const ask = h('div', { class: 'web-ask', hidden: true });
  const screen = h('div', { class: 'web-screen' }, img, canvas, keys, msg, ask);
  v.el = h('div', { class: 'web' }, bar, savedBar, screen);

  const call = (method, params) => env.call(method, { pane: v.pane.id, ...params });
  const act = (what, more) => call('browser.do', { do: what, ...more }).catch((e) => env.toast(e.message, 'error'));

  // ---- what is sent: in order, one request at a time, moves of the mouse
  // that were not sent yet replaced by the newest.
  const send = (ev) => {
    const last = v.queue[v.queue.length - 1];
    if (ev.t === 'mouse' && ev.type === 'move' && last && last.t === 'mouse' && last.type === 'move') v.queue[v.queue.length - 1] = ev;
    else v.queue.push(ev);
    flush();
  };
  const flush = async () => {
    if (v.sending) return;
    v.sending = true;
    try {
      while (v.queue.length) {
        const events = v.queue.splice(0, 64);
        try { await call('browser.do', { do: 'input', events }); } catch (e) { v.queue.length = 0; }
      }
    } finally { v.sending = false; }
  };

  // ---- where a point of this page is, in the page that is shown
  const at = (e) => {
    const r = screen.getBoundingClientRect(), s = v.state;
    if (!s || !r.width || !r.height) return null;
    // The picture is drawn whole, from the top left, as large as fits.
    const k = Math.min(r.width / s.width, r.height / s.height);
    return { x: Math.round((e.clientX - r.left) / k), y: Math.round((e.clientY - r.top) / k) };
  };
  const mouse = (type, e, more) => { const p = at(e); if (p) send({ t: 'mouse', type, ...p, mods: MOD(e), ...more }); };

  screen.addEventListener('mousedown', (e) => {
    if (e.target.closest('.web-msg, .web-ask') || e.button > 1) return;
    e.preventDefault();
    keys.focus({ preventScroll: true });
    fitToMe();
    mouse('down', e, { button: e.button, buttons: e.buttons, clicks: e.detail || 1 });
    const up = (ev) => { removeEventListener('mouseup', up, true); mouse('up', ev, { button: e.button, buttons: ev.buttons, clicks: e.detail || 1 }); };
    addEventListener('mouseup', up, true);
  });
  screen.addEventListener('mousemove', (e) => { if (!e.target.closest('.web-msg, .web-ask')) mouse('move', e, { buttons: e.buttons, button: e.buttons & 1 ? 0 : undefined }); });
  screen.addEventListener('wheel', (e) => {
    if (e.target.closest('.web-msg, .web-ask')) return;
    e.preventDefault();
    const unit = e.deltaMode === 1 ? 32 : e.deltaMode === 2 ? screen.clientHeight : 1;
    mouse('wheel', e, { dx: e.deltaX * unit, dy: e.deltaY * unit });
  }, { passive: false });

  // A finger: a tap is a click where it was, and a drag scrolls the page.
  let touch = null;
  screen.addEventListener('touchstart', (e) => {
    if (e.target.closest('.web-msg, .web-ask') || e.touches.length !== 1) { touch = null; return; }
    const t = e.touches[0];
    touch = { x: t.clientX, y: t.clientY, x0: t.clientX, y0: t.clientY, at: Date.now(), moved: false };
    fitToMe();
  }, { passive: true });
  screen.addEventListener('touchmove', (e) => {
    if (!touch || e.touches.length !== 1) return;
    e.preventDefault();
    const t = e.touches[0];
    if (Math.hypot(t.clientX - touch.x0, t.clientY - touch.y0) > 8) touch.moved = true;
    if (touch.moved) mouse('wheel', { clientX: touch.x0, clientY: touch.y0 }, { dx: touch.x - t.clientX, dy: touch.y - t.clientY });
    touch.x = t.clientX; touch.y = t.clientY;
  }, { passive: false });
  screen.addEventListener('touchend', (e) => {
    const was = touch;
    touch = null;
    if (!was || was.moved || Date.now() - was.at > 600) return;
    e.preventDefault();
    const p = { clientX: was.x0, clientY: was.y0 };
    mouse('move', p, {});
    mouse('down', p, { button: 0, buttons: 1, clicks: 1 });
    mouse('up', p, { button: 0, buttons: 0, clicks: 1 });
  });

  // ---- the keys
  const keyOf = (type, e, more) => ({ t: 'key', type, key: e.key, code: e.code, vk: e.keyCode || 0, mods: MOD(e), repeat: !!e.repeat, location: e.location || 0, ...more });
  let pendingCopy = null, inputRevision = 0;
  const copy = (cut) => {
    if (pendingCopy) return pendingCopy;
    pendingCopy = transfer(cut).finally(() => { pendingCopy = null; });
    return pendingCopy;
  };
  keys.addEventListener('keydown', (e) => {
    // Being composed (a dead key, a keyboard that suggests, dictation):
    // the letters arrive in the box, and go to the page as text.
    if (e.isComposing || e.key === 'Dead' || e.key === 'Unidentified' || e.keyCode === 229) return;
    const cmd = (e.ctrlKey || e.metaKey) && !e.altKey, k = e.key.length === 1 ? e.key.toLowerCase() : '';
    // Paste is the browser's own event (below); copy and cut ask the page
    // what is selected and put it on this device's clipboard. A cut takes
    // the text out of the page only once this device has it: with nothing
    // selected as the station saw it, or a browser that refused the copy,
    // the text was gone and on no clipboard (found in a review of 0.4.39).
    if (cmd && k === 'v') return;
    inputRevision++;
    if (cmd && (k === 'c' || k === 'x')) {
      e.preventDefault();
      copy(k === 'x');
      return;
    }
    // The deck's own keys for moving between panes are left to it.
    if (e.ctrlKey && e.shiftKey && k && 'eow'.includes(k)) return;
    e.preventDefault();
    const edit = cmd && (k === 'z' && e.shiftKey ? 'redo' : EDITS[k]);
    const text = cmd || e.altKey && e.key.length !== 1 ? '' : e.key === 'Enter' ? '\r' : e.key.length === 1 ? e.key : '';
    send(keyOf('down', e, { text, ...(edit ? { commands: [edit] } : {}) }));
  });
  keys.addEventListener('keyup', (e) => { if (!e.isComposing && e.keyCode !== 229) { e.preventDefault(); send(keyOf('up', e)); } });
  keys.addEventListener('input', () => {
    inputRevision++;
    if (keys.dataset.composing) return;
    const text = keys.value;
    keys.value = '';
    if (text) send({ t: 'text', text });
  });
  keys.addEventListener('compositionstart', () => { keys.dataset.composing = '1'; });
  keys.addEventListener('compositionend', () => { delete keys.dataset.composing; const text = keys.value; keys.value = ''; if (text) send({ t: 'text', text }); });
  keys.addEventListener('paste', (e) => {
    e.preventDefault();
    const text = e.clipboardData?.getData('text/plain') || '';
    if (pendingCopy) {
      const current = keys, revision = inputRevision;
      pendingCopy.then(value => {
        if (value && revision === inputRevision && document.activeElement === current && current.isConnected) v.insert(value);
        else env.toast('Paste again in the intended field.', 'error');
      });
    } else if (text) v.insert(text);
  });
  keys.addEventListener('focus', () => { screen.classList.add('focused'); env.onFocus?.(); });
  keys.addEventListener('blur', () => screen.classList.remove('focused'));

  // ---- what the menu and the pane's own code ask of it
  // The deck gives the keys back to the pane that had them whenever it draws
  // itself again, and drawing takes them from whatever had them (the pane is
  // put into the page anew). So the box being typed in here, the address or
  // an answer to the page, is remembered and gets them back, until a tap
  // elsewhere, Enter or Escape says it is done with.
  let held = null;
  const box = (el) => !!el && el !== keys && /^(INPUT|TEXTAREA)$/.test(el.tagName) && el.type !== 'file';
  v.el.addEventListener('focusin', (e) => { held = box(e.target) ? e.target : null; });
  v.el.addEventListener('submit', () => { held = null; }, true);
  v.el.addEventListener('keydown', (e) => { if (e.key === 'Escape') held = null; }, true);
  const elsewhere = (e) => { inputRevision++; if (held && e.target !== held) held = null; };
  document.addEventListener('pointerdown', elsewhere, true);
  v.focus = () => {
    if (held && v.el.contains(held)) {
      if (document.activeElement !== held) { givingBack = true; try { held.focus({ preventScroll: true }); } finally { givingBack = false; } }
      return;
    }
    if (!coarse()) keys.focus({ preventScroll: true });
  };
  v.insert = (text) => { if (text) send({ t: 'text', text }); };
  v.copy = () => copy(false);
  v.cut = () => copy(true);
  v.pendingCopy = () => pendingCopy;
  const transfer = async (cut) => {
    let r;
    try { r = await call('browser.do', { do: cut ? 'prepare_cut' : 'copy' }); } catch (e) { env.toast(e.message, 'error'); return false; }
    if (!r?.text) { env.toast(r?.error || 'Nothing is selected in the page.'); return false; }
    // `env.copy` answers whether the device's clipboard took it, and says
    // so itself when it did not.
    const copied = (await env.copy(r.text)) === true;
    if (cut && r.ticket) {
      const done = await act('finish_cut', { ticket: r.ticket, copied });
      if (copied && !done?.ok) env.toast('Copied. Selection changed or could not be removed.', 'error');
    }
    return copied ? r.text : false;
  };

  // ---- the page's size is this pane's, for whoever used it last
  const wanted = () => {
    const w = Math.round(screen.clientWidth), ht = Math.round(screen.clientHeight);
    if (w < 40 || ht < 40) return null;
    return { width: w, height: ht, scale: Math.min(2, Math.max(1, Math.round((window.devicePixelRatio || 1) * 2) / 2)), mobile: coarse() && w < 700 };
  };
  let sizeTimer = null;
  const fitToMe = () => {
    const w = wanted();
    if (!w) return;
    const key = JSON.stringify(w);
    if (key === v.mine && v.state && v.state.width === w.width && v.state.height === w.height) return;
    v.mine = key;
    call('browser.do', { do: 'size', ...w }).then(() => { if (v.pc) relisten(); }).catch(() => {});
  };
  new ResizeObserver(() => { clearTimeout(sizeTimer); sizeTimer = setTimeout(fitToMe, 160); }).observe(screen);

  // ---- the page's sound: one stream of its picture and its sound, from
  // the station's browser to this one, asked for through the station.
  const loudIs = (state) => {
    const on = state !== 'off';
    loud.textContent = state === 'on' ? '\u{1F50A}' : state === 'wait' ? '\u2026' : '\u{1F507}';
    loud.title = state === 'on' ? 'Sound is on. Turn it off' : state === 'wait' ? 'Turning the sound on\u2026' : state === 'tap' ? 'Tap again for the sound' : 'Turn this page\'s sound on';
    loud.setAttribute('aria-label', loud.title);
    loud.setAttribute('aria-pressed', on ? 'true' : 'false');
    loud.classList.toggle('on', on);
  };
  loudIs('off');
  // `again`: another stream follows at once (the pane has another size),
  // and what is drawn stays until that one has a picture.
  const hush = (why, again) => {
    const pc = v.pc;
    v.pc = null;
    clearTimeout(v.soundTimer);
    if (pc) { try { pc.close(); } catch (e) {} if (!again) call('browser.do', { do: 'quiet' }).catch(() => {}); }
    video.pause(); video.srcObject = null;
    if (again) return;
    v.live = false;
    canvas.hidden = true; park.remove(); drawn = -1;
    v.seq = 0;
    loudIs('off');
    if (why) env.toast(why, 'error');
  };
  const gathered = (pc) => new Promise((done) => {
    if (pc.iceGatheringState === 'complete') return done();
    pc.addEventListener('icegatheringstatechange', () => { if (pc.iceGatheringState === 'complete') done(); });
    setTimeout(done, 2500);
  });
  const NO_WAY = 'The sound did not arrive: this device and the pane\'s station could not reach each other directly. The page is shown without it.';
  const listen = async (again) => {
    if (!window.RTCPeerConnection) return env.toast('This browser cannot play a pane\'s sound.', 'error');
    hush(null, again === true);
    if (!park.isConnected) document.body.append(park);
    let pc;
    try { pc = new RTCPeerConnection(); } catch (e) { return env.toast(e.message, 'error'); }
    v.pc = pc;
    if (!v.live) loudIs('wait');
    if (!pumping) { pumping = true; requestAnimationFrame(pump); }
    const all = new MediaStream();
    // Asked for by a press, which is what lets a phone play sound at all:
    // the player is started now, while the press still counts.
    video.srcObject = all; video.muted = false;
    video.play().catch(() => {});
    pc.addEventListener('track', (e) => {
      if (v.pc !== pc) return;
      all.addTrack(e.track);
      video.play().catch(() => { video.muted = true; video.play().catch(() => {}); if (v.pc === pc && v.live) loudIs('tap'); });
    });
    pc.addEventListener('connectionstatechange', () => {
      if (v.pc !== pc) return;
      if (pc.connectionState === 'connected') { v.live = true; loudIs(video.muted ? 'tap' : 'on'); clearTimeout(v.soundTimer); }
      else if (pc.connectionState === 'failed') hush(v.live ? 'The page\'s sound stopped: the connection to its station was lost.' : NO_WAY);
    });
    v.soundTimer = setTimeout(() => { if (v.pc === pc && pc.connectionState !== 'connected') hush(NO_WAY); }, 12000);
    try {
      pc.addTransceiver('audio', { direction: 'recvonly' });
      pc.addTransceiver('video', { direction: 'recvonly' });
      await pc.setLocalDescription(await pc.createOffer());
      await gathered(pc);
      if (v.pc !== pc) return;
      const r = await call('browser.do', { do: 'sound', offer: pc.localDescription.sdp });
      if (v.pc !== pc) return;
      if (!r || r.ok === false) return hush(r?.error || 'The station did not send the page\'s sound.');
      await pc.setRemoteDescription({ type: 'answer', sdp: r.answer });
    } catch (e) { if (v.pc === pc) hush(e.message); }
  };
  // The pane has another size: the stream is asked for anew, at that size.
  let again2 = null;
  const relisten = () => { clearTimeout(again2); again2 = setTimeout(() => { if (v.pc && !v.stopped) listen(true); }, 600); };
  // A phone that was let play only without sound: the next press is for it.
  loud.addEventListener('click', (e) => {
    if (v.pc && v.live && video.muted) { e.stopImmediatePropagation(); video.muted = false; video.play().catch(() => {}); loudIs('on'); }
  }, true);

  // ---- what the station says the pane shows
  let said = '';
  const words = (text, button, onclick, more, cmd) => {
    // Said once: a button made again every second is one a tap can miss.
    const key = text + '\n' + (button || '') + '\n' + (more ? more[0] : '') + '\n' + (cmd || '');
    if (!msg.hidden && said === key) return;
    said = key;
    msg.replaceChildren(h('p', {}, text), h('div', { class: 'web-msg-row' },
      more ? h('button', { type: 'button', class: 'primary', onclick: more[1] }, more[0]) : null,
      button ? h('button', { type: 'button', onclick }, button) : null),
      // What keeps the barrier instead: one command, an administrator's.
      cmd ? h('div', { class: 'web-cmd' },
        h('p', { class: 'muted' }, 'To keep the barrier instead, an administrator runs this once in a terminal on the station (it asks for the password), and then you press Try again:'),
        h('pre', {}, cmd),
        h('button', { type: 'button', onclick: () => env.copy?.(cmd) }, 'Copy the command')) : null);
    msg.hidden = false;
  };
  // What the station offers for a browser it does not have: it is done
  // there, on the owner's word, given here.
  const retry = () => { msg.hidden = true; act('retry'); };
  const offer = (s) => env.onFrame ? null : s.fix === 'install' ? ['Download a browser', () => { words('Asking where a browser is to be had…'); act('install'); }]
    : s.fix === 'sandbox' ? ['Run it without its sandbox', () => { words('Starting the browser…'); act('unsandboxed'); }]
    : null;
  const apply = (s) => {
    if (s.rev === undefined) {
      // Not a page: it is starting, it has ended, or the station said why.
      words(s.error || 'The browser is not there.', s.starting || s.ended ? null : 'Try again', () => { msg.hidden = true; act('retry'); });
      return;
    }
    v.state = s; v.rev = s.rev;
    env.onFrame?.(s);
    if (v.stopped) return;
    loud.hidden = !s.sound || !window.RTCPeerConnection;
    // The station ended the stream (its browser was started again, say).
    if (v.live && s.sounding === false) hush('The page\'s sound stopped.');
    if (s.jpeg) { img.src = 'data:image/jpeg;base64,' + s.jpeg; v.seq = s.seq; img.hidden = false; }
    back.disabled = !s.can_back; fwd.disabled = !s.can_forward;
    again.textContent = s.loading ? '✕' : '↻';
    again.title = s.loading ? 'Stop loading' : 'Load this page again';
    again.setAttribute('aria-label', again.title);
    bar.classList.toggle('loading', !!s.loading);
    if (document.activeElement !== url && held !== url && url.value !== s.url) url.value = s.url === 'about:blank' ? '' : s.url;
    url.title = s.title || '';
    if (s.error) words(s.error, /^(Downloading|Unpacking|Asking) /.test(s.error) ? null : 'Try again', retry, offer(s), s.fix === 'sandbox' ? s.fix_cmd : null); else msg.hidden = true;
    if (s.note && s.note.id !== v.noted) { v.noted = s.note.id; env.toast(s.note.text); }
    saved(s.saved);
    question(s.dialog || (s.chooser ? { kind: 'file', ...s.chooser } : null));
  };
  // A question the page asks (alert, confirm, prompt): its words as text.
  let asked = null;
  const question = (d) => {
    const key = d ? JSON.stringify(d) : null;
    if (key === asked) return;
    asked = key;
    if (!d) { ask.hidden = true; ask.replaceChildren(); return; }
    if (d.kind === 'file') return chooser(d);
    const box = d.kind === 'prompt' ? h('input', { type: 'text', value: d.default || '', 'aria-label': 'Your answer' }) : null;
    const done = (accept) => { ask.hidden = true; asked = null; act('dialog', { accept, ...(box && accept ? { text: box.value } : {}) }); keys.focus({ preventScroll: true }); };
    ask.replaceChildren(h('form', { class: 'web-ask-box', onsubmit: (e) => { e.preventDefault(); done(true); } },
      h('small', { class: 'muted' }, 'The page says:'), h('p', {}, String(d.message || '')), box,
      h('div', { class: 'row end' }, d.kind === 'alert' ? null : h('button', { type: 'button', onclick: () => done(false) }, 'Cancel'), h('button', { class: 'primary', type: 'submit' }, 'OK'))));
    ask.hidden = false;
    (box || ask.querySelector('button.primary')).focus();
  };

  // The page asks for a file: one of this device's is sent to the pane's
  // station, and the page is given that.
  const give = async (files) => {
    if (!files.length) return;
    ask.replaceChildren(h('div', { class: 'web-ask-box' }, h('p', {}, files.length === 1 ? `Sending ${files[0].name}…` : `Sending ${files.length} files…`)));
    try {
      const paths = [];
      for (const f of files) {
        if (f.size > 64 * 1024 * 1024) throw new Error(`${f.name} is larger than 64 MB`);
        const bytes = new Uint8Array(await f.arrayBuffer());
        let bin = '';
        for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
        paths.push((await call('browser.do', { do: 'upload', name: f.name || 'file', data_b64: btoa(bin) })).path);
      }
      const r = await call('browser.do', { do: 'files', paths });
      if (r && r.ok === false) throw new Error(r.error);
    } catch (e) { env.toast(e.message, 'error'); act('nofiles'); }
    ask.hidden = true; asked = null;
  };
  const chooser = (d) => {
    const pick = h('input', { type: 'file', multiple: !!d.multiple, 'aria-label': d.multiple ? 'Files for the page' : 'A file for the page' });
    pick.addEventListener('change', () => give([...pick.files]));
    ask.replaceChildren(h('div', { class: 'web-ask-box' },
      h('p', {}, d.multiple ? 'The page asks for files. Choose them from this device, or drop them here.' : 'The page asks for a file. Choose one from this device, or drop it here.'), pick,
      h('div', { class: 'row end' }, h('button', { type: 'button', onclick: () => { ask.hidden = true; asked = null; act('nofiles'); } }, 'Cancel'))));
    ask.hidden = false;
  };
  // A file dropped on the pane is for the page, when the page asked for one.
  v.drop = (e) => {
    const files = [...(e.dataTransfer?.files || [])];
    if (!files.length) return;
    e.preventDefault();
    if (!v.state?.chooser) return env.toast('To give the page a file, press the page\'s own button for choosing one first.');
    give(v.state.chooser.multiple ? files : files.slice(0, 1));
  };
  // A file the page saved is on the station: said, with a way to this device.
  let savedId = null;
  const saved = (d) => {
    if ((d ? d.id : null) === savedId) return;
    savedId = d ? d.id : null;
    if (!d) { savedBar.hidden = true; savedBar.replaceChildren(); return; }
    savedBar.replaceChildren(h('span', {}, 'Saved on this station: ', h('b', {}, d.path)),
      env.download ? h('button', { type: 'button', class: 'mini', onclick: () => env.download(d.path, d.name) }, 'Save to this device') : null,
      h('button', { type: 'button', class: 'mini', 'aria-label': 'Dismiss', onclick: () => { savedBar.hidden = true; act('seen'); } }, '\u00d7'));
    savedBar.hidden = false;
  };

  const onScreen = () => !v.stopped && v.el.isConnected && !document.hidden;
  const loop = async () => {
    if (v.running) return;
    v.running = true;
    let first = true;
    try {
      while (onScreen()) {
        let s;
        try { s = await call('browser.frame', { after: first ? 0 : v.rev, have: first && !img.src ? 0 : v.seq, wait_ms: first ? 0 : 900, ...(v.live ? { still: true } : {}) }); }
        catch (e) { words(e.message || 'The station did not answer.'); await sleep(1500); continue; }
        if (!onScreen()) break;
        apply(s);
        if (first && s.rev !== undefined) { first = false; fitToMe(); }
        if (s.rev === undefined || s.error) { first = true; await sleep(700); }
      }
    } finally { v.running = false; }
  };
  // Asked again when the pane is back on screen, or the page is.
  const wake = setInterval(() => { if (v.stopped) clearInterval(wake); else if (onScreen()) loop(); }, 500);
  v.update = (p) => { v.pane = p; };
  v.stop = () => { document.removeEventListener('pointerdown', elsewhere, true); v.stopped = true; clearInterval(wake); if (v.pc) hush(); };
  return v;
}
