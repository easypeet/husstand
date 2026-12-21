// Husk-kort for Home Assistant-dashboard. Snakker med integrasjonen over WebSocket,
// så det virker uten egen innlogging, også på en skjerm på veggen.
const GROUPS = { forfalt: 'Over fristen', idag: 'I dag', uke: 'Denne uka', aktiv: 'Kan gjøres nå', senere: 'Senere', uten: 'Uten dato', neste: 'Kommer' };
// Det som skal gjøres nå, står for seg. Resten er til orientering.
const LATER = new Set(['neste', 'senere', 'uten']);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : '');
const day = (iso) => new Date(iso).toLocaleDateString('nb-NO', { day: 'numeric', month: 'short' });
const days = (a, b) => Math.round((Date.parse(a.slice(0, 10)) - Date.parse(b.slice(0, 10))) / 864e5);
const MIC = '<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><path fill="currentColor" d="M12 2a3 3 0 0 1 3 3v6a3 3 0 0 1-6 0V5a3 3 0 0 1 3-3m7 9c0 3.53-2.61 6.44-6 6.93V21h-2v-3.07c-3.39-.49-6-3.4-6-6.93h2a5 5 0 0 0 10 0z"/></svg>';

// Ikon ut fra ordene i tittelen. Første treff vinner, så det mest spesifikke står først.
const ICONS = [
  [/røykvarsl/, 'mdi:smoke-detector-variant'], [/brann|slukk/, 'mdi:fire-extinguisher'],
  [/avfukt/, 'mdi:air-humidifier'], [/varmepumpe/, 'mdi:heat-pump'], [/filter|kjøkkenvift|ventila/, 'mdi:air-filter'],
  [/takrenne|nedløp|\btak/, 'mdi:home-roof'], [/\bmal(e|ing)\b|beis/, 'mdi:format-paint'],
  [/plomme|morell|bær|eple|pære|frukt/, 'mdi:fruit-cherries'], [/\brose/, 'mdi:flower'],
  [/\bså\b|frø|etterså/, 'mdi:seed'], [/plen|gress|gjødsl|klipp/, 'mdi:grass'], [/beskj|trær|\btre\b|busk|hekk/, 'mdi:tree'],
  [/vanne|plante|kaktus|blomst/, 'mdi:watering-can'], [/løv|rake/, 'mdi:leaf'], [/snø|måk|strø/, 'mdi:snowflake'],
  [/tannlege|tann/, 'mdi:tooth'], [/lege|vaksine|resept|apotek/, 'mdi:stethoscope'], [/frisør|klipp håret/, 'mdi:content-cut'],
  [/strøm|norgespris|elhub/, 'mdi:lightning-bolt'], [/betal|faktura|regning|skatt|forsikring/, 'mdi:cash'],
  [/søppel|avfall|boss|papir|glass og metall/, 'mdi:trash-can'], [/klesvask|vaskemaskin/, 'mdi:washing-machine'],
  [/vask|rengjør|støvsug|\bbad\b/, 'mdi:broom'], [/\bbil|dekk|eu-kontroll/, 'mdi:car'], [/sykkel/, 'mdi:bicycle'],
  [/pipe|feie|peis|\bved\b/, 'mdi:fireplace'], [/batteri/, 'mdi:battery'], [/bursdag|gave/, 'mdi:cake-variant'],
  [/kjøp|handle|bestill/, 'mdi:cart'], [/rydd|\bbod|loft|kjeller/, 'mdi:package-variant'], [/vann|lekk|rør|sluk/, 'mdi:water'],
  [/skole|barnehage|foreldremøte/, 'mdi:school'], [/ring|telefon/, 'mdi:phone'], [/reise|fly|ferie|pass/, 'mdi:airplane'],
];
const icon = (t) => {
  const s = String(t.title).toLowerCase();
  for (const [re, i] of ICONS) if (re.test(s)) return i;
  if (t.kind === 'event') return 'mdi:calendar';
  return /hage/i.test(t.list || '') ? 'mdi:sprout' : 'mdi:clipboard-check-outline';
};

