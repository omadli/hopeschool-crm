// Demo markazni to'ldiradi: soatni 105 kun orqaga surib, har kunni xodimlarning o'zi ishlagandek yashab chiqadi.
// Hamma ism va raqam o'ylab topilgan. Tartibi: yangila.sh.
import { writeFileSync } from 'node:fs';

const API = process.env.API ?? 'http://toldiruvchi:8080', CLOCK = process.env.CLOCK ?? '/soat/vaqt', PAST = Number(process.env.PAST ?? 105);
const HOOK = process.env.TELEGRAM_WEBHOOK_SECRET ?? 'demo', PASS = 'demo-parol-1';
const DAY = 864e5;
const real = () => Date.now() + 5 * 36e5; // Toshkent
let shift = 0; const now = () => new Date(real() + shift); const today = () => now().toISOString().slice(0, 10);
const plus = (d, n) => new Date(Date.parse(d) + n * DAY).toISOString().slice(0, 10); const week = (d) => new Date(d).getUTCDay() || 7;
/** Serverning soati. Kelajakka surilmaydi. */
const clock = (day, time) => { shift = Math.min(0, Date.parse(`${day}T${time}:00Z`) - real()); writeFileSync(CLOCK, `${shift < 0 ? '-' : '+'}${Math.round(Math.abs(shift) / 1000)}`); };

let seed = 2027; const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = (a) => a[Math.floor(rnd() * a.length)], chance = (p) => rnd() < p, int = (a, b) => a + Math.floor(rnd() * (b - a + 1));
let n = 0; const key = () => `demo-tolov-${String(++n).padStart(8, '0')}`; const errors = []; const began = Date.now();
process.on('uncaughtException', (e) => { console.log(e.stack, '\n', errors.slice(0, 25).join('\n')); process.exit(1); });

class Man {
  constructor(phone) { this.phone = phone; this.ip = `10.90.0.${++n % 250}`; }
  async send(method, url, body) {
    const r = await fetch(API + url, { method, headers: { 'X-Real-IP': this.ip, 'user-agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143.0 Safari/537.36', ...(this.cookie && { cookie: this.cookie }), ...(body !== undefined && { 'content-type': 'application/json' }) }, body: body === undefined ? undefined : JSON.stringify(body) });
    const text = await r.text(); const set = r.headers.getSetCookie(); if (set.length) this.cookie = set.map((c) => c.split(';')[0]).join('; ');
    if (r.status >= 300) { errors.push(`${today()} ${method} ${url} ${r.status} ${text.slice(0, 160)} <- ${JSON.stringify(body)?.slice(0, 160)}`); return null; }
    return text ? JSON.parse(text) : null;
  }
  get(u) { return this.send('GET', u); } post(u, b) { return this.send('POST', u, b); } put(u, b) { return this.send('PUT', u, b); }
  async login(password, fresh) { await this.post('/api/login', { phone: this.phone, password }); if (fresh) await this.post('/api/me/password', { old: password, new: fresh }); return this; }
}
let update = 1; const bot = async (id, more) => { const r = await fetch(`${API}/api/telegram/webhook`, { method: 'POST', headers: { 'content-type': 'application/json', 'x-telegram-bot-api-secret-token': HOOK }, body: JSON.stringify({ update_id: ++update, message: { chat: { id, type: 'private' }, from: { id }, ...more } }) }); if (!r.ok) errors.push(`bot ${r.status}`); };

const T = today(), START = plus(T, -PAST); let tel = 100; const phone = () => `90000${String(++tel).padStart(4, '0')}`;
clock(START, '09:00');
const boss = await new Man('900000001').login(PASS);

