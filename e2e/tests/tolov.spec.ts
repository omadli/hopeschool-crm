import { expect, fits, must, school, test, today } from './umumiy';

test("to'lov olinadi, bekor qilinadi, qarzdor ro'yxatda turadi", async ({ page }) => {
  const s = await school(page); const [kid] = s.pupils;
  await page.goto(`/oquvchilar/${kid.id}`);
  const box = page.locator(`[data-money="${s.group.id}"]`);
  await expect(box).toContainText('gacha');
  await box.getByRole('button', { name: "To'lov" }).click();
  const sheet = page.getByRole('dialog');
  // Summa o'zi chiqadi: qancha qolgan bo'lsa, shuncha.
  await expect(sheet.getByLabel('Summa')).not.toHaveValue('');
  await sheet.getByRole('button', { name: 'Karta' }).click();
  await sheet.getByRole('button', { name: 'Qabul qilish' }).click();
  await expect(sheet).toBeHidden();
  await expect(box).toContainText("To'langan");

  await page.goto(`/tolovlar?guruh=${s.group.id}&oy=${today().slice(0, 7)}`);
  const row = page.locator('[data-receipt]').filter({ hasText: kid.name });
  await expect(row).toContainText('Karta');
  await fits(page);
  await row.getByRole('button', { name: /bekor qilish/ }).click();
  await sheet.getByRole('button', { name: 'Bekor qilish' }).click();
  await expect(sheet.getByRole('alert')).toContainText('Sababini yozing');
  await sheet.getByLabel('Sababi').fill('Adashib yozildi');
  await sheet.getByRole('button', { name: 'Bekor qilish' }).click();
  await expect(row).toHaveCount(2);
  await expect(page.getByText("2 ta, jami 0 so'm")).toBeVisible();
});

test("daftardagi qarz qarzdorlar ro'yxatida, to'lansa yo'qoladi", async ({ page }) => {
  const s = await school(page); const name = `Qarzdor ${s.t}`;
  await must(page, 'POST', '/api/students/import', { dry: false, rows: [{ name, phone: `97${s.t}3`, parent_name: '', parent_phone: '', group: s.group.name, debt: 150_000 }] });
  await page.goto(`/qarzdorlar?guruh=${s.group.id}`);
  const row = page.locator('.risk').filter({ hasText: name });
  await expect(row).toContainText('150 000');
  await fits(page);
  await row.getByRole('button', { name: "To'lov" }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Qabul qilish' }).click();
  await expect(page.getByText("Muddati o'tgan qarz yo'q").first()).toBeVisible();
});
