import { call, expect, must, school, test } from './umumiy';

test("o'quvchini guruhga yozish va arxivlash", async ({ page }) => {
  const s = await school(page); const name = `Nodira ${s.t}`;
  await page.goto(`/guruhlar/${s.group.id}`);
  await page.getByRole('button', { name: "O'quvchi qo'shish" }).click();
  const box = page.getByRole('dialog');
  await box.getByLabel('Telefon raqami').fill(`97${s.t}1`);
  await box.getByLabel('Ism-familiya').fill(name);
  await page.getByRole('button', { name: "Qo'shish", exact: true }).click();
  await page.getByText(name, { exact: true }).click();
  await page.getByRole('button', { name: 'Amallar' }).click();
  await page.getByRole('menuitem', { name: 'Arxivga solish' }).click();
  await page.getByRole('button', { name: 'Arxivga solish' }).click();
  await expect(page).toHaveURL(/oquvchilar$/);
  await page.goto('/arxiv');
  await page.getByRole('button', { name: `${name}: qaytarish` }).click();
  await expect(page.getByRole('button', { name: `${name}: qaytarish` })).toHaveCount(0);
});

test('band xona va band o\'qituvchi rad etiladi', async ({ page }) => {
  const s = await school(page); const plan = s.body.plan;
  const room = await call(page, 'POST', '/api/groups', { ...s.body, name: `Boshqa ${s.t}` });
  expect(room.status).toBe(409); expect(room.data.message).toContain(s.group.name);
  const busy = await call(page, 'POST', '/api/groups', { ...s.body, name: `Boshqa ${s.t}`, plan: { ...plan, room_id: s.rooms[1] } });
  expect(busy.status).toBe(409);
  await must(page, 'GET', '/api/health/ready');
});
