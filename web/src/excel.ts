import writeXlsxFile from 'write-excel-file/browser';
import type { ImportRow } from './api.gen';
import { dayText, today } from './lib';

type Cell = string | number | null | undefined;
/** Birinchi qator sarlavha. Son son bo'lib tushadi, telefon matn bo'lib qoladi. */
export async function toExcel(name: string, head: string[], rows: Cell[][]) {
  const cells = [head.map((value) => ({ value, fontWeight: 'bold' as const, backgroundColor: '#D9E6FF' })), ...rows.map((r) => r.map((v) => (v === undefined || v === null || v === '' ? null : typeof v === 'number' ? { value: v, type: Number, format: '#,##0' } : { value: v, type: String })))];
  const columns = head.map((h, i) => ({ width: Math.min(40, Math.max(h.length, ...rows.map((r) => String(r[i] ?? '').length)) + 3) }));
  await writeXlsxFile(cells, { columns, stickyRowsCount: 1 }).toFile(`${name} ${dayText(today())}.xlsx`);
}

const HEAD = ['Ism-familiya', 'Telefon', 'Ota-onasi', 'Ota-ona telefoni', 'Guruh', "Eski qarz, so'm"];
export const template = () => toExcel("O'quvchilar shabloni", HEAD, []);

/** line: fayldagi qator raqami, xatoni topish uchun. */
export type Row = ImportRow & { line: number };
/** Shablon bo'yicha qatorlar yoki odamga tushunarli xato. Bo'sh qatorlar tashlanadi. */
export function readRows(sheet: unknown[][]): Row[] | string {
  const text = (v: unknown) => (v === null || v === undefined ? '' : String(v).trim());
  const head = (sheet[0] ?? []).map(text);
  if (HEAD.some((h, i) => head[i] !== h)) return "Bu shablon emas. Shablonni yuklab oling va o'shanga yozing";
  const rows = sheet.slice(1).map((r, i) => {
    const [name, phone, parent_name, parent_phone, group, debt] = HEAD.map((_, k) => text(r[k])); const sum = Number(debt.replace(/\s/g, ''));
    return { line: i + 2, name, phone, parent_name, parent_phone, group, debt: Number.isSafeInteger(sum) ? sum : -1 };
  }).filter((r) => r.name || r.phone || r.parent_name || r.parent_phone || r.group || r.debt);
  if (!rows.length) return "Faylda o'quvchi yo'q";
  return rows.length > 1000 ? "Bir martada ko'pi bilan 1000 qator. Faylni bo'lib yuklang" : rows;
}
export async function readFile(file: File) {
  // Worker'siz variant: sayt xavfsizlik qoidasi begona worker'ga yo'l qo'ymaydi.
  const { readSheet } = await import('read-excel-file/web-worker');
  return readRows(await readSheet(file).catch(() => []));
}
