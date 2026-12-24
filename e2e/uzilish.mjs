// Yangilash paytida saytni to'xtovsiz so'rab turadi, bazasi bilan. Bitta so'rov ham javobsiz qolmasligi kerak.
// node uzilish.mjs <manzil> <buyruq> [argumentlar]: buyruq tugaguncha o'lchaydi. Chiqish kodi: buyruqniki, uzilish bo'lsa 3
import { spawn } from 'node:child_process';
const [url, cmd, ...args] = process.argv.slice(2);
let ok = 0, going = true; const bad = [], took = [];
const one = async () => {
  const t = Date.now();
  try {
    const r = await fetch(`${url}/api/health/ready`, { signal: AbortSignal.timeout(5000) }); await r.text();
    if (!r.ok) throw Error(r.status);
    ok++; took.push([Date.now() - t, t]);
  } catch (e) { bad.push([String(e.cause?.code ?? e.message), t]); }
};
const child = spawn(cmd, args, { stdio: 'inherit' });
const code = new Promise((r) => { child.on('exit', (c) => r(c ?? 1)); child.on('error', (e) => { console.error(e.message); r(1); }); });
code.then(() => { going = false; });
const all = [];
while (going) { all.push(one()); await new Promise((r) => setTimeout(r, 100)); }
await Promise.all(all); took.sort((a, b) => b[0] - a[0]);
console.log(`Yangilash paytida: ${ok} javob, ${bad.length} xato, eng sekini ${took[0]?.[0] ?? 0} ms`, [...new Set(bad.map((x) => x[0]))].join(', '));
if (bad.length) console.log('Xatolar vaqti:', [...new Set(bad.map(([, t]) => new Date(t).toISOString().slice(11, 19)))].join(', '));
// Vaqti buyruq jurnali bilan solishtiriladi: qaysi qadam sekinlashtirgani bilinadi.
// Boshidagisi yangi ulanish ochishga ketadi, yangilashniki bilan aralashmasin.
const begin = Math.min(...took.map((x) => x[1])); const later = took.filter((x) => x[1] > begin + 3000);
console.log(`Dastlabki 3 soniyadan keyin eng sekini: ${later[0]?.[0] ?? 0} ms`);
console.log('Eng sekin beshtasi:', later.slice(0, 5).map(([ms, t]) => `${new Date(t).toISOString().slice(11, 23)} ${ms} ms`).join(', '));
process.exit((await code) || (bad.length || !ok ? 3 : 0));
