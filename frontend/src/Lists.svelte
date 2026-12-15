<script>
  import { api, COLORS } from './lib.js';
  let { lists, changed, close } = $props();
  let dlg;
  let name = $state('');
  let shared = $state(true);
  let error = $state('');
  let sure = $state(null);
  $effect(() => { dlg.showModal(); });

  async function run(fn) {
    error = '';
    try { await fn(); await changed(); } catch (e) { error = e.message; await changed(); }
  }
  const add = (e) => { e.preventDefault(); run(async () => { await api('POST', 'lists', { name, shared, color: shared ? 'orange' : 'purple' }); name = ''; }); };
  const next = (c) => COLORS[(COLORS.findIndex((x) => x[0] === c) + 1) % COLORS.length][0];
</script>

<dialog bind:this={dlg} onclose={() => close()} aria-label="Lister">
  <h2>Lister</h2>
  <p>Felles lister ser begge. Private lister ser bare du, og de vises ikke i Home Assistant ellers.</p>
  {#each lists as l (l.id)}
    <div class="l">
      <button class="sw" aria-label="Bytt farge" style="background:var(--{l.color})" onclick={() => run(() => api('PATCH', 'lists/' + l.id, { color: next(l.color) }))}></button>
      <input value={l.name} maxlength="60" aria-label="Navn på liste" onchange={(e) => run(() => api('PATCH', 'lists/' + l.id, { name: e.target.value }))} />
      <span>{l.shared ? 'Felles' : 'Privat'}</span>
      <button class="btn danger" onclick={() => (sure === l.id ? run(() => api('DELETE', 'lists/' + l.id)) : (sure = l.id))}>{sure === l.id ? (l.open ? `Slett med ${l.open} oppgaver?` : 'Sikker?') : 'Slett'}</button>
    </div>
  {/each}
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <form onsubmit={add}>
    <input bind:value={name} placeholder="Ny liste" required maxlength="60" aria-label="Ny liste" />
    <div class="seg"><button type="button" aria-pressed={shared} onclick={() => (shared = true)}>Felles</button><button type="button" aria-pressed={!shared} onclick={() => (shared = false)}>Privat</button></div>
    <button class="btn primary">Lag</button>
  </form>
  <button class="btn end" onclick={() => close()}>Ferdig</button>
</dialog>

<style>
  p { color: var(--dim); font-size: 14px; margin: 6px 0 14px; }
  p.err { color: var(--late); }
  .l, form { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
  .l span { font-size: 13px; color: var(--dim); width: 46px; flex: none; }
  .l input, form input { flex: 1; min-width: 0; }
  .sw { width: 32px; height: 32px; border-radius: 50%; flex: none; }
  .btn { white-space: nowrap; padding: 0 12px; }
  form { flex-wrap: wrap; margin: 18px 0; padding-top: 16px; border-top: 1px solid var(--line); }
  form input { flex-basis: 160px; }
  .end { display: block; margin-left: auto; }
</style>
