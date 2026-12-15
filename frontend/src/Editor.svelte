<script>
  import { api, MONTHS, DAYS, iso, lastDay, isMonthWindow, cap } from './lib.js';
  let { task, lists, today, close } = $props();

  // svelte-ignore state_referenced_locally
  const t = task, isNew = !t.id;
  const [ty, tm] = [Number(today.slice(0, 4)), Number(today.slice(5, 7))];
  const whole = isMonthWindow(t.start, t.due);

  let title = $state(t.title || '');
  let notes = $state(t.notes || '');
  let listId = $state(t.list_id || lists[0].id);
  let kind = $state(t.kind || 'task');
  let when = $state(!t.due ? 'none' : whole ? 'month' : t.start ? 'range' : 'date');
  let date = $state(t.due?.slice(0, 10) || today);
  let time = $state(t.due?.slice(11, 16) || '');
  let start = $state(t.start || today);
  let month = $state(whole ? Number(t.due.slice(5, 7)) : tm);
  let yr = $state(whole ? Number(t.due.slice(0, 4)) : ty);
  let repeat = $state(t.rrule ? 'keep' : 'never');
  let n = $state(2);
  let unit = $state('WEEKLY');
  let days = $state([]);
  let after = $state(t.recurrence_mode === 'after_completion');
  let error = $state('');
  let saving = $state(false);
  let sure = $state(false);
  let dlg;

  const REPEATS = [['never', 'Aldri'], ['DAILY', 'Hver dag'], ['WEEKLY', 'Hver uke'], ['2W', 'Annenhver uke'], ['MONTHLY', 'Hver måned'], ['YEARLY', 'Hvert år'], ['custom', 'Egendefinert …']];
  const weekly = $derived((repeat === 'custom' && unit === 'WEEKLY') || repeat === 'WEEKLY' || repeat === '2W');

  $effect(() => { dlg.showModal(); if (isNew) dlg.querySelector('input').focus(); });

  function rule() {
    if (repeat === 'never') return null;
    if (repeat === 'keep') return t.rrule;
    let r = repeat === '2W' ? 'FREQ=WEEKLY;INTERVAL=2' : repeat === 'custom' ? `FREQ=${unit};INTERVAL=${Math.max(1, Math.round(n) || 1)}` : 'FREQ=' + repeat;
    if (weekly && days.length && !after) r += ';BYDAY=' + DAYS.map((d) => d[0]).filter((d) => days.includes(d)).join(',');
    return r;
  }

  async function save(e) {
    e.preventDefault();
    error = '';
    const b = { title, notes, list_id: listId, kind, start: null, due: null, rrule: rule(), recurrence_mode: after && repeat !== 'never' ? 'after_completion' : 'fixed' };
    if (when === 'date') b.due = time ? `${date}T${time}` : date;
    if (when === 'range') { b.start = start; b.due = date; }
    if (when === 'month') { b.start = iso(yr, month, 1); b.due = iso(yr, month, lastDay(yr, month)); }
    if (when !== 'none' && !b.due) { error = 'Velg en dato.'; return; }
    // Samme frist og samme regel: ikke send dem, så en spesialregel beholdes slik den er.
    if (!isNew && b.due === (t.due ?? null) && repeat === 'keep') { delete b.due; delete b.rrule; }
    if (!isNew && repeat === 'keep') delete b.rrule;
    saving = true;
    try {
      await api(isNew ? 'POST' : 'PATCH', isNew ? 'tasks' : 'tasks/' + t.id, b);
      close(isNew ? 'Lagt til.' : 'Lagret.');
    } catch (e) { error = e.message; saving = false; }
  }
  async function act(fn, msg) {
    saving = true;
    try { await fn(); close(msg); } catch (e) { error = e.message; saving = false; }
  }
</script>

