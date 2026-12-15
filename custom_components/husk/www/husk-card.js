// Husk-kort for Home Assistant-dashboard. Snakker med integrasjonen over WebSocket,
// så det virker uten egen innlogging, også på en skjerm på veggen.
const GROUPS = { forfalt: 'Forfalt', idag: 'I dag', uke: 'Denne uka', aktiv: 'Kan gjøres nå', senere: 'Senere', uten: 'Uten dato' };
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : '');

const CSS = `
:host{display:block}
ha-card{padding:16px;display:flex;flex-direction:column;gap:4px;height:100%;box-sizing:border-box;overflow:auto}
h2{margin:0 0 6px;font-size:22px;font-weight:600;line-height:1.2}
h3{margin:14px 0 2px;font-size:15px;font-weight:600;color:var(--secondary-text-color)}
h3.forfalt{color:var(--error-color)}h3.idag{color:var(--primary-color)}
.t{display:flex;align-items:center;gap:12px;padding:6px 0;border-top:1px solid var(--divider-color)}
.t.busy{opacity:.4}
button{font:inherit;color:inherit;border:0;background:none;cursor:pointer;-webkit-tap-highlight-color:transparent}
button:focus-visible,input:focus-visible{outline:2px solid var(--primary-color);outline-offset:2px}
.c{width:44px;height:44px;flex:none;border-radius:50%;border:2px solid var(--secondary-text-color);display:grid;place-items:center;padding:0}
.c.cal{border-color:transparent;color:var(--primary-color)}
.b{flex:1;min-width:0}.n{font-size:16px;font-weight:500;overflow-wrap:anywhere}.m{font-size:13px;color:var(--secondary-text-color)}
.d{font-size:13px;font-weight:500;color:var(--secondary-text-color);text-align:right;max-width:40%}.d.forfalt{color:var(--error-color)}
.e{padding:12px 0;color:var(--secondary-text-color)}
form{display:flex;gap:8px;margin:4px 0}
input{flex:1;min-width:0;min-height:44px;box-sizing:border-box;padding:0 14px;font:inherit;font-size:16px;color:var(--primary-text-color);background:var(--secondary-background-color);border:0;border-radius:10px}
.p{min-height:44px;padding:0 16px;border-radius:10px;font-weight:600;background:var(--primary-color);color:var(--text-primary-color,#fff)}
.who{display:flex;flex-wrap:wrap;gap:8px;align-items:center;padding:8px 0 10px 56px}
.who button{min-height:44px;padding:0 18px;border-radius:99px;font-weight:600;background:var(--secondary-background-color)}
.toast{display:flex;align-items:center;gap:12px;padding:8px 14px;border-radius:10px;background:var(--secondary-background-color);margin:4px 0}
.toast span{flex:1}.toast button{min-height:36px;color:var(--primary-color);font-weight:700}`;

class HuskCard extends HTMLElement {
  setConfig(c) {
    const show = c.show ?? ['forfalt', 'idag', 'uke', 'aktiv'];
    if (!Array.isArray(show) || show.some((x) => !GROUPS[x])) throw new Error('show kan inneholde: ' + Object.keys(GROUPS).join(', '));
    this._c = { title: 'Husk', add: true, ask_who: false, private: false, ...c, show };
    this._draw();
  }
  set hass(h) {
    const first = !this._h;
    const conn = h.connection !== this._h?.connection;
    this._h = h;
    if (first || conn) this._start();
  }
  connectedCallback() { if (this._h) this._start(); }
  disconnectedCallback() { this._stop(); }
  getCardSize() { return 6; }
  getGridOptions() { return { columns: 12, rows: 'auto', min_columns: 6 }; }
  static getStubConfig() { return { title: 'Husk' }; }

  _stop() {
    clearTimeout(this._retry);
    this._run = (this._run || 0) + 1;
    this._unsub?.then((u) => u?.()).catch(() => {});
    this._unsub = null;
  }
  _start() {
    this._stop();
    if (!this.isConnected) return;
    const run = this._run;
    this._load();
    this._unsub = this._h.connection.subscribeMessage(() => this._load(), { type: 'husk/subscribe' });
    this._unsub.catch(() => { if (run === this._run) this._retry = setTimeout(() => this._start(), 10000); });
  }
  async _load() {
    try {
      this._s = await this._h.callWS({ type: 'husk/state' });
      this._e = '';
    } catch (e) {
      this._e = e.code === 'unknown_command' ? 'Husk-integrasjonen er ikke lastet inn.' : e.message || 'Får ikke kontakt med Husk.';
    }
    this._draw();
  }
  _say(msg, undo) {
    clearTimeout(this._tt);
    this._toast = { msg, undo };
    this._tt = setTimeout(() => { this._toast = null; this._draw(); }, 8000);
  }
  async _act(id, action, by) {
    const t = this._s.tasks.find((x) => x.id === id);
    this._busy = id; this._who = null; this._draw();
    try {
      const r = await this._h.callWS({ type: 'husk/act', task_id: id, action, due: t?.due ?? null, by: by ?? null });
      if (action === 'done') this._say(r.status === 'open' ? `Gjort. Neste gang ${r.due_text}.` : `«${r.title}» er gjort.`, id);
      else this._toast = null;
    } catch (e) { this._say(e.message || 'Noe gikk galt.'); }
    this._busy = null;
    await this._load();
  }
  async _add(text) {
    if (!text.trim()) return;
    try {
      const r = await this._h.callWS({ type: 'husk/quick', text });
      this._text = ''; this._say(r.speech);
    } catch (e) { this._say(e.message || 'Noe gikk galt.'); }
    await this._load();
  }