// --- markaz ---
await boss.put('/api/center', { name: 'Hope School', phone: '900000001', phone2: '', hours: 'Dush–Yak 09:00–20:00', site: 'https://hopeschool.uz', channel: 'https://t.me/Hope_school_channel', group: '', color: 'blue' });
await boss.put('/api/money', { due_day: 10 });
const branch = await boss.post('/api/branches', { name: "Bog'iturkon", address: "Kollej yonida, apteka ro'parasida", map_url: '', rooms: ['1-xona', '2-xona', '3-xona', 'Kompyuter xonasi'].map((name) => ({ id: null, name })) });
const rooms = (await boss.get('/api/branches')).find((b) => b.id === branch).rooms.map((r) => r.id);
const role = Object.fromEntries((await boss.get('/api/roles')).map((r) => [r.name, r.id]));
role.Marketolog = await boss.post('/api/roles', { name: 'Marketolog', note: 'Reklama, formalar va lidlar', can: { lidlar: 2, marketing: 2 } });
const course = {}; for (const [name, price] of [['Ingliz tili', 300000], ['Matematika kids', 300000], ['Kimyo', 250000], ['Biologiya', 250000], ['Tarix', 250000]]) course[name] = await boss.post('/api/courses', { name, note: '', on_site: true, price });

const staff = async (name, tel, r, pay) => { const id = await boss.post('/api/staff', { name, phone: tel, role_id: role[r], branch_id: branch, password: 'vaqtincha-1', shares: r === "O'qituvchi" }); if (pay) await boss.put(`/api/wages/${id}/rate`, pay); const m = await new Man(tel).login('vaqtincha-1', PASS); m.id = id; m.name = name; return m; };
const desk = await staff('Madina Yusupova', '900000002', 'Qabul xodimi', { kind: 'fixed', value: 2500000 });
await staff('Jasur Komilov', '900000003', 'Marketolog', { kind: 'fixed', value: 2000000 });
const teachers = [
  await staff('Dilnoza Karimova', '900000011', "O'qituvchi", { kind: 'percent', value: 45 }), await staff('Sardor Aliyev', '900000012', "O'qituvchi", { kind: 'percent', value: 45 }),
  await staff('Malika Ergasheva', '900000013', "O'qituvchi", { kind: 'lesson', value: 60000 }), await staff('Bekzod Nazarov', '900000014', "O'qituvchi", { kind: 'fixed', value: 3500000 }),
];

// --- guruhlar ---
const TOQ = [1, 3, 5], JUFT = [2, 4, 6]; const groups = [];
for (const [name, c, t, price, days, start, end, room, scale] of [
  ["Ingliz tili A1", 'Ingliz tili', 0, 300000, TOQ, '09:00', '10:30', 0], ['Ingliz tili B1', 'Ingliz tili', 0, 300000, TOQ, '15:00', '16:30', 0], ['IELTS tayyorlov', 'Ingliz tili', 0, 450000, JUFT, '16:00', '17:30', 0, 100],
  ['Matematika kids 1', 'Matematika kids', 1, 300000, TOQ, '10:00', '11:30', 1], ['Matematika kids 2', 'Matematika kids', 1, 300000, JUFT, '14:00', '15:30', 1, 10],
  ['Kimyo 9-sinf', 'Kimyo', 2, 250000, TOQ, '14:00', '15:30', 2], ['Kimyo abituriyent', 'Kimyo', 2, 350000, JUFT, '15:30', '17:00', 2, 100], ['Biologiya 10-sinf', 'Biologiya', 3, 250000, JUFT, '10:00', '11:30', 2], ['Tarix abituriyent', 'Tarix', 3, 250000, TOQ, '16:00', '17:30', 3],
]) {
  const g = { name, price, days, start, t: teachers[t], scale: scale ?? 5, pupils: [] };
  g.id = await boss.post('/api/groups', { name, course_id: course[c], branch_id: branch, teacher_id: g.t.id, price, capacity: 12, plan: { from: START, days, start, end, room_id: rooms[room] } });
  if (scale) await g.t.put(`/api/groups/${g.id}/scale`, { scale }); groups.push(g);
}

