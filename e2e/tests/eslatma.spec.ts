import { expect, test, unique } from './umumiy';

test('eslatma qo\'yiladi, bajariladi', async ({ page }) => {
  const text = `Ijara ${unique()}`; await page.goto('/eslatmalar');
  await page.getByRole('button', { name: 'Yangi eslatma' }).click();
  await page.getByLabel('Nimani eslatish kerak').fill(text);
  await page.getByRole('button', { name: 'Saqlash' }).click();
  await expect(page.getByText('Vaqtni tanlang')).toBeVisible();
  await page.getByLabel('Soat').fill('23'); await page.getByLabel('Daqiqa').fill('55');
  await page.getByRole('button', { name: 'Saqlash' }).click();
  const row = page.locator('[data-todo]').filter({ hasText: text });
  await expect(row).toContainText('Bugun, 23:55');
  await row.getByRole('button', { name: 'Bajarildi' }).click();
  await expect(row.getByRole('button', { name: 'Bajarildi' })).toBeDisabled();
});
