import { write } from './bot';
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

test('lavhalar: avval saqlanadi, tasdiqlansa ota-onalarga boradi', async ({ page }) => {
  test.setTimeout(90_000);
  const s = await school(page); const phone = `998${s.pupils[0].parent_phone}`; const id = 700_000_000 + Number(s.t);
  // Bitta ota-ona botga ulangan
  await write(id, { contact: { phone_number: phone, user_id: id } });

  await page.goto(`/davomat?guruh=${s.group.id}&qism=lavha`);
  const input = page.locator('input[type=file]');
  const [photo, film] = await page.evaluate(async () => {
    const c = document.createElement('canvas'); c.width = 640; c.height = 360; const x = c.getContext('2d')!; x.fillStyle = '#2a6'; x.fillRect(0, 0, 640, 360);
    const jpg = c.toDataURL('image/jpeg').split(',')[1];
    // 2,5 MB: uch bo'lakda ketadi. Boshi MP4'niki, brauzer uni ocholmaydi: muqovasiz ham o'tishi kerak.
    const b = new Uint8Array(2_500_000).fill(65); b.set([0, 0, 0, 24, 102, 116, 121, 112]); let t = ''; for (let i = 0; i < b.length; i += 9000) t += String.fromCharCode(...b.subarray(i, i + 9000));
    return [jpg, btoa(t)];
  });
  await input.setInputFiles([{ name: 'a.jpg', mimeType: 'image/jpeg', buffer: Buffer.from(photo, 'base64') }, { name: 'b.mp4', mimeType: 'video/mp4', buffer: Buffer.from(film, 'base64') }]);
  await expect(page.locator('.shot')).toHaveCount(2);
  await page.getByLabel('Izoh').fill('Bugun rasm chizdik');
  const send = page.getByRole('button', { name: 'Ota-onalarga yuborish' });
  await expect(send).toBeEnabled({ timeout: 60_000 });
  await fits(page);
  await send.click();
  await expect(page.getByRole('dialog').getByText('Bugun rasm chizdik')).toBeVisible();
  await page.getByRole('button', { name: '1 kishiga yuborish' }).click();
  await expect(page.getByText('Yuborilgan', { exact: true })).toBeVisible();
  await expect(send).toHaveCount(0);
  await expect.poll(async () => (await must(page, 'GET', '/api/letters')).rows.find((r: any) => r.title.includes(s.group.name))?.sent, { timeout: 30_000 }).toBe(1);
});

test('50 MB dan katta video olinmaydi', async ({ page }) => {
  const s = await school(page);
  await page.goto(`/davomat?guruh=${s.group.id}&qism=lavha`);
  await page.getByRole('button', { name: "Rasm yoki video qo'shish" }).waitFor();
  await page.evaluate(() => {
    const f = new File([new Uint8Array(50_000_001)], 'katta.mp4', { type: 'video/mp4' }); const d = new DataTransfer(); d.items.add(f);
    const i = document.querySelector<HTMLInputElement>('input[type=file]')!; i.files = d.files; i.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await expect(page.getByText('Video 50 MB dan katta')).toBeVisible();
  await expect(page.locator('.shot')).toHaveCount(0);
});
