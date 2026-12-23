// Yangilash paytida saytni to'xtovsiz so'rab turadi, bazasi bilan. Bitta so'rov ham javobsiz qolmasligi kerak.
// node uzilish.mjs <manzil> <buyruq> [argumentlar]: buyruq tugaguncha o'lchaydi. Chiqish kodi: buyruqniki, uzilish bo'lsa 3
import { spawn } from 'node:child_process';
const [url, cmd, ...args] = process.argv.slice(2);
let ok = 0, slow = 0, going = true; const bad = [];
const one = async () => {
  const t = Date.now();
  try {
    const r = await fetch(`${url}/api/health/ready`, { signal: AbortSignal.timeout(5000) }); await r.text();
    if (!r.ok) throw Error(r.status);
    ok++; slow = Math.max(slow, Date.now() - t);
  } catch (e) { bad.push(String(e.cause?.code ?? e.message)); }
};
const child = spawn(cmd, args, { stdio: 'inherit' });
const code = new Promise((r) => { child.on('exit', (c) => r(c ?? 1)); child.on('error', (e) => { console.error(e.message); r(1); }); });
code.then(() => { going = false; });
const all = [];
while (going) { all.push(one()); await new Promise((r) => setTimeout(r, 100)); }
await Promise.all(all);
console.log(`Yangilash paytida: ${ok} javob, ${bad.length} xato, eng sekini ${slow} ms`, [...new Set(bad)].join(', '));
process.exit((await code) || (bad.length || !ok ? 3 : 0));
