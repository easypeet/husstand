<script>
  import { api, ago, longDate, cap, MONTHS } from './lib.js';
  import Editor from './Editor.svelte';
  import Lists from './Lists.svelte';

  let s = $state(null);
  let error = $state('');
  let tab = $state('tasks');
  let listId = $state(null);
  let text = $state('');
  let preview = $state(null);
  let edit = $state(null);
  let lists = $state(false);
  let toast = $state(null);
  let history = $state([]);
  let year = $state([]);
  let busy = $state({});
  let adding = $state(false);
  let showAll = $state(false);
  let toastTimer, previewTimer;

  const GROUPS = [
    ['forfalt', 'Forfalt', 'Skulle vært gjort'],
    ['idag', 'I dag', ''],
    ['uke', 'Denne uka', ''],
    ['aktiv', 'Kan gjøres nå', 'Har god tid'],
    ['senere', 'Senere', ''],
    ['uten', 'Uten dato', 'Når det passer'],
  ];

  async function load() {
    try {
      const n = await api('GET', 'state');
      s = n;
      if (listId && !n.lists.some((l) => l.id === listId)) listId = null;
      error = '';
      if (tab === 'history') history = await api('GET', 'history?limit=200');
      if (tab === 'year') year = await api('GET', 'year');
    } catch (e) {
      error = e.message;
    }
  }

  $effect(() => {
    load();
    const t = setInterval(() => !document.hidden && load(), 20000);
    const v = () => !document.hidden && load();
    document.addEventListener('visibilitychange', v);
    return () => { clearInterval(t); document.removeEventListener('visibilitychange', v); };
  });

  function show(t) { tab = t; load(); }
  function say(msg, undo) {
    clearTimeout(toastTimer);
    toast = { msg, undo };
    toastTimer = setTimeout(() => (toast = null), 7000);
  }

  async function done(t) {
    if (busy[t.id]) return;
    busy[t.id] = true;
    try {
      const n = await api('POST', `tasks/${t.id}/done`, { due: t.due });
      say(n.status === 'open' ? `Gjort. Neste gang ${n.due_text}.` : `«${t.title}» er gjort.`, t.id);
      await load();
    } catch (e) { error = e.message; }
    busy[t.id] = false;
  }
  async function undo(id) {
    toast = null;
    try { await api('POST', `tasks/${id}/undo`); await load(); } catch (e) { error = e.message; }
  }

  function typed() {
    clearTimeout(previewTimer);
    if (!text.trim()) { preview = null; return; }
    previewTimer = setTimeout(async () => {
      const now = text;
      const p = await api('POST', 'quick', { text: now, list_id: listId, dry: true }).catch(() => null);
      if (now === text) preview = p;
    }, 180);
  }
  async function add(e) {
    e.preventDefault();
    if (!text.trim() || adding) return;
    adding = true;
    try {
      const r = await api('POST', 'quick', { text, list_id: listId });
      clearTimeout(previewTimer);
      text = ''; preview = null;
      say(r.speech);
      await load();
    } catch (e) { error = e.message; }
    adding = false;
  }

  const listOf = (id) => s.lists.find((l) => l.id === id);
  const shown = $derived(s ? s.tasks.filter((t) => !listId || t.list_id === listId) : []);
  const groups = $derived(
    GROUPS.map(([key, title, sub]) => ({ key, title, sub, items: shown.filter((t) => t.bucket === key) }))
      .filter((g) => g.items.length || g.key === 'idag'),
  );
  const recent = $derived(s ? s.done.filter((t) => (!listId || t.list_id === listId)) : []);
  const month = $derived(s ? Number(s.today.slice(5, 7)) - 1 : 0);
  const days = $derived.by(() => {
    const out = [];
    for (const h of history) {
      const d = h.at.slice(0, 10);
      if (out.at(-1)?.d !== d) out.push({ d, items: [] });
      out.at(-1).items.push(h);
    }
    return out;
  });
  const meta = (t) =>
    [t.kind === 'event' ? 'Avtale' : '', t.repeat_text, t.last_done && t.rrule ? `sist ${ago(t.last_done, s.today)}${t.last_done_by ? ' av ' + t.last_done_by : ''}` : '', !t.repeat_text && t.notes ? t.notes.split('\n')[0] : '']
      .filter(Boolean).join(' · ');
  const dueText = (t) => (t.bucket === 'forfalt' && t.days_late > 0 ? `${t.days_late} ${t.days_late === 1 ? 'dag' : 'dager'} over` : cap(t.due_text));