  _draw() {
    if (!this._c) return;
    if (!this.shadowRoot) {
      const r = this.attachShadow({ mode: 'open' });
      r.addEventListener('click', (ev) => this._click(ev));
      r.addEventListener('submit', (ev) => { ev.preventDefault(); this._add(this._text || ''); });
      r.addEventListener('input', (ev) => { this._text = ev.target.value; });
    }
    const typing = this.shadowRoot.activeElement?.tagName === 'INPUT';
    const s = this._s, c = this._c;
    let h = c.title ? `<h2>${esc(c.title)}</h2>` : '';
    if (this._e) h += `<div class="e" role="alert">${esc(this._e)}</div>`;
    if (c.add) h += `<form><input aria-label="Legg til" placeholder="Legg til, f.eks. «tannlegen 3. mars»" maxlength="300" autocomplete="off" value="${esc(this._text)}"><button class="p">Legg til</button></form>`;
    if (this._toast) h += `<div class="toast" role="status"><span>${esc(this._toast.msg)}</span>${this._toast.undo ? '<button data-undo>Angre</button>' : ''}</div>`;
    if (s) {
      const privat = new Set(s.lists.filter((l) => !l.shared).map((l) => l.id));
      const tasks = s.tasks.filter((t) => (c.private || !privat.has(t.list_id)) && (!c.list || t.list === c.list));
      let n = 0;
      for (const g of c.show) {
        const items = tasks.filter((t) => t.bucket === g);
        if (!items.length) continue;
        n += items.length;
        h += `<h3 class="${g}">${GROUPS[g]}</h3>`;
        for (const t of items) {
          const due = g === 'forfalt' && t.days_late > 0 ? `${t.days_late} ${t.days_late === 1 ? 'dag' : 'dager'} over` : g === 'idag' && t.due.length === 10 ? '' : cap(t.due_text);
          h += `<div class="t ${this._busy === t.id ? 'busy' : ''}">${t.kind === 'event' ? '<span class="c cal"><ha-icon icon="mdi:calendar"></ha-icon></span>' : `<button class="c" data-done="${t.id}" aria-label="Marker som gjort: ${esc(t.title)}"></button>`}<div class="b"><div class="n">${esc(t.title)}</div>${t.repeat_text ? `<div class="m">${esc(t.repeat_text)}</div>` : ''}</div><div class="d ${g}">${esc(due)}</div></div>`;
          if (this._who === t.id) h += `<div class="who">Hvem gjorde det? ${s.users.map((u) => `<button data-by="${u.id}">${esc(u.name)}</button>`).join('')}<button data-cancel>Avbryt</button></div>`;
        }
      }
      if (!n) h += '<div class="e">Alt er gjort. Bra jobba!</div>';
    } else if (!this._e) h += '<div class="e">Henter …</div>';
    this.shadowRoot.innerHTML = `<style>${CSS}</style><ha-card>${h}</ha-card>`;
    if (typing) { const i = this.shadowRoot.querySelector('input'); i?.focus(); i?.setSelectionRange(i.value.length, i.value.length); }
  }
  _click(ev) {
    const b = ev.target.closest?.('button');
    if (!b) return;
    const d = b.dataset;
    if (d.done) {
      const id = Number(d.done);
      if (this._busy) return;
      if (this._c.ask_who && this._s.users.length > 1) { this._who = this._who === id ? null : id; this._draw(); } else this._act(id, 'done');
    } else if (d.by) this._act(this._who, 'done', Number(d.by));
    else if ('cancel' in d) { this._who = null; this._draw(); }
    else if ('undo' in d) this._act(this._toast.undo, 'undo');
  }
}

// Home Assistant bytter ut window.customElements mens siden starter. Registreres kortet før det,
// finner dashboardet det aldri («Configuration error»). Derfor venter vi til appen selv er registrert.
const register = () => {
  if (!customElements.get('husk-card')) customElements.define('husk-card', HuskCard);
};
Promise.race([
  customElements.whenDefined('home-assistant'),
  new Promise((done) => setTimeout(done, 15000)),
]).then(register);
window.customCards ||= [];
if (!window.customCards.some((c) => c.type === 'husk-card')) {
  window.customCards.push({ type: 'husk-card', name: 'Husk', description: 'Felles gjøremål: forfalt, i dag og denne uka.' });
}
