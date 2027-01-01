import { call, expect, firstSignIn, fits, must, person, PASSWORD, school, signIn, test, today } from './umumiy';

test('ota-ona va o\'quvchi kabineti', async ({ page, browser }) => {
  test.setTimeout(90_000);
  const s = await school(page); const [kid, other] = s.pupils; const g = `/api/groups/${s.group.id}`;
  // Ikkinchi farzand, guruhsiz
  await must(page, 'POST', '/api/students', { name: `Ukasi ${s.t}`, phone: '', parent_name: 'Gulnora opa', parent_phone: kid.parent_phone, group_id: null, trial: false });
  const enroll = (await must(page, 'GET', `/api/students/${kid.id}`)).enrolls[0].id;
  await must(page, 'PUT', `${g}/marks`, { day: today(), items: [{ enroll_id: enroll, came: 'kechikdi', reason: '' }] });
  await must(page, 'PUT', `${g}/grades`, { day: today(), enroll_id: enroll, grade: 5, remark: 'Juda faol' });
  await must(page, 'PUT', `${g}/homework`, { day: today(), text: 'Unit 7, 3-mashq' });

  const give = async (whom: string) => {
    await page.goto(`/oquvchilar/${kid.id}`);
    await page.getByRole('button', { name: 'Kabinetga kirish' }).click();
    const box = page.getByRole('dialog');
    await box.getByText(whom, { exact: true }).click();
    await box.getByRole('button', { name: 'Parol berish' }).click();
    const text = await box.locator('.note').innerText();
    return text.match(/Parol:\s*(\S+)/)![1];
  };

  const parent = await person(browser, 360, true); const p = parent.page;
  await firstSignIn(p, kid.parent_phone, await give('Ota-onasiga'));
  await expect(p.getByRole('heading', { name: 'Farzandim' })).toBeVisible();
  await expect(p.getByText('Kechikib keldi', { exact: true })).toBeVisible();
  await expect(p.getByText('Keyingi dars: ertaga, 00:00')).toBeVisible();
  await expect(p.getByText('Unit 7, 3-mashq')).toBeVisible();
  // To'lov faqat ota-onaga ko'rinadi
  await expect(p.getByText(/^\d\d\.\d\d\.\d{4} gacha: [\d\s]+ so'm$/)).toBeVisible();
  await fits(p);
  await p.getByRole('link', { name: 'Davomat', exact: true }).click();
  await expect(p.getByText('Kechikib keldi', { exact: true })).toBeVisible();
  await expect(p.getByText('Shu oy 1 ta darsdan 1 tasiga kelgan')).toBeVisible();
  await fits(p);
  await p.getByRole('link', { name: 'Baholar' }).click();
  await expect(p.getByText('Juda faol')).toBeVisible();
  await expect(p.getByRole('img', { name: 'Baho 5' })).toBeVisible();
  await fits(p);
  // Farzandni almashtirish hamma sahifada saqlanadi
  await p.getByRole('button', { name: `Ukasi ${s.t}` }).click();
  await expect(p.getByText("Hali baho yo'q", { exact: true })).toBeVisible();
  await p.reload();
  await expect(p.getByRole('button', { name: `Ukasi ${s.t}` })).toHaveAttribute('aria-pressed', 'true');
  // Begona farzand va xodimlar bo'limi yopiq
  expect((await call(p, 'GET', `/api/family/${other.id}`)).status).toBe(404);
  expect((await call(p, 'GET', '/api/students')).status).toBe(403);
  await p.goto('/oquvchilar'); await expect(p).toHaveURL(/\/$/);

  const pupil = await person(browser);
  await firstSignIn(pupil.page, kid.phone, await give("O'quvchining o'ziga"));
  await expect(pupil.page.getByRole('heading', { name: 'Salom, Madina!' })).toBeVisible();
  await expect(pupil.page.getByText("so'm")).toHaveCount(0);
  expect((await call(pupil.page, 'GET', `/api/family/${kid.id}`)).data.money).toEqual([]);
  await pupil.page.getByRole('link', { name: 'Baholar' }).click();
  await expect(pupil.page.getByRole('img', { name: 'Baho 5' })).toBeVisible();
  await expect(pupil.page.getByText('Juda faol')).toHaveCount(0);
  await pupil.done();

  // Yangi parol berilsa, eskisi ishlamaydi va kirgan joyidan chiqadi
  await give('Ota-onasiga');
  await p.goto('/');
  await signIn(p, kid.parent_phone, PASSWORD);
  await expect(p.getByRole('alert')).toBeVisible();
  await parent.done();
});

test('xodim o\'z farzandini ham ko\'radi', async ({ page, browser }) => {
  const s = await school(page);
  await must(page, 'POST', '/api/students', { name: `Farzand ${s.t}`, phone: '', parent_name: '', parent_phone: s.teacher.phone, group_id: null, trial: false });
  const { page: t, done } = await person(browser, 1280);
  await firstSignIn(t, s.teacher.phone);
  await t.getByRole('link', { name: 'Farzandlarim' }).click();
  await expect(t.getByRole('heading', { name: 'Farzandlarim' })).toBeVisible();
  await expect(t.getByText(`Farzand ${s.t}`).first()).toBeVisible();
  await done();
});

test("o'quvchining yaqinini qo'shish va olib tashlash", async ({ page, browser }) => {
  const s = await school(page); const [kid] = s.pupils; const phone = `88${s.t}9`;
  await page.setViewportSize({ width: 390, height: 844 }); await page.goto(`/oquvchilar/${kid.id}`);
  await page.getByRole('button', { name: "Yaqinini qo'shish" }).click(); const box = page.getByRole('dialog');
  await box.getByText('Buvisi', { exact: true }).click(); await box.getByLabel('Telefon raqami').fill(phone); await fits(page);
  await box.getByRole('button', { name: "Qo'shish", exact: true }).click(); await expect(box).toHaveCount(0);
  // Kabinet paroli buvisiga ham beriladi, u ota-ona ko'radigan hamma narsani ko'radi
  await page.getByRole('button', { name: 'Kabinetga kirish' }).click();
  await box.getByLabel('Kimga').click(); await page.getByRole('option', { name: 'Buvisi' }).click();
  await box.getByRole('button', { name: 'Parol berish' }).click();
  const password = (await box.locator('.note').innerText()).match(/Parol:\s*(\S+)/)![1];
  const granny = await person(browser, 360, true); await firstSignIn(granny.page, phone, password);
  await expect(granny.page.getByRole('heading', { name: 'Farzandim' })).toBeVisible();
  // Olib tashlansa, ochiq turgan kabineti ham yopiladi
  await page.keyboard.press('Escape'); await page.getByRole('button', { name: 'Buvisi: olib tashlash' }).click();
  await expect(page.getByText('Buvisi', { exact: true })).toHaveCount(0);
  expect((await call(granny.page, 'GET', `/api/family/${kid.id}`)).status).not.toBe(200);
});
