import { expect, test } from './umumiy';

test('kursni saytdan yashirish', async ({ page }) => {
  const name = `Sayt kursi ${Date.now()}`;
  await page.goto('/sozlamalar');
  await page.getByRole('tab', { name: 'Kurs' }).click();
  await page.getByRole('tabpanel', { name: 'Kurslar' }).getByRole('button', { name: "Qo'shish" }).click();
  const form = page.getByRole('dialog');
  await form.getByRole('textbox', { name: 'Nomi' }).fill(name);
  const seen = form.getByRole('switch', { name: "hopeschool.uz saytida ko'rinsin" });
  await expect(seen).toBeChecked();
  await seen.uncheck({ force: true });
  await form.getByRole('button', { name: 'Saqlash' }).click();
  await expect(form).toBeHidden();
  const row = page.locator('.rows > *', { hasText: name });
  await expect(row).toContainText("saytda yo'q");
  await row.getByRole('button', { name: `${name}: arxivga solish` }).click();
  await expect(row).toBeHidden();
});