// --- o'quvchilar ---
const BOY = ['Aziz', 'Bobur', 'Jahongir', 'Kamron', 'Temur', 'Asadbek', 'Sherzod', 'Muhammad', 'Diyor', 'Islom', 'Otabek', 'Ulug\'bek', 'Sarvar', 'Javohir'], GIRL = ['Zarina', 'Sevinch', 'Diyora', 'Shahzoda', 'Mohira', 'Gulnoza', 'Ezoza', 'Nigora', 'Lola', 'Kamola', 'Robiya', 'Iroda', 'Nilufar', 'Madina'];
const LAST = ['Karimov', "Yo'ldoshev", 'Rahimov', 'Tursunov', 'Saidov', 'Abdullayev', 'Ergashev', 'Hakimov', 'Qodirov', 'Usmonov', 'Ismoilov', 'Nazarov', "Jo'rayev", 'Sobirov', 'Xolmatov'], MUM = ['Nodira', 'Gulnora', 'Dilfuza', 'Zulfiya', 'Barno', 'Shoira', 'Feruza', 'Manzura'], DAD = ['Botir', 'Rustam', 'Anvar', 'Shuhrat', 'Olim'];
const used = new Set(); const person = () => { for (;;) { const girl = chance(0.5), last = pick(LAST), name = `${pick(girl ? GIRL : BOY)} ${last}${girl ? 'a' : ''}`; if (used.has(name)) continue; used.add(name); const mum = chance(0.75); return { name, parent_name: `${pick(mum ? MUM : DAD)} ${last}${mum ? 'a' : ''}` }; } };
const pupils = []; // { id, group, parent, good: davomat, wit: bilim, pays: to'lov kuni, from }
const inGroup = (p, g) => g.pupils.push(p);
async function admit(who, g, trial = false) {
  const p = { ...person(), phone: phone(), parent_phone: phone(), good: chance(0.12) ? 0.65 : 0.95, wit: 0.6 + rnd() * 0.4, pays: chance(0.13) ? 99 : int(1, 14), part: chance(0.12), late: plus(START, int(1, 9)), g, ...who };
  p.id = await desk.post('/api/students', { name: p.name, phone: p.phone, parent_name: p.parent_name, parent_phone: p.parent_phone, group_id: g.id, trial }); if (!p.id) return; pupils.push(p); inGroup(p, g); return p;
}
const ali = await admit({ name: 'Ali Rahimov', parent_name: 'Nodira Rahimova', parent_phone: '900001001', phone: '900002001', good: 0.98, wit: 0.92, pays: 3, part: false }, groups[0]);
const laylo = await admit({ name: 'Laylo Rahimova', parent_name: 'Nodira Rahimova', parent_phone: '900001001', good: 0.97, wit: 0.85, pays: 3, part: false }, groups[4]);
for (const g of groups) while (g.pupils.length < int(6, 8)) await admit({}, g);
await desk.post(`/api/students/${ali.id}/enrolls`, { group_id: groups[3].id, trial: false }); inGroup(ali, groups[3]);
const lists = await boss.get('/api/lists'); const L = (l) => lists.filter((x) => x.list === l && !x.archived); const by = (l, name) => L(l).find((x) => x.name.startsWith(name))?.id;
const month = (d) => `${d.slice(0, 7)}-01`;
for (const g of [groups[0], groups[3]]) if (g === groups[0]) await boss.post('/api/discounts', { student_id: ali.id, group_id: g.id, kind_id: by('discounts', 'Aka'), percent: true, value: 10, from: month(START), to: null, note: 'Singlisi ham o\'qiydi' });
for (const p of pupils.slice(12, 15)) await boss.post('/api/discounts', { student_id: p.id, group_id: p.g.id, kind_id: pick(L('discounts')).id, percent: false, value: 50000, from: month(START), to: null, note: '' });
for (const [k, days] of [[9, 9], [26, 6], [41, 7]]) if (pupils[k]) pupils[k].fade = days; // darsdan qolib ketyapti
// Kabinet va bot
for (const [p, parent, tel, chat] of [[ali, true, '900001001', 5001], [ali, false, '900002001', 5002]]) { const c = await desk.post(`/api/students/${p.id}/cabinet`, { parent }); await new Man(tel).login(c.password, PASS); await bot(chat, { contact: { phone_number: `998${tel}`, user_id: chat } }); }
for (const [i, p] of pupils.entries()) if (i > 1 && i % 5) await bot(6000 + i, { contact: { phone_number: `998${p.parent_phone}`, user_id: 6000 + i } });