<dialog bind:this={dlg} onclose={() => close()} aria-label={isNew ? 'Ny oppgave' : 'Rediger oppgave'}>
  <form onsubmit={save}>
    <h2>{isNew ? 'Ny oppgave' : 'Rediger'}</h2>
    <label>Tittel<input bind:value={title} required maxlength="200" autocomplete="off" /></label>
    <div class="two">
      <label>Liste<select bind:value={listId}>{#each lists as l (l.id)}<option value={l.id}>{l.name}{l.shared ? '' : ' (privat)'}</option>{/each}</select></label>
      <div class="f"><span>Type</span><div class="seg">
        <button type="button" aria-pressed={kind === 'task'} onclick={() => (kind = 'task')}>Oppgave</button>
        <button type="button" aria-pressed={kind === 'event'} onclick={() => { kind = 'event'; if (when === 'none') when = 'date'; }}>Avtale</button></div></div>
    </div>
    {#if kind === 'event'}<p class="hint">Avtaler huker dere ikke av. De forsvinner av seg selv når de er over.</p>{/if}
    <div class="f"><span>Når</span><div class="seg wrap">
      {#each [['none', 'Uten dato'], ['date', 'Dato'], ['month', 'Hel måned'], ['range', 'Tidsrom']] as [k, l] (k)}
        <button type="button" aria-pressed={when === k} disabled={k === 'none' && kind === 'event'} onclick={() => { when = k; if (k === 'none') repeat = 'never'; }}>{l}</button>
      {/each}</div></div>
    {#if when === 'date'}
      <div class="two"><label>Dato<input type="date" bind:value={date} required /></label><label>Klokkeslett (valgfritt)<input type="time" bind:value={time} /></label></div>
    {:else if when === 'range'}
      <div class="two"><label>Kan gjøres fra<input type="date" bind:value={start} required /></label><label>Frist<input type="date" bind:value={date} min={start} required /></label></div>
    {:else if when === 'month'}
      <div class="two"><label>Måned<select bind:value={month}>{#each MONTHS as m, i (m)}<option value={i + 1}>{cap(m)}</option>{/each}</select></label>
        <label>År<select bind:value={yr}>{#each [...new Set([yr, ty, ty + 1, ty + 2, ty + 3])].sort() as y (y)}<option value={y}>{y}</option>{/each}</select></label></div>
    {/if}
    {#if when !== 'none'}
      <label>Gjentas<select bind:value={repeat}>
        {#if t.rrule}<option value="keep">{t.repeat_text}</option>{/if}
        {#each REPEATS as [k, l] (k)}<option value={k}>{l}</option>{/each}</select></label>
      {#if repeat === 'custom'}
        <div class="two"><label>Antall<input type="number" min="1" max="365" bind:value={n} required /></label>
          <label>Enhet<select bind:value={unit}><option value="DAILY">dager</option><option value="WEEKLY">uker</option><option value="MONTHLY">måneder</option><option value="YEARLY">år</option></select></label></div>
      {/if}
      {#if weekly && !after && when === 'date'}
        <div class="f"><span>Dager (valgfritt)</span><div class="days">
          {#each DAYS as [c, l] (c)}<button type="button" aria-pressed={days.includes(c)} onclick={() => (days = days.includes(c) ? days.filter((x) => x !== c) : [...days, c])}>{l}</button>{/each}</div></div>
      {/if}
      {#if repeat !== 'never' && kind === 'task'}
        <div class="f"><span>Neste gang regnes fra</span><div class="seg">
          <button type="button" aria-pressed={!after} onclick={() => (after = false)}>Kalenderen</button>
          <button type="button" aria-pressed={after} onclick={() => (after = true)}>Da den sist ble gjort</button></div></div>
      {/if}
    {/if}
    <label>Notat<textarea bind:value={notes} rows="3" maxlength="5000"></textarea></label>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <div class="foot">
      {#if !isNew}
        <button type="button" class="btn danger" disabled={saving} onclick={() => (sure ? act(() => api('DELETE', 'tasks/' + t.id), 'Slettet.') : (sure = true))}>{sure ? 'Slett for godt?' : 'Slett'}</button>
        {#if t.rrule && t.status === 'open'}<button type="button" class="btn" disabled={saving} onclick={() => act(() => api('POST', `tasks/${t.id}/skip`, { due: t.due }), 'Hoppet over denne gangen.')}>Hopp over</button>{/if}
      {/if}
      <span></span>
      <button type="button" class="btn" onclick={() => close()}>Avbryt</button>
      <button class="btn primary" disabled={saving}>Lagre</button>
    </div>
  </form>
</dialog>

<style>
  form { display: flex; flex-direction: column; gap: 14px; }
  label, .f { display: flex; flex-direction: column; gap: 5px; font-size: 13px; font-weight: 600; color: var(--dim); min-width: 0; }
  label :global(input), label select, label textarea { color: var(--text); font-weight: 400; }
  textarea { resize: vertical; }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; }
  .hint { font-size: 13px; color: var(--dim); }
  .days { display: flex; gap: 6px; }
  .days button { flex: 1; min-height: 44px; border-radius: 10px; background: var(--field); font-weight: 600; font-size: 13px; }
  .days button[aria-pressed=true] { background: #0b5cad; color: #fff; }
  .foot { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 4px; }
  .foot span { flex: 1; }
  @media (max-width: 480px) { .two { grid-template-columns: 1fr; } .wrap { flex-wrap: wrap; } .wrap button { flex: 1 0 45%; } }
</style>
