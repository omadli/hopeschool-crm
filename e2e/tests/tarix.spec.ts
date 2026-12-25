import { expect, test } from './umumiy';

test('kirishlar alohida tabda, filtri va qurilma maʼlumoti bilan', async ({ page }) => {
  await page.goto('/tarix');
  await expect(page.getByRole('tab', { name: 'Amallar tarixi' })).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('tab', { name: 'Kirishlar' }).click();
  const box = page.getByRole('tabpanel', { name: 'Kirishlar' });
  await expect(box.getByText(/Mozilla\/5\.0/).first()).toBeVisible();
  await box.getByRole('combobox', { name: "Kirish yo'li" }).click();
  await page.getByRole('option', { name: 'Parol bilan' }).click();
  await expect(page).toHaveURL(/yoli=password/);
  await expect(box.getByText(/Parol bilan, /).first()).toBeVisible();
  await expect(box.getByText(/Telegram orqali, /)).toHaveCount(0);
  // Filtr boshqa tabga o'tib ketmaydi.
  await page.getByRole('tab', { name: 'Amallar tarixi' }).click();
  await expect(page).not.toHaveURL(/yoli/);
});
