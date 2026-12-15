// Relative adresser, fordi siden ligger bak Ingress under en lang, ukjent sti.
export async function api(method, path, body) {
  let r;
  try {
    r = await fetch('./api/' + path, {
      method,
      headers: body ? { 'content-type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined,
    });
  } catch {
    throw new Error('Får ikke kontakt med Husk. Prøver igjen.');
  }
  const j = await r.json().catch(() => null);
  if (!r.ok) throw new Error(j?.error || (r.status === 401 ? 'Du må åpne Husk på nytt fra Home Assistant.' : 'Noe gikk galt.'));
  return j;
}

export const MONTHS = ['januar', 'februar', 'mars', 'april', 'mai', 'juni', 'juli', 'august', 'september', 'oktober', 'november', 'desember'];
export const DAYS = [['MO', 'Man'], ['TU', 'Tir'], ['WE', 'Ons'], ['TH', 'Tor'], ['FR', 'Fre'], ['SA', 'Lør'], ['SU', 'Søn']];
export const COLORS = [['blue', 'Blå'], ['green', 'Grønn'], ['orange', 'Oransje'], ['purple', 'Lilla'], ['pink', 'Rosa'], ['gray', 'Grå']];
export const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : s);

const pad = (n) => String(n).padStart(2, '0');
export const iso = (y, m, d) => `${y}-${pad(m)}-${pad(d)}`;
export const lastDay = (y, m) => new Date(y, m, 0).getDate();

export function longDate(s) {
  const d = new Date(s + 'T12:00');
  return cap(d.toLocaleDateString('nb-NO', { weekday: 'long', day: 'numeric', month: 'long' }));
}

/** «i dag 14:05», «i går», «12. des» */
export function ago(stamp, today) {
  const day = stamp.slice(0, 10);
  const diff = Math.round((new Date(today + 'T12:00') - new Date(day + 'T12:00')) / 864e5);
  if (diff === 0) return 'i dag ' + stamp.slice(11, 16);
  if (diff === 1) return 'i går';
  const [y, m, d] = day.split('-').map(Number);
  const yr = y === Number(today.slice(0, 4)) ? '' : ' ' + y;
  return `${d}. ${MONTHS[m - 1].slice(0, 3)}${yr}`;
}

export function isMonthWindow(start, due) {
  if (!start || !due || due.length > 10 || !start.endsWith('-01')) return false;
  const [y, m, d] = due.split('-').map(Number);
  return start < due && d === lastDay(y, m) && start.slice(0, 7) === due.slice(0, 7);
}