// Hvor mye det haster: 3 rødt (over fristen), 2 oransje (i dag eller helt på tampen),
// 1 gult (denne uka, eller har ligget lenge), 0 rolig.
const urgency = (t, g, today) => {
  if (g === 'forfalt') return 3;
  if (g === 'idag') return 2;
  if (LATER.has(g) || !t.due) return 0;
  const left = days(t.due, today);
  if (left <= 2) return 2;
  if (g === 'uke' || left <= 7) return 1;
  if (t.start && days(t.due, t.start) > 0 && days(today, t.start) / days(t.due, t.start) >= 0.6) return 1;
  return 0;
};
const dueText = (t, g, today) => {
  if (g === 'forfalt' && t.days_late > 0) return `${t.days_late} ${t.days_late === 1 ? 'dag' : 'dager'} over`;
  if (g === 'idag') return t.due.length > 10 ? `Kl. ${t.due.slice(11, 16)}` : 'I dag';
  if (g === 'aktiv' && t.due) {
    const left = days(t.due, today);
    return left <= 0 ? 'Siste dag' : `${left} ${left === 1 ? 'dag' : 'dager'} igjen`;
  }
  return cap(t.due_text);
};

const CSS = `
:host{display:block;--u0:var(--secondary-text-color);--u1:#f2cf2e;--u2:#ff8a1f;--u3:var(--error-color,#db4437);--ok:var(--success-color,#43a047)}
ha-card{padding:16px 18px;display:flex;flex-direction:column;gap:6px;height:100%;box-sizing:border-box;overflow:auto;container-type:inline-size}
header{display:flex;align-items:center;gap:10px;flex-wrap:wrap;margin-bottom:4px}
h2{margin:0;font-size:24px;font-weight:700;line-height:1.2;flex:1}
.pill{display:inline-flex;align-items:center;gap:6px;min-height:32px;padding:0 12px;border-radius:99px;font-size:15px;font-weight:700;color:var(--u);background:color-mix(in srgb,var(--u) 18%,transparent)}
.pill ha-icon{--mdc-icon-size:18px}
h3{margin:14px 0 4px;font-size:14px;font-weight:700;letter-spacing:.04em;text-transform:uppercase;color:var(--secondary-text-color)}
h3.forfalt{color:var(--u3)}h3.idag{color:var(--u2)}
.cols{display:grid;grid-template-columns:1fr;gap:0 28px;align-items:start}
.col>h3:first-child{margin-top:8px}
.t{--u:var(--u0);display:flex;align-items:center;gap:12px;padding:8px 8px 8px 10px;margin:4px 0;border-radius:12px;border-left:4px solid transparent}
.t.u1,.t.u2,.t.u3{border-left-color:var(--u);background:color-mix(in srgb,var(--u) 9%,transparent)}
.t.u1{--u:var(--u1)}.t.u2{--u:var(--u2)}.t.u3{--u:var(--u3)}.t.u3{background:color-mix(in srgb,var(--u) 16%,transparent)}
.t.busy{opacity:.4}
button{font:inherit;color:inherit;border:0;background:none;cursor:pointer;-webkit-tap-highlight-color:transparent}
button:focus-visible,input:focus-visible{outline:2px solid var(--primary-color);outline-offset:2px}
.i{width:42px;height:42px;flex:none;border-radius:50%;display:grid;place-items:center;color:var(--u);background:color-mix(in srgb,var(--u) 20%,transparent);--mdc-icon-size:24px}
.b{flex:1;min-width:0;display:flex;align-items:center;gap:12px;text-align:left;padding:0}
.b>div{min-width:0}
.n{font-size:17px;font-weight:600;line-height:1.25;overflow-wrap:break-word}.m{font-size:13px;color:var(--secondary-text-color)}.dm b{font-weight:700}.u1 .dm b,.u2 .dm b,.u3 .dm b{color:var(--u)}
.d{display:none;font-size:14px;font-weight:700;color:var(--secondary-text-color);text-align:right;max-width:34%;flex:none}
.u1 .d,.u2 .d,.u3 .d{color:var(--u)}
.c{width:46px;height:46px;flex:none;border-radius:50%;border:2px solid var(--secondary-text-color);display:grid;place-items:center;padding:0;color:var(--secondary-text-color);--mdc-icon-size:26px}
.u1 .c,.u2 .c,.u3 .c{border-color:var(--u);color:var(--u)}
.x{padding:0 8px 10px 68px;display:flex;flex-direction:column;gap:8px}.x p{margin:0;font-size:15px;line-height:1.4;white-space:pre-line;overflow-wrap:anywhere}.x .m{margin:0}
.x button{align-self:flex-start;min-height:40px;padding:0 16px;border-radius:99px;font-weight:600;background:var(--secondary-background-color)}
.acts{display:flex;flex-wrap:wrap;gap:8px}.x .acts button{align-self:auto}
.x button.del{color:var(--u3)}.x button.danger{background:var(--u3);color:#fff}
.ask{display:flex;flex-direction:column;gap:8px;font-weight:600}
form.ed{flex-direction:column;gap:10px;padding:4px 8px 12px 68px;margin:0}
form.ed label{display:flex;flex-direction:column;gap:4px;font-size:13px;font-weight:600;color:var(--secondary-text-color)}
form.ed .two{display:grid;grid-template-columns:1fr 1fr;gap:10px}
form.ed input,form.ed select,form.ed textarea{flex:none;width:100%;min-height:46px;box-sizing:border-box;padding:0 12px;font:inherit;font-size:16px;color:var(--primary-text-color);background:var(--secondary-background-color);border:0;border-radius:10px}
form.ed textarea{padding:10px 12px;min-height:80px;resize:vertical}
form.ed .acts button:not(.p){min-height:46px;padding:0 16px;border-radius:10px;font-weight:600;background:var(--secondary-background-color)}
form.ed .err{color:var(--u3);font-weight:600}
.e{padding:12px 0;color:var(--secondary-text-color)}
.fri{display:flex;align-items:center;gap:12px;padding:14px 10px;font-size:17px;font-weight:600;color:var(--ok)}.fri ha-icon{--mdc-icon-size:30px}
form{display:flex;gap:8px;margin:2px 0}
input{flex:1;min-width:0;min-height:46px;box-sizing:border-box;padding:0 14px;font:inherit;font-size:16px;color:var(--primary-text-color);background:var(--secondary-background-color);border:0;border-radius:10px}
.mic{width:46px;height:46px;flex:none;border-radius:10px;display:grid;place-items:center;padding:0;background:var(--secondary-background-color);color:var(--primary-color)}
.p{min-height:46px;padding:0 16px;border-radius:10px;font-weight:600;background:var(--primary-color);color:var(--text-primary-color,#fff)}
.who{display:flex;flex-wrap:wrap;gap:8px;align-items:center;padding:4px 8px 10px 68px}
.who button{min-height:44px;padding:0 18px;border-radius:99px;font-weight:600;background:var(--secondary-background-color)}
.toast{display:flex;align-items:center;gap:12px;padding:8px 14px;border-radius:10px;background:var(--secondary-background-color);margin:4px 0}
.toast span{flex:1}.toast button{min-height:36px;color:var(--primary-color);font-weight:700}
@container (min-width:520px) and (max-width:759px){.d{display:block}.dm{display:none}}
@container (min-width:760px){.cols.two{grid-template-columns:minmax(0,1.15fr) minmax(0,1fr)}h2{font-size:28px}.n{font-size:18px}.m{font-size:14px}}
@container (min-width:960px){.d{display:block;font-size:15px}.dm{display:none}}`;

