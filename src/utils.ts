export function bytes(n?: number): string {
  if (n === undefined || !Number.isFinite(n)) return 'Unknown';
  if (n < 1024) return `${n} B`;
  const units = ['KB', 'MB', 'GB', 'TB']; let value = n / 1024; let i = 0;
  while (value >= 1024 && i < units.length - 1) { value /= 1024; i++; }
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units[i]}`;
}
export function newer(a: string, b: string): boolean {
  const parse = (s: string) => /^v?(\d+)\.(\d+)\.(\d+)(?:-([\w.-]+))?$/.exec(s);
  const x = parse(a), y = parse(b); if (!x || !y) return false;
  for (let i = 1; i <= 3; i++) { if (+x[i] !== +y[i]) return +x[i] > +y[i]; }
  if (!x[4]) return !!y[4]; if (!y[4]) return false;
  const l=x[4].split('.'), r=y[4].split('.');
  for (let i=0;i<Math.max(l.length,r.length);i++) { if (l[i] === undefined) return false; if (r[i] === undefined) return true; if (l[i]===r[i]) continue; const ln=/^\d+$/.test(l[i]), rn=/^\d+$/.test(r[i]); return ln && rn ? +l[i]>+r[i] : ln !== rn ? !ln : l[i]>r[i]; }
  return false;
}
export function dateLabel(s?: string): string { if (!s) return 'Never'; const d = new Date(s); return Number.isNaN(d.getTime()) ? 'Unknown' : d.toLocaleString(undefined, { month:'short', day:'numeric', hour:'numeric', minute:'2-digit' }); }
export function packageAsset<T extends {name: string}>(assets: T[]): T | undefined { return assets.find(a => /\.(exe|msi|zip)$/i.test(a.name)); }