// --- formalar ---
const ask = (id, kind, label, more = {}) => ({ id, kind, label, hint: '', place: '', req: false, other: false, only: [], opts: [], min: null, max: null, std: null, when: null, ...more }); const opts = (...a) => a.map((name, i) => ({ id: `v${i + 1}`, name }));
const form = (slug, title, text, qs) => desk && boss.post('/api/forms', { slug, title, text, button: 'Yozilish', color: 'blue', logo: true, on: true, branch_id: branch, course_id: null, qs, done: { title: 'Arizangiz qabul qilindi', text: "Tez orada qo'ng'iroq qilamiz", url: '', channel: true }, rule: { closed: '', from: null, till: null, limit: null, merge: true, mins: 30, staff_id: desk.id, stage_id: null } });
const NAME = ask('ism', 'text', 'Ism-familiya', { req: true, std: 'name' }), TEL = ask('tel', 'phone', 'Telefon raqamingiz', { req: true, std: 'phone' });
await form('bepul-dars', 'Bepul sinov darsi', "Birinchi dars bepul. Qulay vaqtingizni yozing, o'zimiz qo'ng'iroq qilamiz.", [NAME, TEL, ask('kurs', 'select', 'Qaysi fan qiziq', { std: 'course' }), ask('vaqt', 'radio', 'Qaysi vaqt qulay', { req: true, opts: opts('Ertalab', 'Tushdan keyin', 'Kechqurun') }), ask('daraja', 'radio', 'Hozirgi darajangiz', { opts: opts('Noldan', "Boshlang'ich", "O'rta", 'Bilmayman') })]);
await form('ochiq-eshiklar', 'Ochiq eshiklar kuni', "O'qituvchilar bilan tanishing, darslarni ko'ring.", [NAME, TEL, ask('necha', 'radio', 'Necha kishi kelasiz', { req: true, opts: opts('1', '2', '3 va undan ko\'p') }), ask('savol', 'area', 'Savolingiz bormi')]);

