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
  await expect(page.getByText('Hali saqlanmagan')).toBeVisible();
  await page.getByRole('button', { name: 'Saqlash', exact: true }).click();
  await expect(page.getByText('Ota-onalarga hali yuborilmagan')).toBeVisible();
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

test("o'qituvchi lavhani saqlaydi, administrator tuzatib yuboradi", async ({ page, browser }) => {
  test.setTimeout(90_000);
  const s = await school(page); const { page: t, done } = await person(browser); const id = 710_000_000 + Number(s.t);
  await write(id, { contact: { phone_number: `998${s.pupils[0].parent_phone}`, user_id: id } });
  await firstSignIn(t, s.teacher.phone);
  await t.goto(`/davomat?guruh=${s.group.id}&qism=lavha`);
  const photo = await t.evaluate(() => { const c = document.createElement('canvas'); c.width = 640; c.height = 360; c.getContext('2d')!.fillRect(0, 0, 640, 360); return c.toDataURL('image/jpeg').split(',')[1]; });
  await t.locator('input[type=file]').setInputFiles([{ name: 'a.jpg', mimeType: 'image/jpeg', buffer: Buffer.from(photo, 'base64') }]);
  await expect(t.locator('.shot')).toHaveCount(1);
  await t.getByLabel('Izoh').fill('Tajriba qildik');
  await expect(t.getByRole('button', { name: 'Ota-onalarga yuborish' })).toHaveCount(0);
  await t.getByRole('button', { name: 'Saqlash', exact: true }).click();
  await expect(t.getByText("Saqlandi. Administrator ko'rib chiqib")).toBeVisible();
  await fits(t);

  await page.goto('/');
  await page.getByRole('link', { name: new RegExp(`${s.group.name}.*1 ta`) }).last().click();
  await expect(page).toHaveURL(new RegExp(`qism=lavha&kun=${today()}`));
  await page.getByRole('button', { name: '1-rasmni kattalashtirish' }).click({ timeout: 60_000 });
  await expect.poll(() => page.getByRole('dialog').getByRole('img', { name: '1-rasm' }).evaluate((x: HTMLImageElement) => x.naturalWidth)).toBeGreaterThan(300);
  await page.keyboard.press('Escape');
  await page.getByLabel('Izoh').fill('Bugun tajriba qildik');
  await page.getByRole('button', { name: 'Ota-onalarga yuborish' }).click();
  await page.getByRole('button', { name: '1 kishiga yuborish' }).click();
  await expect(page.getByText('Yuborilgan', { exact: true })).toBeVisible();
  await t.reload();
  await expect(t.getByText('Yuborilgan', { exact: true })).toBeVisible();
  await expect(t.getByText('Bugun tajriba qildik')).toBeVisible();

  // Ishonchli o'qituvchiga ruxsat uning o'ziga beriladi
  await page.goto('/xodimlar');
  await page.getByRole('button', { name: `${s.teacher.name}: tahrirlash` }).click();
  await page.getByRole('switch', { name: "Lavhalarni ota-onalarga o'zi yuboradi" }).click();
  await page.getByRole('button', { name: 'Saqlash', exact: true }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await t.reload();
  await expect(t.getByText('Ota-onalarga faqat')).toBeVisible();
  await done();
});

test("o'qituvchi guruhining baho tizimini o'zi almashtiradi", async ({ page, browser }) => {
  const s = await school(page); const { page: t, done } = await person(browser);
  const kid = await must(page, 'GET', `/api/students/${s.pupils[0].id}`);
  await must(page, 'PUT', `/api/groups/${s.group.id}/grades`, { day: today(), enroll_id: kid.enrolls[0].id, grade: 4, remark: '' });
  const other = await must(page, 'GET', `/api/students/${s.pupils[1].id}`);
  await must(page, 'PUT', `/api/groups/${s.group.id}/grades`, { day: today(), enroll_id: other.enrolls[0].id, grade: 3, remark: '' });
  await firstSignIn(t, s.teacher.phone);
  await t.goto(`/davomat?guruh=${s.group.id}&qism=baho`);
  await expect(t.locator('.choice.g4[aria-pressed=true]')).toHaveCount(1);
  await t.getByRole('button', { name: 'Baho tizimi: 5 ballik' }).click();
  await t.getByRole('dialog').getByText('100 ballik', { exact: true }).click();
  await t.getByRole('dialog').getByRole('button', { name: 'Saqlash' }).click();
  await expect(t.getByRole('dialog')).toHaveCount(0);
  // Eskisi o'z tizimida turadi, yangisi uning o'rniga yoziladi
  await expect(t.getByRole('img', { name: 'Baho 4', exact: true })).toBeVisible();
  await fits(t);
  await t.getByRole('button', { name: `${s.pupils[1].name}: eski bahoni olib tashlash` }).click();
  await expect(t.getByRole('img', { name: 'Baho 3', exact: true })).toHaveCount(0);
  const field = t.getByLabel(`${s.pupils[0].name}: baho, 100 balldan`);
  await field.fill('87'); await field.press('Enter');
  await expect(t.getByRole('img', { name: 'Baho 4', exact: true })).toHaveCount(0);
  await expect.poll(async () => (await must(page, 'GET', `/api/groups/${s.group.id}/journal?from=${today()}&to=${today()}`)).marks.filter((m: any) => m.grade != null).map((m: any) => [m.grade, m.out_of])).toEqual([[87, 100]]);
  await t.reload();
  await expect(field).toHaveValue('87');
  await fits(t);
  if (process.env.RASM) await t.screenshot({ path: `${process.env.RASM}/baho-telefon.png` });
  await page.goto(`/davomat?guruh=${s.group.id}&qism=baho`);
  await expect(page.getByLabel(`${s.pupils[0].name}: baho, 100 balldan`)).toHaveValue('87');
  if (process.env.RASM) await page.screenshot({ path: `${process.env.RASM}/baho-keng.png` });
  await done();
});
