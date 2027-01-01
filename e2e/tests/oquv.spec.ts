import writeXlsx from 'write-excel-file/node';
import { call, expect, firstSignIn, fits, must, person, school, test, today } from './umumiy';

test("o'quvchini guruhga yozish va arxivlash", async ({ page }) => {
  const s = await school(page); const name = `Nodira ${s.t}`;
  await page.goto(`/guruhlar/${s.group.id}`);
  await page.getByRole('button', { name: "O'quvchi qo'shish" }).click();
  const box = page.getByRole('dialog');
  await box.getByLabel('Telefon raqami').fill(`97${s.t}1`);
  await box.getByLabel('Ism-familiya').fill(name);
  await page.getByRole('button', { name: "Qo'shish", exact: true }).click();
  await page.getByRole('link', { name, exact: true }).click();
  await page.getByRole('button', { name: 'Amallar', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Arxivga solish' }).click();
  await page.getByRole('button', { name: 'Arxivga solish' }).click();
  await expect(page).toHaveURL(/oquvchilar$/);
  await page.goto('/arxiv');
  await page.getByRole('button', { name: `${name}: qaytarish` }).click();
  await expect(page.getByRole('button', { name: `${name}: qaytarish` })).toHaveCount(0);
});

test.describe('rad javoblar', () => {
  test.use({ rad: true });
  test('band xona va band o\'qituvchi', async ({ page }) => {
  const s = await school(page); const plan = s.body.plan;
  const room = await call(page, 'POST', '/api/groups', { ...s.body, name: `Boshqa ${s.t}` });
  expect(room.status).toBe(409); expect(room.data.message).toContain(s.group.name);
  const busy = await call(page, 'POST', '/api/groups', { ...s.body, name: `Boshqa ${s.t}`, plan: { ...plan, room_id: s.rooms[1] } });
  expect(busy.status).toBe(409);
  });
});

test("arxivdan butunlay o'chirish", async ({ page }) => {
  const s = await school(page); const name = `Xato ${s.t}`; await page.setViewportSize({ width: 390, height: 844 });
  const id = await must(page, 'POST', '/api/students', { name, phone: `97${s.t}3`, parent_name: '', parent_phone: '', group_id: null, trial: false });
  await must(page, 'POST', `/api/students/${id}/archive`, { archived: true });
  await page.goto('/arxiv'); const bin = page.getByRole('button', { name: `${name}: butunlay o'chirish` }); await bin.click();
  const box = page.getByRole('dialog'); await expect(box).toContainText("Qaytarib bo'lmaydi"); await fits(page);
  await box.getByRole('button', { name: "O'chirish", exact: true }).click(); await expect(box).toHaveCount(0); await expect(bin).toHaveCount(0);
});

test("bitta darsni ko'chirish va qaytarish", async ({ page }) => {
  // Kamida bir hafta keyin: dars hali boshlanmagan. Bayramda dars bo'lmaydi, undan keyingi kun olinadi.
  const s = await school(page); const off: { from: string; to: string; archived: boolean }[] = await must(page, 'GET', '/api/holidays');
  const days = Array.from({ length: 60 }, (_, i) => new Date(Date.parse(today()) + (7 + i) * 864e5).toISOString().slice(0, 10));
  const next = days.find((d) => !off.some((h) => !h.archived && h.from <= d && d <= h.to))!;
  await must(page, 'PUT', `/api/groups/${s.group.id}`, { ...s.body, plan: { ...s.body.plan, days: [((new Date(next).getUTCDay() + 6) % 7) + 1], start: '10:00', end: '11:00' } });
  await page.goto(`/jadval?kun=${next}`);
  const slot = page.locator('button.slot', { hasText: s.group.name }); const box = page.getByRole('dialog');
  await slot.first().click();
  await page.getByRole('button', { name: "Ko'chirish", exact: true }).click();
  await box.locator('.mantine-Chip-label').first().click();
  await box.getByLabel('Sababi').fill('bayram');
  await page.getByRole('button', { name: "Ko'chirish", exact: true }).click();
  await expect(box).toHaveCount(0);
  await expect(page.locator('.slot.gone', { hasText: s.group.name })).toBeVisible();
  const { lessons } = await must(page, 'GET', `/api/schedule?from=${today()}&to=${new Date(Date.parse(next) + 30 * 864e5).toISOString().slice(0, 10)}&group=${s.group.id}`);
  await page.goto(`/jadval?kun=${lessons.find((l: any) => l.moved).day}`);
  await slot.filter({ hasText: "ko'chgan" }).click();
  await page.getByRole('button', { name: "O'z vaqtiga qaytarish" }).click();
  await expect(box).toHaveCount(0);
  await expect(page.locator('.slot.gone', { hasText: s.group.name })).toHaveCount(0);
  // Guruhdagilarga xabar yozildi: botga ulangan-ulanmagani ham ko'rinadi.
  await page.goto('/xabarlar');
  for (const text of ["Dars o'z vaqtiga qaytdi", "Dars ko'chirildi", "Dars jadvali o'zgardi"]) await expect(page.locator('.card').filter({ hasText: `${text}: ${s.group.name}` })).toContainText('Hech kimga yetmadi');
});

test("darsni bekor qilish, tiklash va qo'shimcha dars", async ({ page }) => {
  // Har kuni darsi bor guruhda qo'shimcha darsga bo'sh kun qolmaydi: haftada uch kunlik qilinadi
  const s = await school(page); await must(page, 'PUT', `/api/groups/${s.group.id}`, { ...s.body, plan: { ...s.body.plan, days: [1, 3, 5], start: '10:00', end: '11:00' } }); await page.setViewportSize({ width: 390, height: 844 });
  const until = new Date(Date.parse(today()) + 45 * 864e5).toISOString().slice(0, 10); const view = () => must(page, 'GET', `/api/schedule?from=${today()}&to=${until}&group=${s.group.id}`);
  const l = (await view()).lessons.find((x: any) => x.day > today());
  await page.goto(`/jadval?kun=${l.day}`); const slot = page.locator('button.slot', { hasText: s.group.name }); const box = page.getByRole('dialog');
  await slot.click(); await page.getByRole('button', { name: 'Bekor qilish', exact: true }).click();
  await box.getByLabel('Sababi').fill('kasal'); await fits(page);
  await box.getByRole('button', { name: 'Darsni bekor qilish' }).click(); await expect(box).toHaveCount(0);
  await expect(slot).toContainText('Bekor qilingan');
  // O'rniga boshqa kun dars qo'yiladi, keyin bekor qilingani tiklanadi
  await slot.click(); await page.getByRole('button', { name: "O'rniga boshqa kun dars qo'yish" }).click();
  await box.locator('.mantine-Chip-label').first().click(); await fits(page);
  await box.getByRole('button', { name: "Dars qo'yish", exact: true }).click(); await expect(box).toHaveCount(0);
  const now = await view(); expect(now.cancelled).toHaveLength(1); expect(now.lessons.filter((x: any) => x.extra)).toHaveLength(1);
  await slot.first().click(); await page.getByRole('button', { name: 'Darsni tiklash' }).click(); await expect(box).toHaveCount(0);
  await expect(slot.first()).not.toContainText('Bekor qilingan');
  await page.goto(`/guruhlar/${s.group.id}`); await expect(page.getByText("Qo'shimcha dars:")).toBeVisible();
  await page.goto('/xabarlar');
  for (const text of ['Dars bekor qilindi', "Qo'shimcha dars", 'Dars tiklandi']) await expect(page.locator('.card').filter({ hasText: `${text}: ${s.group.name}` })).toBeVisible();
});

test("Excel'dan ko'chirish", async ({ page }) => {
  const s = await school(page);
  const file = async (rows: (string | number | null)[][]) => ({ name: 'royxat.xlsx', mimeType: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', buffer: await writeXlsx([['Ism-familiya', 'Telefon', 'Ota-onasi', 'Ota-ona telefoni', 'Guruh', "Eski qarz, so'm"], ...rows].map((r) => r.map((v) => (v === null ? null : typeof v === 'number' ? { value: v, type: Number } : { value: v, type: String })))).toBuffer() });
  await page.goto('/oquvchilar');
  await page.getByRole('button', { name: 'Excel', exact: true }).click();
  await page.getByRole('menuitem', { name: "Excel'dan ko'chirish" }).click();
  const input = page.locator('input[type=file]');
  await input.setInputFiles(await file([[`Bir ${s.t}`, Number(`97${s.t}1`), null, null, s.group.name, 150000], [`Ikki ${s.t}`, '12', null, null, null, null]]));
  await expect(page.getByText(`3-qator: Ikki ${s.t}`)).toBeVisible();
  await input.setInputFiles(await file(Array.from({ length: 5 }, (_, i) => [`Kochgan${i} ${s.t}`, `97${s.t}${i}`, null, null, s.group.name, null])));
  await page.getByRole('button', { name: "5 ta o'quvchini saqlash" }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect((await must(page, 'GET', `/api/students?q=Kochgan0 ${s.t}`)).rows).toHaveLength(1);
});

test("cheklangan rol faqat o'ziga ochilganini ko'radi", async ({ page, browser }) => {
  const s = await school(page); const phone = `91${s.t}7`;
  const role = await must(page, 'POST', '/api/roles', { name: `Qabul ${s.t}`, note: '', can: { oquvchilar: 1 } });
  await must(page, 'POST', '/api/staff', { name: `Qabul ${s.t}`, phone, role_id: role, branch_id: s.branch, password: 'vaqtincha-1' });
  // rad emas: menyudagi biror sahifa yopiq manzilni so'rasa, test yiqiladi
  const { page: v, done } = await person(browser, 1280);
  await firstSignIn(v, phone);
  for (const url of ['/', '/jadval', '/guruhlar', `/guruhlar/${s.group.id}`, '/oquvchilar', `/oquvchilar/${s.pupils[0].id}`]) {
    await v.goto(url);
    await expect(v.getByRole('heading', { level: 1 })).toBeVisible();
    await expect(v.locator('[aria-busy]')).toHaveCount(0);
    await expect(v.getByText(/\+998/)).toHaveCount(0); // telefon ruxsati yo'q
  }
  await expect(v.getByRole('button', { name: 'Kabinetga kirish' })).toHaveCount(0);
  for (const url of ['/xodimlar', '/sozlamalar', '/tarix', '/davomat']) { await v.goto(url); await expect(v).toHaveURL(/\/$/); }
  await done();
});

test("o'qituvchi o'z guruhiga o'quvchi qo'shadi, begona guruhga qo'sha olmaydi", async ({ page, browser }) => {
  const s = await school(page); const other = await school(page); const one = await person(browser, 360, true); const p = one.page;
  await firstSignIn(p, s.teacher.phone);
  await p.goto('/guruhlar'); await p.getByText(s.group.name).first().click();
  await p.getByRole('button', { name: "O'quvchi qo'shish" }).click(); const box = p.getByRole('dialog');
  // Boshqa guruhdagi bola raqamidan topiladi
  await box.getByLabel('Telefon raqami').fill(other.pupils[0].phone); await expect(box.getByText(other.pupils[0].name)).toBeVisible();
  await box.getByRole('button', { name: "Guruhga qo'shish" }).click(); await expect(box).toBeHidden(); await expect(p.getByRole('link', { name: other.pupils[0].name })).toBeVisible();
  // Yangi bola: raqam va ism yetadi
  await p.getByRole('button', { name: "O'quvchi qo'shish" }).click(); await box.getByLabel('Telefon raqami').fill(`91${s.t}5`); await box.getByLabel('Ism-familiya').fill(`Yangi ${s.t}`);
  await box.getByRole('button', { name: "Qo'shish", exact: true }).click(); await expect(p.getByRole('link', { name: `Yangi ${s.t}` })).toBeVisible(); await fits(p);
  const add = (group_id: number | null) => p.evaluate(async (body) => (await fetch('/api/students', { method: 'POST', headers: { 'content-type': 'application/json' }, body })).status, JSON.stringify({ name: 'Begona', phone: `91${s.t}6`, parent_name: '', parent_phone: '', group_id, trial: false }));
  expect(await add(other.group.id)).toBe(422); expect(await add(null)).toBe(422);
  await one.done();
});