// --- har kun ---
const leads = []; const HW = ["Unit 4, 1–5-mashqlar", "10 ta yangi so'z yodlash", "34-bet, 1–8-masalalar", "Mavzuni o'qib, savol yozib kelish", "Test, 20 ta savol", "O'tilgan mavzu bo'yicha konspekt"], GOOD = ['Darsda juda faol', "Uyga vazifa to'liq", 'Zo\'r natija, shunday davom eting'], WEAK = ["Vazifani chala qilgan", 'Mavzuni takrorlash kerak'];
const OFFICIAL = { '01-01': 'Yangi yil', '03-08': 'Xotin-qizlar kuni', '03-21': "Navro'z", '05-09': 'Xotira va qadrlash kuni', '09-01': 'Mustaqillik kuni', '10-01': "O'qituvchi va murabbiylar kuni", '12-08': 'Konstitutsiya kuni' }, holiday = (d) => OFFICIAL[d.slice(5)];
for (let i = PAST; i >= 0; i--) {
  const d = plus(T, -i), dom = Number(d.slice(8)), last = i === 0;
  clock(d, '09:10');
  if (dom === 1 || i === PAST) { // Yangi oy hisobini server daqiqada bir ochadi
    for (let k = 0; k < 75 && i !== PAST; k++) { const w = await boss.get(`/api/students/${ali.id}/money`); if (JSON.stringify(w).includes(`"${d.slice(0, 7)}-01"`)) break; await new Promise((r) => setTimeout(r, 1000)); }
  }
  if (i === PAST) for (let k = 0; k < PAST + 300; k++) { const h = plus(d, k); if (holiday(h)) await boss.post('/api/holidays', { name: holiday(h), from: h, to: h }); }
  if (i === 12) { const m = [-11, -10, -9, -8].map((n) => plus(T, n)).find((x) => week(x) !== 7 && !holiday(x) && !holiday(plus(x, 1))); const g = groups.find((g) => g.days.includes(week(m))); const slot = { day: plus(m, 1), start: '18:00', end: '19:30', room_id: rooms[3] }; await boss.post(`/api/groups/${g.id}/moves`, { dry: false, items: [{ from: m, ...slot }], reason: "O'qituvchi seminarda" }); g.moved = m; }

  // Lidlar
  for (let k = chance(0.55) ? int(1, 2) : 0; k > 0; k--) {
    const who = person(), src = pick([...L('sources'), ...L('sources').slice(0, 3)]).id, c = pick(['Ingliz tili', 'Ingliz tili', 'Matematika kids', 'Kimyo', 'Biologiya', 'Tarix']); const lead = { ...who, phone: phone(), at: i, course: c, step: 0 };
    lead.id = await desk.post('/api/leads', { name: who.name, phone: lead.phone, parent_name: '', parent_phone: '', source_id: src, course_id: course[c], branch_id: branch, note: chance(0.3) ? pick(['Kechqurun qulay', 'Narxini so\'radi', 'Akasi ham o\'qimoqchi']) : '', staff_id: desk.id, tags: chance(0.35) ? [pick(L('tags')).id] : [] }); if (lead.id) leads.push(lead);
  }
  for (const x of leads.filter((x) => x.step >= 0 && x.at > i)) {
    const age = x.at - i;
    if (x.step === 0 && age >= 1) { await desk.post(`/api/leads/${x.id}/notes`, { text: pick(["Qo'ng'iroq qildim, darslar haqida aytib berdim", "Ko'tarmadi, kechroq yana qo'ng'iroq qilaman", 'Narx va vaqtini tushuntirdim']), result_id: pick(L('calls').slice(0, 3)).id, next: i < 3 ? { day: plus(d, 1), time: '10:00' } : null }); await desk.post(`/api/leads/${x.id}/stage`, { stage_id: by('stages', "Bog'lan") }); x.step = 1; }
    else if (x.step === 1 && age >= 3) {
      if (i > 6 && chance(0.3)) { await desk.post(`/api/leads/${x.id}/stage`, { stage_id: L('stages').find((s) => s.key === 'rejected').id, reject_id: pick(L('rejects')).id }); x.step = -1; }
      else if (i <= 6 || chance(0.6)) { const g = groups.find((g) => g.pupils.filter((p) => !p.gone).length + (g.trials ?? 0) < 12 && g.name.startsWith(x.course.split(' ')[0])) ?? groups.find((g) => g.pupils.filter((p) => !p.gone).length + (g.trials ?? 0) < 12); if (!g) continue; const r = await desk.post(`/api/leads/${x.id}/join`, { group_id: g.id, trial: true, parents: false }); x.step = 2; x.g = g; g.trials = (g.trials ?? 0) + 1; }
    } else if (x.step === 2 && age >= 7) { // sinov darsidan keyin qoladi yoki ketadi
      const j = await desk.get(`/api/groups/${x.g.id}/journal?from=${d}&to=${d}`); const e = j?.pupils.find((p) => p.name === x.name); x.step = -1; x.g.trials--; if (!e) continue;
      if (chance(0.75)) { await desk.post(`/api/enrolls/${e.enroll_id}/accept`); const p = { id: e.student_id, name: x.name, good: 0.93, wit: 0.6 + rnd() * 0.4, pays: Math.min(28, dom + 1), part: false, g: x.g }; pupils.push(p); inGroup(p, x.g); } else await desk.post(`/api/enrolls/${e.enroll_id}/leave`, { left: true });
    }
  }
  if (i === 20) { const p = pupils[17]; const j = await desk.get(`/api/groups/${p.g.id}/journal?from=${d}&to=${d}`); await desk.post(`/api/enrolls/${j.pupils.find((x) => x.student_id === p.id).enroll_id}/leave`, { left: true }); p.gone = true; }
  if (i === 9) { await boss.post(`/api/students/${pupils[17].id}/archive`, { archived: true }); for (const x of leads.filter((x) => x.step === -1 && !x.g).slice(0, 4)) await boss.post(`/api/leads/${x.id}/archive`, { archived: true }); }
  if (i === 4) { const p = pupils[22]; const j = await desk.get(`/api/groups/${p.g.id}/journal?from=${d}&to=${d}`); await desk.post(`/api/enrolls/${j.pupils.find((x) => x.student_id === p.id).enroll_id}/pause`, { kind_id: by('pauses', 'Kasal'), from: d, to: plus(d, 10) }); }

  // To'lovlar
  clock(d, '11:30');
  for (const g of groups) for (const p of g.pupils) {
    if (p.gone || (p.pays !== dom && !(p.late === d))) continue; const w = await desk.get(`/api/students/${p.id}/money`); const row = w?.find((x) => x.group_id === g.id); const debt = row ? row.debt + row.left : 0; if (debt <= 0) continue;
    const half = p.part && chance(0.6); if (half) p.late = plus(d, 9); await desk.post('/api/receipts', { student_id: p.id, group_id: g.id, amount: half ? Math.round(debt / 2000) * 1000 : debt, method_id: pick([...L('methods'), L('methods')[0]]).id, day: d, note: '', key: key(), back: false });
  }
  // Xarajat, maosh
  const cost = (name, amount, note, cash = false) => boss.post('/api/expenses', { kind_id: by('costs', name), amount, branch_id: branch, cash, day: d, note, key: key() });
  if (dom === 3) await cost('Ijara', 4000000, 'Oylik ijara'); if (dom === 8) await cost('Kommunal', int(35, 60) * 10000, 'Elektr va gaz'); if (dom === 15) await cost('Reklama', int(40, 90) * 10000, 'Instagram reklama'); if (dom === 18) await cost('Jihoz', int(10, 30) * 10000, 'Marker va qog\'oz', true);
  if (dom === 5) { const m = month(plus(d, -10)); for (const w of (await boss.get(`/api/wages?month=${m}`)) ?? []) if (w.now.kind && !w.now.closed && w.now.amount > 0) { const bonus = chance(0.3); await boss.post(`/api/wages/${w.id}/close`, { month: m, amount: w.now.amount, extra: bonus ? 200000 : 0, note: bonus ? "Yaxshi natija uchun" : '' }); await boss.post(`/api/wages/${w.id}/pay`, { amount: w.now.amount + (bonus ? 200000 : 0), branch_id: branch, cash: false, day: d, month: m, note: '', key: key() }); } }

  // Darslar
  clock(d, '18:00'); if (!holiday(d)) await Promise.all(groups.map(async (g) => {
    if (!g.days.includes(week(d)) || g.moved === d || (last && g.start > now().toISOString().slice(11, 16))) return;
    const j = await g.t.get(`/api/groups/${g.id}/journal?from=${d}&to=${d}`); if (!j?.days.some((x) => x.day === d)) return;
    const here = j.pupils.filter((p) => p.from <= d && (!p.to || p.to > d) && !p.pauses.some((x) => x.from <= d && d <= x.to)).map((p) => ({ e: p.enroll_id, p: pupils.find((x) => x.id === p.student_id) ?? { good: 0.95, wit: 0.75 } })); if (!here.length) return;
    const items = here.map(({ e, p }) => { const came = p.fade > i ? 'kelmadi' : chance(p.good) ? (chance(0.05) ? 'kechikdi' : 'keldi') : 'kelmadi'; return { enroll_id: e, came, reason: came === 'kelmadi' && chance(0.5) ? pick(['Kasal', "To'yda", 'Maktabda tadbir']) : '' }; });
    await g.t.put(`/api/groups/${g.id}/marks`, { day: d, items }); if (chance(0.85)) await g.t.put(`/api/groups/${g.id}/homework`, { day: d, text: pick(HW) });
    for (const [k, { e, p }] of here.entries()) if (items[k].came !== 'kelmadi' && chance(0.6)) { const s = Math.min(1, Math.max(0.3, p.wit + (rnd() - 0.5) * 0.3)); const grade = Math.max(g.scale === 5 ? 2 : 0, Math.round(s * g.scale)); await g.t.put(`/api/groups/${g.id}/grades`, { day: d, enroll_id: e, grade, out_of: g.scale, remark: chance(0.2) ? pick(s > 0.75 ? GOOD : WEAK) : '' }); }
  }));
  // Kassa yopiladi
  if (!last && chance(0.8)) { clock(d, '20:15'); for (const t of (await desk.get('/api/tills')) ?? []) if (t.must > 0) { const off = chance(0.06) ? -5000 : 0; await desk.post(`/api/tills/${t.branch_id}/close`, { last_id: t.last_id, must: t.must, counted: t.must + off, handed: Math.max(0, Math.floor((t.must + off - 100000) / 100000) * 100000), note: off ? 'Qaytimda adashildi' : '' }); } }
}

