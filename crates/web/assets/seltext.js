// The live screen as text the device can select.
//
// The terminal library draws its screen itself and selects with a mouse: a
// finger held on it selected nothing, and the device's own Copy never came
// up. Its rows cannot be what a finger selects: they are made again whenever
// a row is drawn, and a finger never lands on them (app.css).
//
// So on a device with a finger the screen has a second layer, over the rows:
// the same lines as plain text, in the terminal's font and row height, not
// seen (its colour is none), and selectable as any text on a page is. What is
// held is a word of the screen; the device's handles, its Copy and its Share
// are its own. The history above the screen is selected the same way
// (hist.js), and a selection runs from one into the other.
//
// While something in the layer is selected its lines stay as they were, so
// what is copied is what was marked, though the pane goes on printing. They
// are brought up to date when the selection is let go of.
//
// Everything is put on the page as text: the screen is data.

export class ScreenText {
  constructor(term) {
    this.term = term;
    this.el = document.createElement('div');
    this.el.className = 'term-seltext';
    // A screen reader has the terminal's own reading of the screen.
    this.el.setAttribute('aria-hidden', 'true');
    this.rows = [];
    this.stale = false;
    this._changed = () => { if (this.stale && !this.selecting()) this.sync(); };
  }

  mount() {
    const screen = this.term.element?.querySelector('.xterm-screen');
    if (!screen) return this;
    screen.append(this.el);
    this._render = this.term.onRender(() => this.sync());
    document.addEventListener('selectionchange', this._changed);
    this.look();
    return this;
  }

  // Whether a selection begins or ends in the layer.
  selecting() {
    const s = document.getSelection && document.getSelection();
    return !!s && !s.isCollapsed && (this.el.contains(s.anchorNode) || this.el.contains(s.focusNode));
  }

  // The terminal's font and the height of one of its rows.
  look() {
    const o = this.term.options, s = this.el.style;
    s.fontFamily = o.fontFamily;
    s.fontSize = o.fontSize + 'px';
    s.fontWeight = String(o.fontWeight || 'normal');
    s.letterSpacing = o.letterSpacing ? o.letterSpacing + 'px' : '';
    const row = this.term.element?.querySelector('.xterm-rows > div');
    const th = row ? parseFloat(getComputedStyle(row).height) || 0 : 0;
    if (th > 0) s.setProperty('--th', th + 'px');
    this.sync();
  }

  // The lines of the screen, each up to its last character. A row whose
  // text is as it was is not touched.
  sync() {
    if (this.selecting()) { this.stale = true; return; }
    this.stale = false;
    const t = this.term, b = t.buffer.active;
    while (this.rows.length < t.rows) { const r = document.createElement('div'); this.rows.push(r); this.el.append(r); }
    while (this.rows.length > t.rows) this.rows.pop().remove();
    for (let y = 0; y < t.rows; y += 1) {
      const line = b.getLine(b.viewportY + y), text = line ? line.translateToString(true) : '';
      if (this.rows[y].textContent !== text) this.rows[y].textContent = text;
    }
  }

  dispose() {
    document.removeEventListener('selectionchange', this._changed);
    if (this._render) this._render.dispose();
    this.el.remove();
  }
}
