import { notifications } from '@mantine/notifications';
import { useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { type Profile, signOut, useMe } from './api.gen';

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
  kassa: { label: 'Kassa', hint: 'Naqd pulni sanab yopish' },
  moliya: { label: 'Kirim va chiqim', hint: 'Xarajat yozish, maosh berish, foyda' },
  xabarlar: { label: 'Xabar yuborish', hint: "Ota-ona, o'quvchi va o'qituvchilarga", teacher: true },
  sozlamalar: { label: 'Sozlamalar va bot', hint: "Markaz, filial, ro'yxatlar" },
  tarix: { label: 'Tarix va kirishlar', hint: 'Hamma filial va hamma xodim amallari' },
  telefon: { label: "Telefon raqamlarini ko'radi", short: 'Telefonlar', hint: "O'quvchi va ota-ona raqami", teacher: true, extra: true },
  maosh: { label: "Maoshlarni ko'radi", short: 'Maoshlar', hint: "O'qituvchilar maoshi, o'qituvchi faqat o'zinikini", teacher: true, extra: true },
  kochir: { label: "Darsni ko'chiradi", short: "Dars ko'chirish", hint: 'Bitta darsni boshqa kun yoki vaqtga', teacher: true, extra: true },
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
  return { me, can, settings: all && can('sozlamalar', 2), history: all && can('tarix') };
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
/** Doim Toshkent vaqti: "bugun, 14:05", "22-dekabr, 09:30". */
export function when(at: string, now = Date.now()) {
  const read = (d: number) => { const p = Object.fromEntries(clock.formatToParts(d).map((x) => [x.type, x.value])); return { day: `${p.year}-${p.month}-${p.day}`, year: p.year, text: `${Number(p.day)}-${MONTHS[Number(p.month) - 1]}`, time: `${p.hour}:${p.minute}` }; };
  const t = read(Date.parse(at)); const today = read(now);
  const day = t.day === today.day ? 'bugun' : t.day === read(now - 864e5).day ? 'kecha' : t.year === today.year ? t.text : `${t.text} ${t.year}`;
  return `${day}, ${t.time}`;
}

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
