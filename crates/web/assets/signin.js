// A login is still the CLI's. The deck chooses a browser, never collects a
// grant or types an answer. Only a person pressing a button can navigate.
import { h, dialog, toast, copyText } from './ui.js';
import { browserFace } from './browser.js';

const providers = {
  claude: ['claude.ai', 'claude.com', 'console.anthropic.com', 'platform.claude.com'],
  codex: ['auth.openai.com', 'chatgpt.com'],
  antigravity: ['accounts.google.com', 'antigravity.google'],
};

function providerLink(agent, raw) {
  try {
    const u = new URL(raw);
    if (u.protocol !== 'https:' || u.username || u.password || u.port || !providers[agent]?.includes(u.hostname)) return null;
    if (!/\/(?:oauth2?|o|auth|login|device|signin)(?:\/|$)/i.test(u.pathname)) return null;
    return u;
  } catch { return null; }
}

// Only join rows xterm identifies as a single wrapped line. A hard line
// break could otherwise append a prompt or another URL to an authorization.
function printed(t) {
  const b = t.term.buffer.active;
  let screen = '';
  let first = b.baseY;
  while (first > 0 && b.getLine(first)?.isWrapped && b.baseY - first < 128) first--;
  for (let y = first; y < b.length; y++) {
    const line = b.getLine(y);
    if (line) screen += (line.isWrapped ? '' : '\n') + line.translateToString(true);
  }
  const urls = screen.match(/https:\/\/[^\s<>"`]+/g) || [];
  for (const raw of urls.reverse()) {
    const url = providerLink(t.pane.agent, raw);
    if (url) return url;
  }
  return null;
}

function callback(url) {
  try {
    const u = new URL(url.searchParams.get('redirect_uri'));
    if (u.protocol === 'http:' && ['localhost', '127.0.0.1', '[::1]'].includes(u.hostname) && u.port) return u;
  } catch { /* A provider's manual page has no callback. */ }
  return null;
}

export function watchSignIn(t) {
  if (!providers[t.pane.agent] || (!t.control && !t.opts.typeWhileWatching)) return;
  // OSC 8 links carry their own target. Plain URLs need an xterm provider.
  t.term.options.linkHandler = {
    activate(event, uri) {
      event.preventDefault();
      const url = providerLink(t.pane.agent, uri);
      if (url) choose(t, url);
      else if (/^https?:\/\//i.test(uri) && window.confirm('Open this link?\n' + uri)) window.open(uri, '_blank', 'noopener,noreferrer');
    }
  };
  t.term.registerLinkProvider({
    provideLinks(y, done) {
      const b = t.term.buffer.active;
      let first = y - 1;
      while (first > 0 && b.getLine(first)?.isWrapped) first--;
      let text = '', row = first;
      do { text += b.getLine(row++)?.translateToString(false) || ''; } while (b.getLine(row)?.isWrapped);
      const links = [];
      for (const match of text.matchAll(/https:\/\/[^\s<>"`]+/g)) {
        const url = providerLink(t.pane.agent, match[0]);
        if (!url) continue;
        const pos = i => ({ x: 1 + i % t.term.cols, y: first + 1 + Math.floor(i / t.term.cols) });
        links.push({ text: match[0], range: { start: pos(match.index), end: pos(match.index + match[0].length - 1) },
          activate: () => choose(t, url) });
      }
      done(links);
    }
  });
  let timer, dismissed, found;
  const hide = () => { dismissed = t.pane.signin || found?.href; bar.hidden = true; };
  t.hideSignIn = hide;
  const bar = h('div', { class: 'signin-strip', hidden: true },
    h('button', { type: 'button', class: 'primary', onclick: () => choose(t) }, 'Open sign-in…'),
    h('button', { type: 'button', 'aria-label': 'Hide sign-in shortcut', onclick: hide }, '✕'));
  t.el.append(bar);
  const update = () => {
    const key = t.pane.signin || found?.href;
    if (!t.pane.signin && dismissed && dismissed.startsWith('login-')) dismissed = found?.href;
    bar.hidden = t.pane.exited || !key || key === dismissed;
    if (!key) dismissed = null;
  };
  t.signIn = (url) => choose(t, url);
  t.refreshSignIn = update;
  t.term.onWriteParsed(() => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (t.disposed) return;
      found = printed(t);
      update();
    }, 220);
  });
  update();
}

export function chatSignIn(api, station, pane, focus, raw) {
  const url = raw && providerLink(pane.agent, raw);
  if (pane.exited || (raw ? !url : !pane.signin)) return false;
  choose({ api, station, pane, focus }, url);
  return true;
}

let choosing = false;
async function choose(t, clicked) {
  if (choosing || document.querySelector('.signin-choices,.signin-browser')) return;
  choosing = true;
  // A resize can replace the terminal while the remote station replies.
  // Keep the request tied to its route and pane, not a particular xterm.
  const route = location.hash;
  try { await showChoices(t, clicked, route); } finally { choosing = false; }
}

async function showChoices(t, clicked, route) {
  const { station, pane } = t;
  const ticket = pane.signin;
  const focus = () => {
    if (!t.disposed) return t.focus();
    const current = [...document.querySelectorAll('.pane')].map(el => el.paneTerm)
      .find(term => term?.station === station && term.pane.id === pane.id);
    current?.focus();
  };
  const request = (action) => t.api.on(station, 'signin.request', { pane: pane.id, ticket, action });
  let manual = clicked || (t.term && printed(t));
  // Claude prints a short fallback link distinct from its automatic
  // authorization URL. Chat has no xterm buffer to read it from.
  if (!manual && !t.term && pane.agent === 'claude' && ticket) {
    try {
      const { lines } = await t.api.on(station, 'pane.text', { pane: pane.id });
      const short = lines.join('\n').match(/https:\/\/claude\.ai\/oauth\/[a-zA-Z0-9_-]+(?=\s|$)/g);
      if (short) manual = providerLink(pane.agent, short.at(-1));
    } catch { /* The automatic request is independent of terminal text. */ }
  }
  let automatic = null;
  if (ticket) {
    try { automatic = providerLink(pane.agent, (await request('get')).url); }
    catch (err) { toast(err.message, 'error'); }
  }
  if (location.hash !== route) return;
  // Prefer the intact launch request over a terminal-wrapped copy of it.
  const device = automatic && (!manual || callback(manual)) ? automatic : manual;
  const back = automatic && callback(automatic);
  const key = 'spandeck.signin.' + station + '.' + pane.agent;
  let saved;
  try { saved = localStorage.getItem(key); } catch { /* optional */ }
  const remember = h('input', { type: 'checkbox', checked: !!saved });
  const name = pane.agent_name || pane.agent;
  dialog('Sign in to ' + name, (close) => {
    const option = (id, label, detail, disabled, action) => {
      const preferred = saved === id && !disabled;
      return h('button', { type: 'button', disabled, class: 'signin-option' + (preferred ? ' preferred' : ''), dataset: { choice: id },
        onclick: () => {
          try { if (remember.checked) localStorage.setItem(key, id); else localStorage.removeItem(key); } catch { /* private browsing */ }
          close(); action();
        } }, h('b', {}, label + (preferred ? ' · Preferred' : '')), h('span', {}, detail));
    };
    const stationOption = option('station', 'On station ' + station, back
      ? 'Approve at ' + automatic.hostname + ' in a private browser on the agent’s station. Return automatically.'
      : pane.agent === 'antigravity' ? 'Use your own browser for Google sign-in.'
      : 'Requires a new browser request from the agent on a supported station.', !back,
      () => stationBrowser(t, automatic, back, request, focus).catch(err => toast(err.message, 'error')));
    const deviceOption = option('device', 'On this device', !device ? 'Waiting for a sign-in link in the terminal.'
      : callback(device) ? 'Open ' + device.hostname + '. The automatic return only works on the agent’s machine.'
      : 'Open ' + device.hostname + ' in a new tab. The provider may give you a code to paste in Terminal.',
      !device, () => window.open(device.href, '_blank', 'noopener,noreferrer'));
    const byHand = option('manual', 'Finish manually', pane.agent === 'codex'
      ? 'For a remote machine, choose Sign in with Device Code in Codex or run codex login --device-auth in a shell.'
      : pane.agent === 'antigravity' ? 'Use the printed link, then paste the code in Terminal. In a shell, agy login --no-browser requests a code.'
      : 'Follow the instructions in Terminal. Paste the provider’s code only at the sign-in prompt.',
      false, focus);
    const choices = back ? [stationOption, deviceOption, byHand] : [deviceOption, byHand, stationOption];
    choices.sort((a, b) => Number(b.classList.contains('preferred')) - Number(a.classList.contains('preferred')));
    return h('div', { class: 'signin-choices' },
      h('p', {}, pane.name + ' · ' + station), ...choices,
      h('label', {}, remember, ' Remember my preference for this agent here'),
      device && h('button', { onclick: () => copyText(device.href, 'Copied sign-in link') }, 'Copy sign-in link'),
      ticket && h('button', { onclick: () => { close(); request('dismiss').catch(err => toast(err.message, 'error')); } }, 'Dismiss request'));
  });
}

async function stationBrowser(t, url, back, request, focus) {
  if (choosing) return;
  choosing = true;
  const route = location.hash;
  let pane;
  try { pane = await request('open'); } finally { choosing = false; }
  const call = (method, params) => t.api.on(t.station, method, params);
  let web, sent = false, stopped = false, timeout, startup;
  const stop = () => {
    if (stopped) return;
    stopped = true;
    clearTimeout(timeout); clearTimeout(startup);
    web?.stop();
    call('pane.close', { pane: pane.id }).catch(() => toast('Could not close the sign-in pane. It expires automatically.', 'error'));
  };
  if (location.hash !== route) return stop();
  const d = dialog('Sign in on ' + t.station, (close, body) => {
    body.parentElement.classList.add('signin-browser');
    const origin = h('span', { class: 'signin-origin' }, t.station + ' · Starting private browser…');
    const finish = () => { close(); if (location.hash === route) focus(); };
    web = browserFace(pane, { call, toast, copy: text => copyText(text), onFocus: () => {},
      onFrame: (s) => {
        if (stopped || s.error) return;
        if (sent && !s.private) {
          finish();
          toast('The private browser restarted. Choose a browser again.', 'error');
          return;
        }
        if (!sent) {
          if (!s.private) return;
          sent = true; clearTimeout(startup);
          origin.textContent = t.station + ' · ' + url.origin;
          call('browser.do', { pane: pane.id, do: 'navigate', url: url.href }).catch(err => { finish(); toast(err.message, 'error'); });
          return;
        }
        let at;
        try { at = new URL(s.url); } catch { return; }
        origin.textContent = t.station + ' · ' + (at.host ? at.origin : 'Waiting for sign-in page…');
        if (!s.loading && at.origin === back.origin && (at.pathname === back.pathname || (t.pane.agent === 'codex' && at.pathname === '/success'))) {
          finish();
          t.hideSignIn?.();
          request('dismiss').catch(() => {});
          toast('Returned to the agent. Check its sign-in result.');
        }
      } });
    return h('div', { class: 'signin-window' }, h('div', { class: 'signin-tools' }, origin, web.el.querySelector('.web-kbd'),
      h('button', { onclick: finish }, 'Back to agent')), web.el);
  }, { wide: true, onClose: stop });
  startup = setTimeout(() => {
    if (!sent && !stopped) {
      d.close();
      toast('Private browser unavailable. Check the station’s Web browser settings or use this device.', 'error');
    }
  }, 30000);
  timeout = setTimeout(() => { d.close(); toast('Sign-in timed out. Start again in the agent.'); }, 600000);
}
