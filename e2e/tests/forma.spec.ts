import { expect, fits, must, person, test, unique } from './umumiy';

test("forma: shablondan tuziladi, begona odam to'ldiradi, ariza Lidlarga tushadi", async ({ page, browser }) => {
  const t = unique(); const title = `Sinov darsi ${t}`; const name = `Lola ${t}`;
  await page.goto('/formalar'); await page.getByRole('button', { name: 'Forma yaratish' }).click(); await page.getByRole('dialog').getByRole('button', { name: /^Sinov darsi/ }).click();
  await page.getByLabel('Sarlavha').fill(title);
  // Savol qo'shish, shart qo'yish
  await page.getByRole('button', { name: "Savol qo'shish" }).click(); await page.getByRole('button', { name: 'Uzun matn' }).click();
  await page.getByLabel('Savol', { exact: true }).fill('Nega kechqurun'); await page.getByRole('button', { name: "Qo'shimcha sozlash" }).click();
  // Klaviaturadan: ochilish animatsiyasida surilayotgan tugmaga sichqoncha tegmay qolishi mumkin
  await page.getByRole('switch', { name: "Faqat shart bajarilsa ko'rinsin" }).press('Space'); await page.getByRole('combobox', { name: 'Shu javob berilsa' }).click(); await page.getByRole('option', { name: 'Kechqurun' }).click(); await page.keyboard.press('Escape');
  // Jonli namunada shart ishlaydi
  const look = page.locator('.look'); await expect(look.getByText('Nega kechqurun')).toHaveCount(0); await look.getByRole('radio', { name: 'Kechqurun' }).click(); await expect(look.getByText('Nega kechqurun')).toBeVisible();
  await page.getByRole('button', { name: 'Saqlash' }).click();
  const share = page.getByRole('dialog', { name: title }); await share.getByRole('combobox', { name: "Qayerga qo'yasiz" }).click(); await page.getByRole('option', { name: 'Instagram' }).click(); await share.getByLabel('Reklama nomi').fill('qish');
  const url = await share.getByLabel('Havola', { exact: true }).last().inputValue(); expect(url).toContain(`/f/sinov-darsi-${t}?manba=`);
  await share.getByText('QR kod').click(); await expect(share.getByAltText('Forma QR kodi')).toBeVisible();

  // Kirmagan odam, telefonda
  const one = await person(browser); const p = one.page; await p.goto(url); await expect(p.getByRole('heading', { name: title })).toBeVisible(); await fits(p);
  await p.getByRole('button', { name: 'Yozilish' }).click(); await expect(p.getByText("To'ldiring").first()).toBeVisible();
  await p.getByLabel('Ism-familiya').fill(name); await p.getByLabel('Telefon raqamingiz').fill(`88${t}3`); await p.getByRole('radio', { name: 'Kechqurun' }).click(); await p.getByLabel('Nega kechqurun').fill('Maktabdan keyin'); await fits(p);
  await p.getByRole('button', { name: 'Yozilish' }).click(); await expect(p.getByText('Arizangiz qabul qilindi')).toBeVisible(); await one.done();

  await page.goto('/formalar'); const card = page.locator('.card', { hasText: title }); await expect(card.getByRole('link', { name: /^1\s*ariza$/ })).toBeVisible(); await card.getByRole('link').click();
  await page.getByText(name).first().click(); const lead = page.getByRole('dialog', { name }); await expect(lead.getByText('Maktabdan keyin')).toBeVisible(); await expect(lead.getByText('reklama: qish')).toBeVisible(); await expect(lead.getByText(`«${title}» formasidan ariza keldi`)).toBeVisible();
  // Javoblar tahlili va Excel
  await page.goto('/formalar'); await page.getByRole('button', { name: `${title}: boshqa amallar` }).click(); await page.getByRole('menuitem', { name: 'Javoblar' }).click();
  const told = page.getByRole('dialog', { name: title }); await expect(told.getByText('1 ta javob', { exact: true })).toBeVisible(); await expect(told.getByRole('progressbar', { name: 'Kechqurun' })).toHaveAttribute('aria-valuenow', '100');
  const file = page.waitForEvent('download'); await told.getByRole('button', { name: 'Excel' }).click(); expect((await file).suggestedFilename()).toContain(`${title} javoblari`);
  // O'chirilsa, ochiq sahifa yopiladi
  await page.goto('/formalar'); await page.getByRole('switch', { name: `${title}: yoqilgan` }).click({ force: true }); await expect(page.getByText("Forma o'chirildi")).toBeVisible();
  const two = await person(browser); await two.page.goto(url); await expect(two.page.getByText('Qabul yakunlandi')).toBeVisible(); await two.done();
});

