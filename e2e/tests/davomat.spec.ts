import { expect, firstSignIn, fits, must, person, school, test, today } from './umumiy';

test('davomat, vazifa va baho', async ({ page }) => {
  const s = await school(page); const url = `/davomat?guruh=${s.group.id}`;
  const day = async () => must(page, 'GET', `/api/groups/${s.group.id}/journal?from=${today()}&to=${today()}`);
  await page.goto(url);
  await page.getByRole('button', { name: 'Bugun: hammasi keldi' }).click();
  await expect.poll(async () => (await day()).marks.filter((m: any) => m.came === 'keldi').length).toBe(2);
  await page.getByText('Vazifa va baho').click();
  await page.getByLabel(/Uyga vazifa/).fill('Unit 7');
  await page.getByText('Baho va izoh').click();
  await expect(page.getByText('Vazifa saqlandi')).toBeVisible();
  await page.locator('.grade-row').first().locator('.g5').click();
  await expect.poll(async () => (await day()).marks.some((m: any) => m.grade === 5)).toBe(true);
});

test("o'qituvchi telefonda", async ({ page, browser }) => {
  const s = await school(page); const { page: t, done } = await person(browser);
  await firstSignIn(t, s.teacher.phone);
  await t.getByRole('link', { name: 'Davomat', exact: true }).click();
  await t.getByRole('button', { name: new RegExp(`${s.pupils[0].name}.*Kelmadi`) }).click();
  await expect.poll(async () => (await must(page, 'GET', `/api/groups/${s.group.id}/journal?from=${today()}&to=${today()}`)).marks.map((m: any) => m.came)).toEqual(['kelmadi']);
  await fits(t);
  await done();
});
