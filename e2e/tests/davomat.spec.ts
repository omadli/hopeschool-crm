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

test("baho va izoh ketma-ket yozilsa ham yo'qolmaydi", async ({ page }) => {
  const s = await school(page);
  await page.goto(`/davomat?guruh=${s.group.id}&qism=baho`);
  await page.locator('.grade-row').first().waitFor();
  // Ekran yangilanib ulgurmasidan ikkalasi bir zumda
  await page.evaluate(() => {
    document.querySelector<HTMLElement>('.grade-row .g4')!.click();
    const t = document.querySelector<HTMLInputElement>('.grade-note input')!; t.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(t, 'Tez yozildi');
    t.dispatchEvent(new Event('input', { bubbles: true })); t.blur();
  });
  const marks = async () => (await must(page, 'GET', `/api/groups/${s.group.id}/journal?from=${today()}&to=${today()}`)).marks.map((m: any) => [m.grade, m.remark]);
  await expect.poll(marks).toEqual([[4, 'Tez yozildi']]);
});

test('vazifa rasmi kichrayadi va ota-onaga ko\'rinadi', async ({ page, browser }) => {
  const s = await school(page);
  await page.goto(`/davomat?guruh=${s.group.id}&qism=baho`);
  // Shovqinli 3000x2250 surat, siqilmasa bir necha MB
  const data = await page.evaluate(() => {
    const c = document.createElement('canvas'); c.width = 3000; c.height = 2250; const x = c.getContext('2d')!; const d = x.createImageData(3000, 2250);
    for (let i = 0; i < d.data.length; i += 4) { d.data[i] = d.data[i + 1] = d.data[i + 2] = 150 + Math.random() * 90; d.data[i + 3] = 255; }
    x.putImageData(d, 0, 0); return c.toDataURL('image/jpeg', 0.9).split(',')[1];
  });
  const input = page.locator('input[type=file][multiple]'); const buffer = Buffer.from(data, 'base64');
  expect(buffer.length).toBeGreaterThan(1_500_000);
  await input.setInputFiles({ name: 'daftar.jpg', mimeType: 'image/jpeg', buffer });
  await expect(page.locator('.photo img')).toHaveCount(1);
  const src = await page.locator('.photo img').getAttribute('src');
  expect(await page.evaluate(async (u) => (await (await fetch(u!)).blob()).size, src)).toBeLessThan(900_000);
  await input.setInputFiles({ name: 'x.jpg', mimeType: 'image/jpeg', buffer: Buffer.from('rasm emas') });
  await expect(page.getByText('Bu fayl rasm emas yoki ochilmadi')).toBeVisible();

  const c = await must(page, 'POST', `/api/students/${s.pupils[0].id}/cabinet`, { parent: true });
  const { page: p, done } = await person(browser);
  await firstSignIn(p, c.phone, c.password);
  await expect.poll(() => p.locator('.photo img').evaluateAll((x) => x.map((i) => (i as HTMLImageElement).naturalWidth > 0))).toEqual([true]);
  await done();
});
