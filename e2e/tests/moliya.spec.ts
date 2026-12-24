import { expect, fits, must, school, test } from './umumiy';

test('kassadan xarajat yoziladi, kassa kamayadi, bekor qilinsa qaytadi', async ({ page }) => {
  const s = await school(page); const place = (await must(page, 'GET', '/api/branches')).find((b: any) => b.id === s.branch).name;
  const till = async () => (await must(page, 'GET', '/api/tills')).find((t: any) => t.branch_id === s.branch).must;
  await page.goto(`/moliya?filial=${s.branch}`);
  await page.getByRole('button', { name: 'Xarajat yozish' }).click();
  const sheet = page.getByRole('dialog');
  // Maosh alohida yoziladi, bu yerda taklif qilinmaydi.
  await expect(sheet.getByRole('button', { name: 'Ijara' })).toBeVisible();
  await expect(sheet.getByRole('button', { name: 'Maosh' })).toHaveCount(0);
  await sheet.getByLabel('Summa').fill('45000');
  await sheet.getByRole('button', { name: 'Kommunal' }).click();
  await sheet.getByRole('button', { name: `Kassadan, ${place}` }).click();
  await sheet.getByLabel('Izoh').fill('Suv puli');
  await sheet.getByRole('button', { name: 'Saqlash' }).click();
  await expect(sheet).toBeHidden();
  const row = page.locator('[data-expense]').filter({ hasText: 'Suv puli' });
  await expect(row).toContainText('45 000');
  await expect(row).toContainText('Kassadan');
  await expect(page.getByText('Zarar')).toBeVisible();
  expect(await till()).toBe(-45_000);
  await fits(page);
  await page.goto(`/kassa?filial=${s.branch}`);
  const box = page.locator(`[data-till="${s.branch}"]`);
  await expect(box).toContainText('Kassadan xarajat−45 000');
  await expect(box).toContainText("−45 000 so'm");
  await page.goto(`/moliya?filial=${s.branch}`);

  await row.getByRole('button', { name: /bekor qilish/ }).click();
  await sheet.getByLabel('Sababi').fill('Adashildi');
  await sheet.getByRole('button', { name: 'Bekor qilish' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.locator('[data-expense]')).toHaveCount(2);
  await expect(page.getByText('bekor qilingan')).toBeVisible();
  expect(await till()).toBe(0);
});