// --- bugun ---
clock(T, '23:59');
for (const [m, text, k, time] of [[boss, "O'qituvchilar bilan yig'ilish", 1, '18:00'], [boss, "Ijara shartnomasini yangilash", 3, '11:00'], [desk, "Qarzdor ota-onalarga qo'ng'iroq", 0, '23:30'], [desk, 'Yangi oy uchun daftar buyurtma', 2, '10:00'], [teachers[0], 'IELTS sinov testini tayyorlash', 1, '15:00']]) await m.post('/api/todos', { text, day: plus(T, k), time, repeat: 'bir', staff_id: null, lead_id: null });
await desk.post(`/api/students/${ali.id}/notes`, { text: "Onasi bilan gaplashdik: natijasidan mamnun, IELTS guruhiga o'tmoqchi" });
for (const [slug, more] of [['bepul-dars', [['kurs', String(course['Ingliz tili'])], ['vaqt', 'v3'], ['daraja', 'v2']]], ['bepul-dars', [['kurs', String(course.Kimyo)], ['vaqt', 'v2'], ['daraja', 'v1']]], ['ochiq-eshiklar', [['necha', 'v2']]]]) { const w = person(); await fetch(`${API}/api/open/forms/${slug}`); await new Man('').post('/api/open/forms', { slug, ad: 'qish', replies: [['ism', w.name], ['tel', phone()], ...more].map(([id, v]) => ({ id, values: [v], other: '' })) }); }
await desk.post('/api/letters', { scope: 'guruhlar', ids: [groups[0].id], side: 'ota', text: "Hurmatli ota-onalar! Shanba kuni soat 11:00 da ochiq dars bo'ladi. Sizni ham kutamiz." });

console.log(`${groups.length} guruh, ${pupils.length} o'quvchi, ${leads.length} lid, ${Math.round((Date.now() - began) / 1000)} soniya, xato ${errors.length}`); for (const e of errors.slice(0, 25)) console.log(e);
process.exit(errors.length > 10 ? 1 : 0);
