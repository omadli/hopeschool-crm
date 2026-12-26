import { expect, firstSignIn, fits, must, person, school, test, today, unique } from './umumiy';

test('kassa sanab yopiladi, farqning sababi yoziladi', async ({ page }) => {
  const s = await school(page);
  const cash = (await must(page, 'GET', '/api/lists')).find((x: any) => x.key === 'cash').id;
  const pay = (amount: number, key: string) => must(page, 'POST', '/api/receipts', { student_id: s.pupils[0].id, group_id: s.group.id, amount, method_id: cash, day: today(), note: '', key: `kassa-${s.t}-${key}`, back: false });
  await pay(300_000, 'bir');
  await page.goto(`/kassa?filial=${s.branch}`);
  const till = page.locator(`[data-till="${s.branch}"]`);
  await expect(till).toContainText("300 000 so'm");
  await till.getByRole('button', { name: 'Kassani yopish' }).click();
  const sheet = page.getByRole('dialog');
  const shut = sheet.getByRole('button', { name: 'Kassani yopish' });
  await sheet.getByLabel('Sanaganingizda necha pul chiqdi?').fill('290000');
  await expect(sheet).toContainText("Kam chiqdi: 10 000 so'm");
  await sheet.getByLabel('Rahbarga topshirildi').fill('200000');
  await expect(sheet).toContainText("Kassada qoladi: 90 000 so'm");
  await shut.click();
  await expect(sheet.getByRole('alert').filter({ hasText: 'Farq sababini yozing' })).toBeVisible();
  await sheet.getByLabel('Farq sababi').fill('Qaytimda adashildi');
  await shut.click();
  await expect(sheet).toBeHidden();
  await expect(till).toContainText('Bugun yopilgan');
  await expect(till).toContainText("90 000 so'm");
  await expect(page.getByText('Farq −10 000')).toBeVisible();
  await expect(page.getByText('Qaytimda adashildi')).toBeVisible();
  await fits(page);
});

test.describe('shu orada', () => {
  test.use({ rad: true });
  test("sanayotganda to'lov yozilsa, eski summa bilan yopilmaydi", async ({ page }) => {
    const s = await school(page);
    await page.goto(`/kassa?filial=${s.branch}`);
    await page.locator(`[data-till="${s.branch}"]`).getByRole('button', { name: 'Kassani yopish' }).click();
    const sheet = page.getByRole('dialog');
    await sheet.getByLabel('Sanaganingizda necha pul chiqdi?').fill('0');
    const cash = (await must(page, 'GET', '/api/lists')).find((x: any) => x.key === 'cash').id;
    await must(page, 'POST', '/api/receipts', { student_id: s.pupils[0].id, group_id: s.group.id, amount: 50_000, method_id: cash, day: today(), note: '', key: `kassa-${s.t}-uch`, back: false });
    await sheet.getByRole('button', { name: 'Kassani yopish' }).click();
    await expect(sheet).toContainText("Shu orada kassa o'zgardi");
    await expect(sheet).toContainText("50 000 so'm"); // yangisi ko'rinadi
    await expect(sheet).toContainText('Kam chiqdi');
  });
});

test("Qabul xodimi kassadan xarajat yozadi, foydani ko'rmaydi", async ({ page, browser }) => {
  const s = await school(page); const phone = `90${unique()}5`;
  const role = (await must(page, 'GET', '/api/roles')).find((r: any) => r.name === 'Qabul xodimi').id;
  await must(page, 'POST', '/api/staff', { name: `Qabul ${s.t}`, phone, role_id: role, branch_id: s.branch, password: 'vaqtincha-1' });
  const desk = await person(browser);
  await firstSignIn(desk.page, phone);
  await desk.page.goto('/kassa');
  await desk.page.getByRole('button', { name: 'Xarajat yozish' }).click();
  const sheet = desk.page.getByRole('dialog');
  await sheet.getByLabel('Summa').fill('35000');
  await sheet.getByRole('button', { name: 'Kommunal' }).click();
  await expect(sheet.getByText('Karta yoki hisobdan')).toHaveCount(0);
  await sheet.getByLabel('Izoh').fill('Suv puli');
  await sheet.getByRole('button', { name: 'Saqlash' }).click();
  await expect(sheet).toBeHidden();
  await expect(desk.page.getByText('Suv puli')).toBeVisible();
  await expect(desk.page.locator(`[data-till="${s.branch}"]`)).toContainText('Kassadan xarajat−35 000');
  await expect(desk.page.getByText('Foyda')).toHaveCount(0);
  await fits(desk.page);
  await desk.done();
});
