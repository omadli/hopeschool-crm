import { notifications } from '@mantine/notifications';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { type Profile, signOut, useGroups, useMe } from './api.gen';

export type Area = keyof Profile['can'];
/** three: yo'q, ko'radi, o'zgartiradi. teacher: o'qituvchi rolida ham bor. extra: bo'lim emas, alohida huquq. Server ham shu qoidani tekshiradi. */
export const AREAS: Record<Area, { label: string; short?: string; hint: string; three?: true; teacher?: true; extra?: true }> = {
  lidlar: { label: 'Lidlar', hint: 'Arizalar, sinov darsiga yozish, qabul qilish', three: true },
  marketing: { label: 'Marketing', hint: 'Formalar, havolalar, reklama natijasi' },
  davomat: { label: 'Davomat', hint: 'Davomat, uyga vazifa va baho', three: true, teacher: true },
  oquvchilar: { label: "O'quvchilar", hint: "Qo'shish, tahrirlash, guruhga yozish", three: true, teacher: true },
  guruhlar: { label: 'Guruhlar', hint: 'Jadval, xona, narx', three: true },
  oqituvchilar: { label: "O'qituvchilar", hint: "Ro'yxat va ma'lumotlari", three: true },
  tolovlar: { label: "To'lovlar va qarz", hint: "To'lov qabul qilish, qarzdorlar", three: true },
  kassa: { label: 'Kassa', hint: 'Naqd pulni sanab yopish, kassadan xarajat yozish' },
  moliya: { label: 'Kirim va chiqim', hint: 'Xarajat yozish, maosh berish, foyda' },
  xabarlar: { label: 'Xabar yuborish', hint: "Ota-ona, o'quvchi va o'qituvchilarga", teacher: true },
  sozlamalar: { label: 'Sozlamalar va bot', hint: "Markaz, filial, ro'yxatlar" },
  tarix: { label: 'Tarix va kirishlar', hint: 'Hamma filial va hamma xodim amallari' },
  telefon: { label: "Telefon raqamlarini ko'radi", short: 'Telefonlar', hint: "O'quvchi va ota-ona raqami", teacher: true, extra: true },
  maosh: { label: "Maoshlarni ko'radi", short: 'Maoshlar', hint: "Xodimlar maoshi, o'qituvchi faqat o'zinikini", teacher: true, extra: true },
  kochir: { label: "Darsni ko'chiradi", short: "Dars ko'chirish", hint: "Darsni ko'chiradi, bekor qiladi, qo'shimcha dars qo'yadi", teacher: true, extra: true },
  chegirma: { label: 'Chegirma beradi', short: 'Chegirma', hint: "To'lov summasini kamaytiradi", extra: true },
  muzlat: { label: "O'qishni muzlatadi", short: 'Muzlatish', hint: 'Muzlatilgan kunlar uchun pul olinmaydi', extra: true },
  arxiv: { label: 'Arxivga soladi va qaytaradi', short: 'Arxiv', hint: "O'zi o'zgartira oladigan bo'limlarda", extra: true },
  excel: { label: 'Excel yuklab oladi', short: 'Excel', hint: "Ro'yxatlar kompyuterga tushadi", teacher: true, extra: true },
  topshir: { label: "Boshqalarga eslatma qo'yadi", short: 'Topshiriq berish', hint: "O'chiq bo'lsa, faqat o'ziga", extra: true },
};
export const areas = Object.entries(AREAS) as [Area, (typeof AREAS)[Area]][];

/** Kirgan odam. Faqat kirilgandan keyingi sahifalarda chaqiriladi. */
export function useMine() {
  const me = useMe().data!;
  const can = (a: Area, level = 1) => me.owner || (me.can[a] ?? 0) >= level;
  const all = !me.branch_id;
  const study = can('guruhlar') || can('oquvchilar') || can('davomat') || can('kochir');
  return { me, can, study, settings: all && can('sozlamalar', 2), history: all && can('tarix') };
}

/** Ko'rinadigan guruhlar: ro'yxat va id bo'yicha topish. */
export function useMyGroups() {
  const q = useGroups(); const all = q.data ?? [];
  return { q, all, live: all.filter((g) => !g.archived), of: (id: number) => all.find((g) => g.id === id) };
}

/** Sahifa qayta yuklanadi: oldingi odamning ma'lumoti xotirada qolmaydi. */
export const leave = async () => { await signOut(); location.assign('/'); };

export const ok = (message: string) => notifications.show({ color: 'green', message });