</script>

<main>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if !s}
    <p class="wait">{error ? '' : 'Henter …'}</p>
  {:else}
    <header>
      <div>
        <p class="date">{longDate(s.today)}</p>
        <h1>Husk</h1>
      </div>
      <div class="seg tabs" role="tablist" aria-label="Visning">
        {#each [['tasks', 'Oppgaver'], ['year', 'Årshjul'], ['history', 'Historikk']] as [k, n] (k)}
          <button role="tab" aria-selected={tab === k} onclick={() => show(k)}>{n}</button>
        {/each}
      </div>
    </header>

    {#if tab === 'tasks'}
      <form class="add card" onsubmit={add}>
        <div class="row">
          <input bind:value={text} oninput={typed} maxlength="300" enterkeyhint="done" autocomplete="off"
            aria-label="Legg til oppgave" placeholder="Legg til: «vanne plantene hver onsdag»" />
          <button class="btn primary" disabled={!text.trim() || adding}>Legg til</button>
        </div>
        {#if preview}
          <p class="preview" aria-live="polite">
            <b>{preview.title || '…'}</b>
            {#if preview.kind === 'event'}<span>Avtale</span>{/if}
            {#if preview.when}<span>{cap(preview.when)}</span>{/if}
            {#if preview.repeat}<span>{preview.repeat}</span>{/if}
            <span>{preview.list}</span>
          </p>
        {/if}
      </form>

      <nav class="filter" aria-label="Lister">
        <button class="pill" aria-pressed={!listId} onclick={() => { listId = null; typed(); }}>Alle</button>
        {#each s.lists as l (l.id)}
          <button class="pill" aria-pressed={listId === l.id} onclick={() => { listId = l.id; typed(); }}>
            <i class="dot" style="background:var(--{l.color})"></i>{l.name}
            {#if !l.shared}<svg viewBox="0 0 24 24" width="13" height="13" fill="currentColor" role="img" aria-label="privat"><path d="M12 2a5 5 0 0 0-5 5v3H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8a2 2 0 0 0-2-2h-1V7a5 5 0 0 0-5-5Zm-3 8V7a3 3 0 0 1 6 0v3H9Z"/></svg>{/if}
            {#if l.open}<small>{l.open}</small>{/if}
          </button>
        {/each}
        <button class="pill ghost" onclick={() => (lists = true)}>Rediger lister</button>
        <button class="pill ghost" onclick={() => (edit = { list_id: listId })}>Ny med flere valg</button>
      </nav>

      <div class="grid">
        {#each groups as g (g.key)}
          {@const cut = g.key === 'senere' && !showAll && g.items.length > 8}
          <section class="card" class:wide={g.key === 'forfalt'}>
            <div class="head">
              <h2 class={g.key}>{g.title}{#if g.items.length}<small>{g.items.length}</small>{/if}</h2>
              <span>{g.sub}</span>
            </div>
            {#each cut ? g.items.slice(0, 8) : g.items as t (t.id)}
              {@const l = listOf(t.list_id)}
              <div class="task" class:busy={busy[t.id]}>
                {#if t.kind === 'event'}
                  <span class="check cal" aria-hidden="true"><svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="4" y="5" width="16" height="15" rx="2.5"/><path d="M4 10h16M8.5 3v4M15.5 3v4"/></svg></span>
                {:else}
                  <button class="check" aria-label={'Marker som gjort: ' + t.title} onclick={() => done(t)}>
                    <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>
                  </button>
                {/if}
                <button class="body" onclick={() => (edit = t)}>
                  <span class="name">{t.title}</span>
                  {#if meta(t)}<span class="meta">{meta(t)}</span>{/if}
                </button>
                <div class="side">
                  {#if t.due && !(g.key === 'idag' && t.due.length === 10)}<span class="due {g.key}">{dueText(t)}</span>{/if}
                  {#if !listId}<span class="list"><i class="dot" style="background:var(--{l?.color})"></i>{t.list}</span>{/if}
                </div>
              </div>
            {:else}
              <p class="empty">Ingenting mer i dag.</p>
            {/each}
            {#if cut}<button class="more" onclick={() => (showAll = true)}>Vis {g.items.length - 8} til</button>{/if}
          </section>
        {/each}
        {#if recent.length}
          <section class="card">
            <div class="head"><h2>Nylig gjort</h2><span>Siste sju dager</span></div>
            {#each recent.slice(0, 8) as t (t.id)}
              <div class="task">
                <button class="check on" aria-label={'Angre: ' + t.title} onclick={() => undo(t.id)}>
                  <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>
                </button>
                <div class="body"><span class="name struck">{t.title}</span>
                  {#if t.last_done}<span class="meta">{cap(ago(t.last_done, s.today))}{t.last_done_by ? ' av ' + t.last_done_by : ''}</span>{/if}</div>
              </div>
            {/each}
          </section>
        {/if}
      </div>
    {:else if tab === 'year'}
      <section class="card">
        <div class="head"><h2>Årshjulet</h2><span>Alt som kommer igjen hvert år</span></div>
        <div class="year">
          {#each MONTHS as m, i (m)}
            <div class="m" class:now={i === month}>
              <b>{m}{i === month ? ' · nå' : ''}</b>
              {#each year[i] || [] as t (t.id)}
                <button onclick={() => (edit = s.tasks.find((x) => x.id === t.id))}>{t.day ? t.day + '. ' : ''}{t.title}</button>
              {:else}<span>Ingen faste oppgaver</span>{/each}
            </div>
          {/each}
        </div>
      </section>
    {:else}
      <section class="card">
        <div class="head"><h2>Historikk</h2><span>Hvem som gjorde hva</span></div>
        {#each days as d (d.d)}
          <h3>{d.d === s.today ? 'I dag' : longDate(d.d)}</h3>
          {#each d.items as h (h.id)}
            <div class="hist">
              <time>{h.at.slice(11, 16)}</time>
              <div><b>{h.title}</b><span class="meta">{h.kind === 'skip' ? 'Hoppet over' : 'Gjort'}{h.user ? ' av ' + h.user : ''} · {h.list}{h.days_late ? ` · ${h.days_late} ${h.days_late === 1 ? 'dag' : 'dager'} over fristen` : ''}</span></div>
            </div>
          {/each}
        {:else}<p class="empty">Ingenting er huket av ennå.</p>{/each}
      </section>
    {/if}
  {/if}
</main>

{#if toast}
  <div class="toast" role="status"><span>{toast.msg}</span>{#if toast.undo}<button onclick={() => undo(toast.undo)}>Angre</button>{/if}</div>
{/if}
{#if edit}
  {#key edit}<Editor task={edit} lists={s.lists} today={s.today} close={(msg) => { edit = null; if (msg) { say(msg); } load(); }} />{/key}
{/if}
{#if lists}<Lists lists={s.lists} changed={load} close={() => { lists = false; load(); }} />{/if}

<style>
  main { max-width: 1200px; margin: 0 auto; padding: 24px 20px calc(96px + env(safe-area-inset-bottom)); display: flex; flex-direction: column; gap: 16px; }
  .wait, .empty { color: var(--dim); padding: 14px 0; font-size: 14px; }
  header { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: 14px; }
  .date { font-size: 14px; font-weight: 500; color: var(--dim); }
  h1 { font-size: 32px; line-height: 1.15; letter-spacing: -.02em; }
  .card { background: var(--card); border-radius: 16px; padding: 18px 20px; box-shadow: var(--shadow); min-width: 0; }
  .add { padding: 12px; }
  .row { display: flex; gap: 8px; }
  .row .btn { flex: none; }
  .preview { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; padding: 10px 4px 2px; font-size: 14px; }
  .preview b { margin-right: 4px; overflow-wrap: anywhere; }
  .preview span { padding: 3px 9px; border-radius: 99px; background: var(--accent-bg); color: var(--accent); font-size: 13px; font-weight: 600; }
  .filter { display: flex; flex-wrap: wrap; gap: 8px; }
  .pill { display: inline-flex; align-items: center; gap: 7px; min-height: 40px; padding: 0 14px; border-radius: 99px; background: var(--card); font-size: 14px; font-weight: 600; box-shadow: var(--shadow); }
  .pill[aria-pressed=true] { background: var(--accent-bg); color: var(--accent); }
  .pill small { color: var(--dim); font-weight: 600; }
  .pill.ghost { background: none; box-shadow: none; color: var(--dim); padding: 0 8px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr)); gap: 16px; align-items: start; }
  .head { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; margin-bottom: 6px; }
  .head span { font-size: 13px; color: var(--dim); }
  h2 { font-size: 18px; }
  h2 small { margin-left: 8px; font-size: 14px; color: var(--dim); font-weight: 600; }
  h2.forfalt { color: var(--late); } h2.idag { color: var(--accent); }
  h3 { margin: 18px 0 4px; font-size: 14px; color: var(--dim); }
  .task { display: flex; align-items: center; gap: 12px; padding: 8px 0; border-top: 1px solid var(--line); }
  .task.busy { opacity: .45; }
  .check { width: 44px; height: 44px; flex: none; border-radius: 50%; border: 2px solid var(--ring); display: flex; align-items: center; justify-content: center; color: transparent; }
  .check:hover { color: var(--ring); }
  .check.on { background: #1a7f37; border-color: #1a7f37; color: #fff; }
  .check.cal { border-color: transparent; background: var(--accent-bg); color: var(--accent); }
  .body { flex: 1; min-width: 0; min-height: 44px; display: flex; flex-direction: column; justify-content: center; gap: 2px; text-align: left; }
  .name { font-weight: 600; overflow-wrap: anywhere; }
  .struck { text-decoration: line-through; color: var(--dim); }
  .meta { display: block; font-size: 13px; color: var(--dim); overflow-wrap: anywhere; }
  .side { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; flex: none; max-width: 42%; }
  .due { font-size: 13px; font-weight: 600; color: var(--dim); text-align: right; }
  .due.forfalt, .due.idag { padding: 3px 8px; border-radius: 99px; font-size: 12px; }
  .due.forfalt { background: var(--late-bg); color: var(--late); }
  .due.idag { background: var(--accent-bg); color: var(--accent); }
  .list { display: flex; align-items: center; gap: 5px; font-size: 12px; color: var(--dim); text-align: right; }
  .more { width: 100%; min-height: 44px; color: var(--accent); font-weight: 600; border-top: 1px solid var(--line); }
  .year { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 10px; margin-top: 10px; }
  .m { display: flex; flex-direction: column; gap: 6px; padding: 12px; min-height: 96px; border-radius: 12px; background: var(--field); border: 2px solid transparent; font-size: 14px; }
  .m.now { background: var(--accent-bg); border-color: var(--accent); }
  .m b { font-size: 12px; letter-spacing: .06em; text-transform: uppercase; color: var(--dim); }
  .m.now b { color: var(--accent); }
  .m span { color: var(--dim); font-size: 13px; }
  .m button { text-align: left; min-height: 28px; overflow-wrap: anywhere; }
  .hist { display: flex; gap: 14px; padding: 9px 0; border-top: 1px solid var(--line); }
  .hist time { color: var(--dim); font-size: 13px; padding-top: 2px; font-variant-numeric: tabular-nums; }
  .toast { position: fixed; left: 50%; bottom: calc(20px + env(safe-area-inset-bottom)); transform: translateX(-50%); display: flex; align-items: center; gap: 16px; width: max-content; max-width: calc(100vw - 32px); padding: 12px 18px; border-radius: 14px; background: #1f2328; color: #fff; font-weight: 500; box-shadow: 0 8px 30px rgba(0, 0, 0, .3); z-index: 5; }
  .toast button { min-height: 32px; font-weight: 700; color: #8cc4ff; }
  @media (max-width: 560px) {
    main { padding: 16px 12px calc(90px + env(safe-area-inset-bottom)); }
    .tabs { width: 100%; }
    .card { padding: 14px; }
    .add { padding: 10px; }
  }
</style>
