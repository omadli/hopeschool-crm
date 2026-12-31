import { expect, fits, must, school, test, today } from './umumiy';

test('chegirma beriladi, hisob kamayadi, xatosi bekor qilinadi', async ({ page }) => {
  const s = await school(page); const [kid] = s.pupils;
  const charge = async () => (await must(page, 'GET', `/api/students/${kid.id}/money`))[0].charges[0];
  const full = (await charge()).amount;
  await page.goto(`/oquvchilar/${kid.id}`);
  await page.getByRole('button', { name: `${s.group.name}: amallar` }).click();
  await page.getByRole('menuitem', { name: 'Chegirma berish' }).click();
  const sheet = page.getByRole('dialog');
  // Tur tanlansa, foizi sozlamadan o'zi chiqadi.
  await sheet.getByRole('button', { name: 'Xodim farzandi' }).click();
  await expect(sheet.getByLabel('Miqdori')).toHaveValue('50%');
  await expect(sheet).toContainText("150 000 so'm");
  await sheet.getByRole('button', { name: 'Chegirma berish' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.getByText(/Chegirma 50%: Xodim farzandi/)).toBeVisible();
  const half = await charge();
  expect(half.amount + half.discount).toBe(full);
  expect(Math.abs(half.amount - full / 2)).toBeLessThanOrEqual(1000);

  await page.goto(`/chegirmalar?guruh=${s.group.id}`);
  const row = page.locator('[data-discount]').filter({ hasText: kid.name });
  await expect(row).toContainText('50%');
  await fits(page);
  await row.getByRole('button', { name: 'Xato berilgan' }).click();
  await sheet.getByRole('button', { name: 'Bekor qilish' }).click();
  await expect(row).toHaveCount(0);
  expect((await charge()).amount).toBe(full);
});

test("muzlatilgan o'quvchiga davomat ham, pul ham yozilmaydi", async ({ page }) => {
  const s = await school(page); const [kid, other] = s.pupils;
  const charge = async () => (await must(page, 'GET', `/api/students/${kid.id}/money`))[0].charges[0];
  const before = (await charge()).lessons;
  await page.goto(`/oquvchilar/${kid.id}`);
  const more = page.getByRole('button', { name: `${s.group.name}: amallar` });
  await more.click();
  await page.getByRole('menuitem', { name: 'Muzlatish' }).click();
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('button', { name: 'Safar' }).click();
  await sheet.getByRole('button', { name: 'Muzlatish' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.getByText('gacha muzlatilgan')).toBeVisible();
  expect((await charge()).lessons).toBeLessThan(before);

  // "Hammasi keldi" muzlatilganga tegmaydi.
  await page.goto(`/davomat?guruh=${s.group.id}`);
  const all = page.getByRole('button', { name: 'Hammasi keldi' });
  await expect(page.getByText(other.name).first()).toBeVisible();
  await all.click();
  await expect.poll(async () => (await must(page, 'GET', `/api/groups/${s.group.id}/journal?from=${today()}&to=${today()}`)).marks.length).toBe(1);
  await fits(page);

  await page.goto(`/oquvchilar/${kid.id}`);
  await more.click();
  await page.getByRole('menuitem', { name: 'Bugundan qaytdi' }).click();
  await expect(page.getByText('gacha muzlatilgan')).toBeHidden();
  expect((await charge()).lessons).toBe(before);
});

test("aka-ukasi ham o'qisa, chegirma eslatiladi", async ({ page }) => {
  const s = await school(page); const [kid, other] = s.pupils;
  await must(page, 'POST', '/api/students', { name: `Ukasi ${s.t}`, phone: '', parent_name: '', parent_phone: kid.parent_phone, group_id: s.group.id, trial: false });
  await page.goto(`/oquvchilar/${other.id}`);
  await expect(page.getByRole('heading', { name: other.name })).toBeVisible();
  await expect(page.getByText('Shu oiladan')).toHaveCount(0);
  await page.goto(`/oquvchilar/${kid.id}`);
  const offer = page.getByText(`Shu oiladan Ukasi ${s.t} ham o'qiydi`);
  await expect(offer).toBeVisible(); await fits(page);
  await offer.getByRole('button', { name: 'Chegirma berish' }).click();
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('button', { name: 'Chegirma berish' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.getByText(/Chegirma 10%/)).toBeVisible();
  await expect(offer).toHaveCount(0);
});
