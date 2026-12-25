import { type Browser, expect, type Page, test as base } from '@playwright/test';

export { expect };
export const OWNER = { phone: process.env.OWNER_PHONE ?? '900000009', password: process.env.OWNER_PASSWORD ?? 'mashq-parol-1' };
export const PASSWORD = 'sinov-paroli-1';
const TEMP = 'vaqtincha-1';

/** Konsoldagi xato va har bir rad javob testni yiqitadi. rad: test rad javobni ataylab chaqiradi. */
export function watch(page: Page, rad = false) {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => { if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errors.push(m.text()); });
  page.on('response', (r) => {
    const guest = r.status() === 401 && r.url().endsWith('/api/me'); // kirmagan odam kirish oynasini ko'radi
    if (r.status() >= 500 || (r.status() >= 400 && !rad && !guest)) errors.push(`${r.status()} ${r.url()}`);
  });
  return errors;
}
export const test = base.extend<{ rad: boolean }>({
  rad: [false, { option: true }],
  // Yonma-yon testlar turli odamlardek: har biri o'z manzilidan, aks holda bitta IP chegarasiga (429) uriladi.
  extraHTTPHeaders: async ({}, use, info) => use({ 'X-Real-IP': `10.90.0.${info.parallelIndex + 1}` }),
  page: async ({ page, rad }, use) => { const errors = watch(page, rad); await use(page); expect(errors).toEqual([]); },
});

export const today = () => new Date(Date.now() + 5 * 36e5).toISOString().slice(0, 10);
/** Takrorlanmas: 6 raqam. Testlar yonma-yon ishlaydi, bazani bo'shatish shart emas. */
export const unique = () => String(Math.floor(Math.random() * 1e6)).padStart(6, '0');

/** Brauzerning o'zidan so'rov: cookie va himoyalar haqiqiydek ishlaydi. */
export async function call(page: Page, method: string, url: string, body?: unknown): Promise<{ status: number; data: any }> {
  if (page.url() === 'about:blank') await page.goto('/');
  return page.evaluate(async ([m, u, b]) => {
    const r = await fetch(u as string, { method: m as string, headers: { 'content-type': 'application/json' }, body: b === undefined ? undefined : JSON.stringify(b) });
    const t = await r.text(); return { status: r.status, data: t ? JSON.parse(t) : null };
  }, [method, url, body] as const);
}
export async function must(page: Page, method: string, url: string, body?: unknown) {
  const r = await call(page, method, url, body); expect(r.status, `${method} ${url} ${JSON.stringify(r.data)}`).toBeLessThan(300); return r.data;
}

export async function signIn(page: Page, phone: string, password: string) {
  await page.goto('/');
  await page.getByLabel('Telefon raqam').fill(phone);
  await page.getByLabel('Parol', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Kirish', exact: true }).click();
}
/** Vaqtinchalik parol bilan kirib, o'zinikini qo'yadi. */
export async function firstSignIn(page: Page, phone: string, temp = TEMP) {
  await signIn(page, phone, temp);
  await page.getByLabel('Sizga berilgan parol').fill(temp);
  await page.getByLabel('Yangi parol', { exact: true }).fill(PASSWORD);
  await page.getByLabel('Yangi parol, yana bir marta').fill(PASSWORD);
  await page.getByRole('button', { name: 'Parolni almashtirish' }).click();
  await page.getByRole('link', { name: 'Profilim' }).or(page.getByRole('button', { name: 'Yana' })).first().waitFor();
}
/** Boshqa odam: alohida brauzer oynasi, telefon o'lchamida. */
export async function person(browser: Browser, width = 360, rad = false) {
  const context = await browser.newContext({ storageState: { cookies: [], origins: [] }, viewport: { width, height: 760 }, hasTouch: width < 500 });
  const page = await context.newPage(); const errors = watch(page, rad);
  return { page, done: async () => { await context.close(); expect(errors).toEqual([]); } };
}
/** Sahifa yonga surilmasin. */
export const fits = async (page: Page) => expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), `${page.url()} yonga chiqdi`).toBeLessThanOrEqual(0);

export type School = Awaited<ReturnType<typeof school>>;
/** O'z filiali, o'qituvchisi, har kuni darsi bor guruhi va ikki o'quvchisi. */
export async function school(page: Page) {
  const t = unique();
  const branch = await must(page, 'POST', '/api/branches', { name: `Filial ${t}`, address: '', map_url: '', rooms: [{ id: null, name: '1-xona' }, { id: null, name: '2-xona' }] });
  const rooms = (await must(page, 'GET', '/api/branches')).find((b: any) => b.id === branch).rooms.map((r: any) => r.id) as number[];
  const role = (await must(page, 'GET', '/api/roles')).find((r: any) => r.key === 'teacher').id;
  const teacher = { name: `Sardor ${t}`, phone: `94${t}1` };
  const teacherId = await must(page, 'POST', '/api/staff', { ...teacher, role_id: role, branch_id: branch, password: TEMP });
  const plan = { from: today(), days: [1, 2, 3, 4, 5, 6, 7], start: '00:00', end: '23:55', room_id: rooms[0] };
  const group = { id: 0, name: `Ingliz ${t}` };
  const body = { name: group.name, course_id: null, branch_id: branch, teacher_id: teacherId, price: 300_000, capacity: 12, plan };
  group.id = await must(page, 'POST', '/api/groups', body);
  const pupils = [
    { id: 0, name: `Madina ${t}`, phone: `95${t}1`, parent_name: 'Gulnora opa', parent_phone: `93${t}9` },
    { id: 0, name: `Jasur ${t}`, phone: `95${t}2`, parent_name: '', parent_phone: `93${t}8` },
  ];
  for (const p of pupils) { const { id: _, ...form } = p; p.id = await must(page, 'POST', '/api/students', { ...form, group_id: group.id, trial: false }); }
  return { t, branch, rooms, teacher, teacherId, group, body, pupils };
}