class HuskCard extends HTMLElement {
  setConfig(c) {
    const show = c.show ?? ['forfalt', 'idag', 'uke', 'aktiv'];
    if (!Array.isArray(show) || show.some((x) => !GROUPS[x])) throw new Error('show kan inneholde: ' + Object.keys(GROUPS).join(', '));
    const hide = c.hide_users ?? [];
    if (!Array.isArray(hide)) throw new Error('hide_users må være en liste med navn');
    this._c = { title: 'Husk', add: true, mic: false, pipeline: 'preferred', next: 4, ask_who: false, private: false, ...c, show, hide_users: hide.map((x) => String(x).toLowerCase()) };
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
    this._busy = id; this._who = null; this._open = null; this._draw();
    try {
      const r = await this._h.callWS({ type: 'husk/act', task_id: id, action, due: t?.due ?? null, by: by ?? null });
      if (action === 'done') this._say(r.status === 'open' ? `Gjort. Neste gang ${r.due_text}.` : `«${r.title}» er gjort.`, id);
      else if (action === 'skip') this._say(`Hoppet over. Neste gang ${r.due_text}.`, id);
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

  // Åpner Assist og lytter. I appen på nettbrett og telefon brukes den innebygde taleskjermen.
  _listen() {
    this.dispatchEvent(new CustomEvent('hass-action', {
      bubbles: true,
      composed: true,
      detail: { action: 'tap', config: { tap_action: { action: 'assist', pipeline_id: this._c.pipeline, start_listening: true } } },
    }));
  }

  _startEdit(t) {
    const [due, time] = (t.due || '').split('T');
    this._edit = { id: t.id, title: t.title, due: due || '', time: (time || '').slice(0, 5), start: t.start || '', notes: t.notes || '', list_id: String(t.list_id), err: '' };
    this._del = null;
    this._draw();
    this.shadowRoot.querySelector('form.ed input[name=title]')?.focus();
  }
  _form(t) {
    const e = this._edit;
    const lists = this._s.lists.map((l) => `<option value="${l.id}" ${String(l.id) === e.list_id ? 'selected' : ''}>${esc(l.name)}${l.shared ? '' : ' (privat)'}</option>`).join('');
    const v = (k) => `name="${k}" value="${esc(e[k])}"`;
    return `<form class="ed" data-form="${t.id}" aria-label="Endre ${esc(t.title)}">
      <label>Hva<input ${v('title')} maxlength="200" required autocomplete="off"></label>
      <div class="two"><label>${t.kind === 'event' ? 'Dato' : 'Frist'}<input type="date" ${v('due')}></label><label>Klokka<input type="time" ${v('time')}></label></div>
      ${t.kind === 'event' ? '' : `<label>Kan gjøres fra<input type="date" ${v('start')}></label>`}
      <label>Liste<select name="list_id">${lists}</select></label>
      <label>Notater<textarea name="notes" rows="3" maxlength="2000">${esc(e.notes)}</textarea></label>
      ${e.err ? `<div class="err" role="alert">${esc(e.err)}</div>` : ''}
      <div class="acts"><button class="p" type="submit">Lagre</button><button type="button" data-ecancel>Avbryt</button></div>
    </form>`;
  }
  async _save() {
    const e = this._edit;
    if (!e || this._busy) return;
    if (!e.title.trim()) { e.err = 'Skriv hva som skal gjøres.'; this._draw(); return; }
    if (e.time && !e.due) { e.err = 'Velg en dato for klokkeslettet.'; this._draw(); return; }
    if (e.start && e.due && e.start > e.due) { e.err = '«Kan gjøres fra» må være før fristen.'; this._draw(); return; }
    this._busy = e.id; this._draw();
    try {
      await this._h.callWS({
        type: 'husk/update', task_id: e.id, title: e.title.trim(), notes: e.notes,
        due: e.due ? (e.time ? `${e.due}T${e.time}` : e.due) : null,
        start: e.start && e.due ? e.start : null, list_id: Number(e.list_id),
      });
      this._edit = null; this._say('Lagret.');
    } catch (err) { e.err = err.message || 'Kunne ikke lagre.'; }
    this._busy = null;
    await this._load();
  }
  async _delete(id) {
    const t = this._s.tasks.find((x) => x.id === id);
    this._busy = id; this._del = null; this._draw();
    try {
      await this._h.callWS({ type: 'husk/delete', task_id: id });
      this._open = null; this._say(`«${t?.title ?? 'Oppgaven'}» er slettet.`);
    } catch (err) { this._say(err.message || 'Kunne ikke slette.'); }
    this._busy = null;
    await this._load();
  }

  _row(t, g, users) {
    const s = this._s;
    const u = urgency(t, g, s.today);
    const due = esc(dueText(t, g, s.today));
    // På smale kort står fristen under tittelen, på brede til høyre.
    const rest = [t.repeat_text, s.lists.filter((l) => l.shared).length > 1 && !this._c.list ? t.list : ''].filter(Boolean).map(esc).join(' · ');
    const meta = (due ? `<span class="dm"><b>${due}</b>${rest ? ' · ' : ''}</span>` : '') + rest;
    let h = `<div class="t u${u} ${this._busy === t.id ? 'busy' : ''}"><button class="b" data-open="${t.id}" aria-expanded="${this._open === t.id}"><span class="i"><ha-icon icon="${icon(t)}"></ha-icon></span><div><div class="n">${esc(t.title)}</div>${meta ? `<div class="m">${meta}</div>` : ''}</div></button><div class="d">${due}</div>${t.kind === 'event' ? '' : `<button class="c" data-done="${t.id}" aria-label="Marker som gjort: ${esc(t.title)}"><ha-icon icon="mdi:check"></ha-icon></button>`}</div>`;
    if (this._open === t.id && this._who !== t.id) {
      const last = t.last_done ? `Sist gjort ${day(t.last_done)}${t.last_done_by ? ' av ' + esc(t.last_done_by) : ''}` : '';
      if (this._edit?.id === t.id) return h + this._form(t);
      const ask = this._del === t.id
        ? `<div class="ask" role="alert"><span>Slette «${esc(t.title)}» for godt? Det kan ikke angres.</span><div class="acts"><button class="danger" data-delyes="${t.id}">Ja, slett</button><button data-delno>Avbryt</button></div></div>`
        : `<div class="acts">${t.kind !== 'event' && t.rrule ? `<button data-skip="${t.id}">Hopp over denne gangen</button>` : ''}<button data-edit="${t.id}"><ha-icon icon="mdi:pencil" style="--mdc-icon-size:18px"></ha-icon> Endre</button><button class="del" data-del="${t.id}"><ha-icon icon="mdi:delete-outline" style="--mdc-icon-size:18px"></ha-icon> Slett</button></div>`;
      h += `<div class="x">${t.notes ? `<p>${esc(t.notes)}</p>` : ''}${last ? `<div class="m">${last}</div>` : ''}${!t.notes && !last ? '<div class="m">Ingen notater.</div>' : ''}${ask}</div>`;
    }
    if (this._who === t.id) h += `<div class="who">Hvem gjorde det? ${users.map((x) => `<button data-by="${x.id}">${esc(x.name)}</button>`).join('')}<button data-cancel>Avbryt</button></div>`;
    return h;
  }

  _draw() {
    if (!this._c) return;
    if (!this.shadowRoot) {
      const r = this.attachShadow({ mode: 'open' });
      r.addEventListener('click', (ev) => this._click(ev));
      r.addEventListener('submit', (ev) => { ev.preventDefault(); if (ev.target.dataset.form) this._save(); else this._add(this._text || ''); });
      r.addEventListener('input', (ev) => {
        if (ev.target.closest('form.ed')) { if (this._edit) this._edit[ev.target.name] = ev.target.value; } else this._text = ev.target.value;
      });
      r.addEventListener('keydown', (ev) => { if (ev.key === 'Escape' && this._edit) { this._edit = null; this._draw(); } });
    }
    const a = this.shadowRoot.activeElement;
    const typing = a?.tagName === 'INPUT' && !a.closest('form.ed');
    const field = a?.closest?.('form.ed') ? a.name : null;
    const sel = field && 'selectionStart' in a ? [a.selectionStart, a.selectionEnd] : null;
    const s = this._s, c = this._c;
    let pills = '', body = '';
    if (s) {
      const privat = new Set(s.lists.filter((l) => !l.shared).map((l) => l.id));
      const tasks = s.tasks.filter((t) => (c.private || !privat.has(t.list_id)) && (!c.list || t.list === c.list));
      const users = s.users.filter((u) => !c.hide_users.includes(String(u.name).toLowerCase()));
      const now = [], later = [];
      for (const g of c.show) {
        // «Kommer» er de neste få fra «Senere», så skjermen aldri står tom.
        const items = g === 'neste' ? (c.show.includes('senere') ? [] : tasks.filter((t) => t.bucket === 'senere').slice(0, Math.max(0, Number(c.next) || 0))) : tasks.filter((t) => t.bucket === g);
        if (!items.length) continue;
        (LATER.has(g) ? later : now).push(`<h3 class="${g}">${GROUPS[g]}</h3>` + items.map((t) => this._row(t, g, users)).join(''));
      }
      const count = (b) => tasks.filter((t) => t.bucket === b).length;
      const over = count('forfalt'), today = count('idag');
      if (over) pills += `<span class="pill" style="--u:var(--u3)"><ha-icon icon="mdi:alert-circle"></ha-icon>${over} over fristen</span>`;
      if (today) pills += `<span class="pill" style="--u:var(--u2)"><ha-icon icon="mdi:calendar-today"></ha-icon>${today} i dag</span>`;
      if (!over && !today) pills = '<span class="pill" style="--u:var(--ok)"><ha-icon icon="mdi:check-circle"></ha-icon>Alt i rute</span>';
      const free = '<div class="fri"><ha-icon icon="mdi:check-circle-outline"></ha-icon>Ingenting må gjøres akkurat nå.</div>';
      if (!now.length && !later.length) body = '<div class="fri"><ha-icon icon="mdi:check-circle-outline"></ha-icon>Alt er gjort. Bra jobba!</div>';
      else body = `<div class="cols ${later.length ? 'two' : ''}"><div class="col">${now.join('') || free}</div>${later.length ? `<div class="col">${later.join('')}</div>` : ''}</div>`;
    } else if (!this._e) body = '<div class="e">Henter …</div>';
    let h = c.title || pills ? `<header>${c.title ? `<h2>${esc(c.title)}</h2>` : ''}${pills}</header>` : '';
    if (this._e) h += `<div class="e" role="alert">${esc(this._e)}</div>`;
    if (c.add) h += `<form><input aria-label="Legg til" placeholder="Legg til, f.eks. «tannlegen 3. mars»" maxlength="300" autocomplete="off" value="${esc(this._text)}">${c.mic ? `<button type="button" class="mic" data-mic aria-label="Si det i stedet">${MIC}</button>` : ''}<button class="p">Legg til</button></form>`;
    if (this._toast) h += `<div class="toast" role="status"><span>${esc(this._toast.msg)}</span>${this._toast.undo ? '<button data-undo>Angre</button>' : ''}</div>`;
    this.shadowRoot.innerHTML = `<style>${CSS}</style><ha-card>${h}${body}</ha-card>`;
    if (typing) { const i = this.shadowRoot.querySelector('form:not(.ed) input'); i?.focus(); i?.setSelectionRange(i.value.length, i.value.length); }
    if (field) {
      const f = this.shadowRoot.querySelector(`form.ed [name="${field}"]`);
      f?.focus();
      try { if (sel && sel[0] != null) f.setSelectionRange(sel[0], sel[1]); } catch { /* dato og klokke har ingen markering */ }
    }
  }
  _click(ev) {
    const b = ev.target.closest?.('button');
    if (!b) return;
    const d = b.dataset;
    if (d.done) {
      const id = Number(d.done);
      if (this._busy) return;
      const many = this._s.users.filter((u) => !this._c.hide_users.includes(String(u.name).toLowerCase())).length > 1;
      if (this._c.ask_who && many) { this._who = this._who === id ? null : id; this._draw(); } else this._act(id, 'done');
    } else if (d.by) this._act(this._who, 'done', Number(d.by));
    else if (d.open) { const id = Number(d.open); this._open = this._open === id ? null : id; this._who = null; this._del = null; if (this._edit?.id !== this._open) this._edit = null; this._draw(); }
    else if (d.skip) { if (!this._busy) this._act(Number(d.skip), 'skip'); }
    else if ('mic' in d) this._listen();
    else if ('cancel' in d) { this._who = null; this._draw(); }
    else if ('undo' in d) this._act(this._toast.undo, 'undo');
    else if (d.edit) { const t = this._s.tasks.find((x) => x.id === Number(d.edit)); if (t) this._startEdit(t); }
    else if ('ecancel' in d) { this._edit = null; this._draw(); }
    else if (d.del) { this._del = Number(d.del); this._draw(); }
    else if ('delno' in d) { this._del = null; this._draw(); }
    else if (d.delyes) { if (!this._busy) this._delete(Number(d.delyes)); }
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