test("forma sahifalari yonga chiqmaydi, noto'g'ri havola tushunarli", async ({ page, browser }) => {
  const f = await person(browser, 360, true); await f.page.goto('/f/bunday-forma-yoq'); await expect(f.page.getByText("Havola eskirgan yoki noto'g'ri.")).toBeVisible(); await f.done();
  for (const width of [360, 768, 1440]) { await page.setViewportSize({ width, height: 800 }); for (const k of ['sinov', 'qabul', 'tadbir', 'fikr', 'bosh']) { await page.goto(`/formalar/yangi?shablon=${k}`); await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible(); await fits(page); } }
  expect((await must(page, 'GET', '/api/forms')).forms).toBeInstanceOf(Array);
});

test("ikki sahifali forma: orqaga qaytsa javob turadi, saqlanmagan formadan so'ramay chiqmaydi", async ({ page, browser }) => {
  const t = unique(); await page.goto('/formalar/yangi?shablon=qabul'); await page.getByLabel('Sarlavha').fill(`Qabul ${t}`);
  await page.getByRole('link', { name: 'Lidlar' }).click(); const ask = page.getByRole('dialog', { name: 'Forma saqlanmagan' }); await ask.getByRole('button', { name: 'Qolish' }).click(); await expect(page.getByLabel('Sarlavha')).toHaveValue(`Qabul ${t}`);
  await page.getByRole('button', { name: 'Saqlash' }).click(); await expect(page.getByRole('dialog', { name: `Qabul ${t}` })).toBeVisible();
  const one = await person(browser); const p = one.page; await p.goto(`/f/qabul-${t}`); await expect(p.getByText('1-sahifa, jami 2')).toBeVisible();
  await p.getByLabel('Ism-familiya').fill('Lola'); await p.getByLabel('Telefon raqamingiz').fill(`88${t}4`); await p.getByRole('button', { name: 'Davom etish' }).click();
  await expect(p.getByText("Qo'shimcha ma'lumot")).toBeVisible(); await p.getByLabel('Ota-onangiz ismi').fill('Nodira'); await p.getByRole('button', { name: 'Orqaga' }).click(); await expect(p.getByLabel('Ism-familiya')).toHaveValue('Lola');
  await p.getByRole('button', { name: 'Davom etish' }).click(); await expect(p.getByLabel('Ota-onangiz ismi')).toHaveValue('Nodira'); await fits(p); await p.getByRole('button', { name: 'Ariza yuborish' }).click(); await expect(p.getByText('Arizangiz qabul qilindi')).toBeVisible(); await one.done();
});

test('forma havolasi sayt manzili bilan beriladi, boshqa sahifalar saytga joylanmaydi', async ({ page }) => {
  const t = unique();
  await page.route('**/api/center', async (r) => { const got = await r.fetch(); await r.fulfill({ response: got, json: { ...(await got.json()), site: 'https://hopeschool.uz/' } }); });
  await page.goto('/formalar/yangi?shablon=bosh'); await page.getByLabel('Sarlavha').fill(`Havola ${t}`); await page.getByRole('button', { name: 'Saqlash' }).click();
  await expect(page.getByRole('dialog', { name: `Havola ${t}` }).getByLabel('Havola', { exact: true }).last()).toHaveValue(`https://hopeschool.uz/f/havola-${t}`);
  const who = async (url: string) => (await page.request.get(url)).headers()['content-security-policy'];
  expect(await who(`/f/havola-${t}`)).toContain('frame-ancestors https://hopeschool.uz'); for (const url of ['/', '/formalar', '/api/center']) expect(await who(url)).toContain("frame-ancestors 'none'");
});