/** Saqlash: tugma aylanadi, xato oynada ko'rinadi, bo'lsa hamma ro'yxat yangilanadi. */
export function useSave() {
  const all = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const run = async (work: () => Promise<unknown>, done?: string, then?: () => void) => {
    setBusy(true); setError('');
    try {
      await work();
      await all.invalidateQueries();
      if (done) ok(done);
      then?.();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, setError, run };
}

export const digits = (v: string) => { const d = v.replace(/\D/g, ''); return (d.length > 9 && d.startsWith('998') ? d.slice(3) : d).slice(0, 9); };
export const mask = (d: string) => [d.slice(0, 2), d.slice(2, 5), d.slice(5, 7), d.slice(7, 9)].filter(Boolean).join(' ');
export const phoneText = (d: string) => `+998 ${mask(d)}`;

const MONTHS = ['yanvar', 'fevral', 'mart', 'aprel', 'may', 'iyun', 'iyul', 'avgust', 'sentabr', 'oktabr', 'noyabr', 'dekabr'];
const clock = new Intl.DateTimeFormat('en-CA', { timeZone: 'Asia/Tashkent', year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
/** Doim Toshkent vaqti: "bugun, 14:05", "22.12.2026, 09:30". */
export function when(at: string, now = Date.now()) {
  const read = (d: number) => { const p = Object.fromEntries(clock.formatToParts(d).map((x) => [x.type, x.value])); return { day: `${p.year}-${p.month}-${p.day}`, time: `${p.hour}:${p.minute}` }; };
  const t = read(Date.parse(at)); const today = read(now);
  const day = t.day === today.day ? 'bugun' : t.day === read(now - 864e5).day ? 'kecha' : dayText(t.day);
  return `${day}, ${t.time}`;
}

// --- kunlar: hammasi "2026-12-23" ko'rinishidagi matn, vaqt mintaqasi aralashmaydi ---
export const addDays = (d: string, n: number) => new Date(Date.parse(`${d}T00:00Z`) + n * 864e5).toISOString().slice(0, 10);
/** 1 dushanba … 7 yakshanba */
export const weekday = (d: string) => ((new Date(`${d}T00:00Z`).getUTCDay() + 6) % 7) + 1;
export const mondayOf = (d: string) => addDays(d, 1 - weekday(d));
export const DAYS = ['Du', 'Se', 'Cho', 'Pa', 'Ju', 'Sha', 'Yak'];
export const today = (now = Date.now()) => clock.format(now).slice(0, 10);
/** Hozirgi soat: "14:05" */
export const time = (now = Date.now()) => clock.format(now).slice(-5);
/** Oylar "2026-12" ko'rinishida. */
export const addMonths = (m: string, n: number) => { const k = Number(m.slice(0, 4)) * 12 + Number(m.slice(5)) - 1 + n; return `${Math.floor(k / 12)}-${String((k % 12) + 1).padStart(2, '0')}`; };
export const monthText = (m: string) => { const t = MONTHS[Number(m.slice(5)) - 1]; return `${t[0].toUpperCase()}${t.slice(1)} ${m.slice(0, 4)}`; };
/** Necha foiz darsga kelgan. Belgi yo'q bo'lsa bo'sh. */
export const share = (marks: { came?: string | null }[]) => { const all = marks.filter((m) => m.came); return all.length ? Math.round((all.filter((m) => m.came !== 'kelmadi').length / all.length) * 100) : undefined; };
/** "2026-01-05" → "05.01.2026" */
export const dayText = (d: string) => d.split('-').reverse().join('.');
/** "Bugun", "Ertaga" yoki "05.01.2026, ju" */
export const nearDay = (d: string, now = today()) => (d === now ? 'Bugun' : d === addDays(now, 1) ? 'Ertaga' : `${dayText(d)}, ${DAYS[weekday(d) - 1].toLowerCase()}`);
/** Har yili o'sha kuni keladigan rasmiy bayramlar. Hayitlar kuni har yili alohida e'lon qilinadi. */
const OFFICIAL = { '01-01': 'Yangi yil', '03-08': 'Xotin-qizlar kuni', '03-21': "Navro'z", '05-09': 'Xotira va qadrlash kuni', '09-01': 'Mustaqillik kuni', '10-01': "O'qituvchi va murabbiylar kuni", '12-08': 'Konstitutsiya kuni' };
/** Bir yil ichidagi, hali kiritilmaganlari, yaqini birinchi. */
export const officialDays = (known: { from: string; to: string }[], now = today()) => Object.entries(OFFICIAL)
  .map(([d, name]) => ({ name, day: `${Number(now.slice(0, 4)) + (d < now.slice(5) ? 1 : 0)}-${d}` }))
  .filter((x) => !known.some((h) => h.from <= x.day && x.day <= h.to)).sort((a, b) => a.day.localeCompare(b.day));
export const daysText = (days: number[]) => { const s = days.join(''); return s === '135' ? 'Toq kunlar' : s === '246' ? 'Juft kunlar' : s === '1234567' ? 'Har kuni' : days.map((d) => DAYS[d - 1]).join(', '); };
export const num = (n: number) => String(n).replace(/\B(?=(\d{3})+$)/g, ' ');
/** "09:30" ga daqiqa qo'shadi. */
export const later = (time: string, minutes: number) => { const [h, m] = time.split(':').map(Number); const t = Math.min(23 * 60 + 59, h * 60 + m + minutes); return `${String(Math.floor(t / 60)).padStart(2, '0')}:${String(t % 60).padStart(2, '0')}`; };
export const lasts = (start: string, end: string) => { const [a, b] = [start, end].map((x) => Number(x.slice(0, 2)) * 60 + Number(x.slice(3))); return b - a; };

/** "Chrome, Windows kompyuter". Tartib muhim: Edge va Opera ham o'zini Chrome deydi. */
export function deviceName(agent: string) {
  const find = (list: [RegExp, string][]) => list.find(([r]) => r.test(agent))?.[1];
  const app = find([[/Telegram/, 'Telegram'], [/Edg/, 'Edge'], [/OPR|Opera/, 'Opera'], [/YaBrowser/, 'Yandex'], [/SamsungBrowser/, 'Samsung Internet'], [/Firefox|FxiOS/, 'Firefox'], [/Chrome|CriOS/, 'Chrome'], [/Safari/, 'Safari']]);
  const kind = find([[/iPhone/, 'iPhone'], [/iPad/, 'iPad'], [/Android/, 'Android telefon'], [/Windows/, 'Windows kompyuter'], [/Mac OS/, 'Mac kompyuter'], [/Linux/, 'Linux kompyuter']]);
  return [app, kind].filter(Boolean).join(', ') || "Noma'lum qurilma";
}

/** Vaqtinchalik parol. O'xshash belgilar (0 O 1 l) yo'q: telefonda aytib bersa bo'ladi. */
export function newPassword() {
  const letters = 'abcdefghjkmnpqrstuvwxyz23456789'; // 31 ta
  const out: string[] = [];
  while (out.length < 10) for (const b of crypto.getRandomValues(new Uint8Array(16))) if (b < 248 && out.length < 10) out.push(letters[b % 31]);
  return `${out.slice(0, 5).join('')}-${out.slice(5).join('')}`;
}

/** Baho va u necha balldan ekani. 5 ballikda faqat raqamning o'zi. */
type Score = { grade?: number | null; out_of: number };
export const ball = ({ grade, out_of }: Score) => (out_of === 5 ? `${grade}` : `${grade} / ${out_of}`);
const percent = ({ grade, out_of }: Score) => ((grade ?? 0) * 100) / out_of;
/** Rangi uchun 5 baholikdagi o'rni, serverdagi `Score::level` bilan bir xil. */
export const level = (s: Score) => { const p = percent(s); return s.out_of === 5 ? s.grade : p >= 86 ? 5 : p >= 71 ? 4 : p >= 56 ? 3 : 2; };
/** O'rtachasi. Guruhlarda tizim har xil bo'lsa foizda. */
export const mean = (marks: Score[]) => {
  const g = marks.filter((m) => m.grade != null); const n = g.length; if (!n) return { n, text: '–' };
  const avg = (f: (s: Score) => number) => g.reduce((a, s) => a + f(s), 0) / n; const of = g[0].out_of;
  if (g.some((s) => s.out_of !== of)) return { n, text: `${Math.round(avg(percent))}%` };
  const text = avg((s) => s.grade!).toFixed(1).replace('.0', ''); return { n, text: of === 5 ? text : `${text} / ${of}` };
};

/** Savolning javoblari: variant bo'yicha soni, ko'pi oldinda. Erkin yozilgan javob sanalmaydi. */
export function tally(q: { kind: string; opts: { name: string }[] }, texts: string[]): [string, number][] {
  const n = new Map<string, number>(); const add = (x: string) => n.set(x, (n.get(x) ?? 0) + 1);
  for (const text of texts) {
    if (q.kind !== 'checks') { add(q.kind === 'rate' ? `${text} yulduz` : text); continue; }
    // Bir nechta tanlov vergul bilan yozilgan. Variant nomining o'zida ham vergul bo'lishi mumkin.
    let rest = text; for (const o of [...q.opts].sort((a, b) => b.name.length - a.name.length)) if (`, ${rest}, `.includes(`, ${o.name}, `)) { add(o.name); rest = `, ${rest}, `.replace(`, ${o.name}, `, ', ').slice(2, -2); }
    if (rest.trim()) add('Boshqa');
  }
  return [...n].sort((a, b) => b[1] - a[1]);
}
