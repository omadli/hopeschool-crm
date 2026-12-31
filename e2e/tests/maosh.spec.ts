import { expect, firstSignIn, fits, must, person, school, test, today } from './umumiy';

test('stavka qo\'yiladi, maosh beriladi, oy yopiladi, o\'qituvchi o\'zinikini ko\'radi', async ({ page, browser }) => {
  const s = await school(page); const kid = await must(page, 'GET', `/api/students/${s.pupils[0].id}`);
  await must(page, 'PUT', `/api/groups/${s.group.id}/marks`, { day: today(), items: [{ enroll_id: kid.enrolls[0].id, came: 'keldi', reason: '' }] });
  await page.goto('/maosh');
  const line = page.locator(`[data-wage="${s.teacherId}"]`);
  await expect(line).toContainText("Stavkasi belgilanmagan");
  await line.click();
  await page.getByRole('button', { name: 'Stavka' }).click();
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('button', { name: 'Har dars uchun' }).click();
  await sheet.getByLabel('Bitta dars uchun').fill('50000');
  await sheet.getByRole('button', { name: 'Saqlash' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.getByText('1 ta dars').first()).toBeVisible();

  await page.getByRole('button', { name: 'Maosh berish' }).click();
  await expect(sheet.getByLabel('Summa')).toHaveValue("50 000 so'm");
  await sheet.getByLabel('Summa').fill('20000');
  const place = (await must(page, 'GET', '/api/branches')).find((b: any) => b.id === s.branch).name;
  await sheet.getByRole('button', { name: `Kassadan, ${place}` }).click();
  await sheet.getByRole('button', { name: 'Saqlash' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.locator('.kpi').filter({ hasText: 'Qoldi' })).toContainText('30 000');
  await fits(page);
  // Berilgan maosh kirim-chiqimda, kimga va qaysi oy uchunligi bilan.
  await page.goto(`/moliya?filial=${s.branch}`);
  await expect(page.locator('[data-expense]')).toContainText(`Maosh: ${s.teacher.name}`);

  // O'tgan oy: hisob nol, mukofot bilan yopiladi va qayta ochiladi.
  const last = new Date(`${today().slice(0, 7)}-01T00:00Z`); last.setUTCMonth(last.getUTCMonth() - 1);
  await page.goto(`/maosh/${s.teacherId}?oy=${last.toISOString().slice(0, 7)}`);
  await page.getByRole('button', { name: 'Oyni yopish' }).click();
  await sheet.getByRole('button', { name: "Qo'shish" }).click();
  await sheet.getByLabel('Summa').fill('100000');
  await sheet.getByLabel('Sababi').fill('Mukofot');
  await sheet.getByRole('button', { name: 'Oyni yopish' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.getByText('Oy yopilgan')).toBeVisible();
  await expect(page.locator('.kpi').first()).toContainText('100 000');
  await page.getByRole('button', { name: 'Oyni qayta ochish' }).click();
  await sheet.getByRole('button', { name: 'Qayta ochish' }).click();
  await expect(page.getByText('Oy yopilmagan')).toBeVisible();

  // Hammasini birdan yopish. Shu oy kelgan o'qituvchi o'tgan oy ro'yxatida turmaydi, boshqa testlarning xodimlari esa tegilmasin:
  // ro'yxatga faqat shu o'qituvchining haqiqiy hisobi qo'yiladi.
  await page.route(/\/api\/wages\?/, async (r) => {
    const { id, name, branch_id, months } = await (await page.request.get(`/api/wages/${s.teacherId}?month=${last.toISOString().slice(0, 10)}`)).json();
    await r.fulfill({ json: [{ id, name, branch_id, now: months[0] }] });
  });
  await page.goto(`/maosh?oy=${last.toISOString().slice(0, 7)}`);
  await page.getByRole('button', { name: 'Oyni yopish' }).click();
  await expect(sheet).toContainText(s.teacher.name);
  await sheet.getByRole('button', { name: 'Hammasini yopish' }).click();
  await expect(sheet).toBeHidden();
  await expect(page.locator(`[data-wage="${s.teacherId}"]`).getByLabel('Oy yopilgan')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Oyni yopish' })).toHaveCount(0);

  const t = await person(browser);
  await firstSignIn(t.page, s.teacher.phone);
  await t.page.goto('/maosh');
  await expect(t.page.getByRole('heading', { name: 'Maoshim' })).toBeVisible();
  await expect(t.page.locator('.kpi').filter({ hasText: 'Berildi' })).toContainText('20 000');
  await expect(t.page.getByRole('button', { name: /Maosh berish|Stavka|bekor qilish/ })).toHaveCount(0);
  await fits(t.page);
  await t.done();
});
