import { call, expect, fits, must, person, OWNER, school, signIn, test } from './umumiy';

test('lid: qo\'shish, qo\'ng\'iroq, sinov, qabul', async ({ page, browser }) => {
  test.setTimeout(90_000);
  const s = await school(page); const name = `Lid ${s.t}`; const phone = `88${s.t}5`;
  await page.goto('/lidlar');
  await page.getByRole('button', { name: "Lid qo'shish" }).click();
  let box = page.getByRole('dialog');
  await box.getByLabel('Telefon raqami').fill(phone);
  await box.getByLabel('Ismi').fill(name);
  await box.getByRole('combobox', { name: 'Filial' }).click(); await page.getByRole('option', { name: `Filial ${s.t}` }).click();
  await box.getByRole('button', { name: 'Saqlash' }).click();
  await expect(box.getByRole('alert')).toContainText('Qayerdan kelganini tanlang');
  await box.getByRole('group', { name: 'Qayerdan keldi' }).getByRole('button').first().click();
  await box.getByRole('button', { name: 'Saqlash' }).click();
  await expect(box).toHaveCount(0);

  await page.getByLabel('Qidiruv').fill(name);
  const tile = page.locator('.lead', { hasText: name });
  await expect(tile).toHaveCount(1); await expect(tile).toContainText("Vazifa yo'q");
  await tile.getByRole('button', { name, exact: true }).dblclick();
  box = page.getByRole('dialog', { name });
  await box.getByText("Qo'ng'iroq", { exact: true }).first().click();
  await box.getByRole('group', { name: "Qo'ng'iroq natijasi" }).getByRole('button').first().click();
  await box.getByRole('combobox', { name: "Qayta qo'ng'iroqni eslatish" }).click(); await page.getByRole('option', { name: 'Ertaga' }).click();
  await box.getByLabel("Qo'ng'iroq izohi").fill('Ertaga keladi');
  await box.getByRole('button', { name: "Yozib qo'yish" }).click();
  await expect(box.locator('.ev', { hasText: 'Ertaga keladi' })).toBeVisible();
  await expect(box.getByText(`Qayta qo'ng'iroq: ${name}`)).toBeVisible();

  await box.getByRole('button', { name: 'Sinov darsiga' }).click();
  const join = page.getByRole('dialog', { name: /sinov darsiga yozish/ });
  await join.getByRole('button', { name: new RegExp(s.group.name) }).click();
  await join.getByText('Ota-onasi', { exact: true }).click();
  await join.getByRole('button', { name: 'Yozish', exact: true }).click();
  await expect(join).toHaveCount(0);
  await expect(box.locator('.path button[aria-pressed=true]')).toHaveText(/Sinov/);
  await box.getByRole('button', { name: 'Qabul qilish' }).click();
  const take = page.getByRole('dialog', { name: /qabul qilish/ });
  await expect(take).toContainText(`«${s.group.name}» guruhida sinovda`);
  await take.getByRole('button', { name: 'Qabul qilish' }).click();
  await expect(box.getByRole('button', { name: 'Qabul qilish' })).toHaveCount(0);
  await box.getByRole('link', { name: "O'quvchi sahifasi" }).click();
  await expect(page.getByRole('heading', { name })).toBeVisible();
  // Bolaning o'z telefoni yo'q: raqam ota-onasiniki bo'lib yozildi
  const kid = await must(page, 'GET', `/api/students/${page.url().split("/").pop()}`);
  expect([kid.phone, kid.parent_phone]).toEqual([null, phone]);

  // Telefonda: rad etish
  const source = (await must(page, 'GET', '/api/lists')).find((x: any) => x.list === 'sources').id;
  const second = `Rad ${s.t}`;
  const id = await must(page, 'POST', '/api/leads', { name: second, phone, parent_name: '', parent_phone: '', course_id: null, branch_id: s.branch, source_id: source, staff_id: null, tags: [], note: '' });
  const p = await person(browser); await signIn(p.page, OWNER.phone, OWNER.password);
  await p.page.getByRole('button', { name: 'Yana' }).waitFor();
  await p.page.goto(`/lidlar?lid=${id}&q=${encodeURIComponent(second)}`);
  const card = p.page.getByRole('dialog', { name: second });
  await expect(card.locator('.ev')).toHaveCount(1); await fits(p.page);
  await card.getByText("Ma'lumot", { exact: true }).click();
  await expect(card.getByText('Shu raqamdan yana 1 ta lid bor')).toBeVisible(); await fits(p.page);
  await card.locator('.path button', { hasText: 'Rad' }).click();
  const no = p.page.getByRole('dialog', { name: /rad etish/ });
  await no.getByRole('group', { name: 'Sababi' }).getByRole('button').first().click();
  await no.getByRole('button', { name: 'Rad etish' }).click();
  await expect(no).toHaveCount(0);
  expect((await call(page, 'GET', `/api/leads/${id}`)).data.lead.reject_id).toBeTruthy();
  await p.done();
});

test('lid kartasi: izoh tahriri, birlashtirish, Telegram', async ({ page }) => {
  const s = await school(page); const lists = await must(page, 'GET', '/api/lists'); const source = lists.find((x: any) => x.list === 'sources' && !x.archived);
  const add = (n: string) => must(page, 'POST', '/api/leads', { name: `Egiz${n} ${s.t}`, phone: `88${s.t}7`, parent_name: '', parent_phone: '', course_id: null, branch_id: s.branch, source_id: source.id, staff_id: null, tags: [], note: '' });
  const id = await add('A'); const two = await add('B'); await must(page, 'POST', `/api/leads/${two}/notes`, { text: 'Ikkinchidan kelgan', result_id: null, next: null });
  await page.goto(`/lidlar?lid=${id}`); const box = page.getByRole('dialog', { name: `EgizA ${s.t}` });
  await box.getByRole('textbox', { name: 'Izoh', exact: true }).fill('Xato izoh'); await box.getByRole('button', { name: "Izoh qo'shish" }).click();
  const act = async (name: string) => { await box.locator('.ev', { hasText: /Xato izoh|To'g'ri izoh/ }).first().getByLabel('Yozuv amallari').click(); await page.getByRole('menuitem', { name }).click(); };
  await act('Tahrirlash'); await box.getByLabel('Izohni tahrirlash').fill("To'g'ri izoh"); await box.getByRole('button', { name: 'Saqlash' }).click();
  await box.getByRole('button', { name: 'tahrirlangan' }).click(); await expect(box.getByText('Oldin: Xato izoh')).toBeVisible();
  await act('Tepaga qadash'); await expect(box.getByLabel('Qadalgan')).toBeVisible();
  await act('Arxivga solish'); await expect(box.getByText('Izoh arxivlangan')).toBeVisible();
  await box.getByRole('button', { name: 'Birlashtirish' }).click(); await page.getByRole('dialog', { name: /birlashtirilsinmi/ }).getByRole('button', { name: 'Birlashtirish' }).click();
  await expect(box.locator('.ev', { hasText: 'Ikkinchidan kelgan' })).toContainText(`«EgizB ${s.t}» lidida`);
  // Tashqi sayt testda ochilmaydi, faqat manzili tekshiriladi
  await page.evaluate(() => { (window as any).open = (u: string) => { (window as any).opened = u; }; });
  await box.getByText('Telegram', { exact: true }).click(); await box.getByRole('button', { name: 'Tayyor javobni tanlash' }).click(); await page.getByRole('menuitem').first().click();
  await expect(box.getByLabel('Telegram xabari')).not.toHaveValue(/[{}]/); await box.getByRole('button', { name: "Telegram'da ochish" }).click();
  await expect(box.locator('.ev', { hasText: 'Telegram xabari ochildi' })).toBeVisible();
  expect(await page.evaluate(() => (window as any).opened)).toContain(`https://t.me/+99888${s.t}7?text=`);
});

test("lidlar: ko'piga birdan, Excel, tahlil", async ({ page }) => {
  const s = await school(page); const lists = await must(page, 'GET', '/api/lists'); const one = (list: string) => lists.find((x: any) => x.list === list && !x.key && !x.archived);
  const source = one('sources') ?? lists.find((x: any) => x.list === 'sources' && !x.archived);
  for (const n of ['A', 'B']) await must(page, 'POST', '/api/leads', { name: `Top ${s.t} ${n}`, phone: `88${s.t}6`, parent_name: '', parent_phone: '', course_id: null, branch_id: s.branch, source_id: source.id, staff_id: null, tags: [], note: '' });
  await page.goto(`/lidlar?korinish=jadval&q=${encodeURIComponent(`Top ${s.t}`)}`);
  await page.getByLabel('Sahifadagi hammasini tanlash').check();
  await expect(page.getByText('2 ta tanlandi')).toBeVisible();
  const stage = one('stages');
  await page.getByRole('button', { name: 'Bosqich', exact: true }).click(); await page.getByRole('menuitem', { name: stage.name, exact: true }).click();
  await expect(page.getByText("2 ta lid o'zgardi")).toBeVisible(); await expect(page.getByText('2 ta tanlandi')).toHaveCount(0);
  await expect(page.locator('tbody tr', { hasText: stage.name })).toHaveCount(2);
  const file = page.waitForEvent('download'); await page.getByRole('button', { name: 'Excel' }).click();
  expect((await file).suggestedFilename()).toMatch(/^Lidlar \d\d\.\d\d\.\d{4}\.xlsx$/);
  await page.locator('label', { hasText: 'Tahlil' }).click();
  await expect(page.getByText('2 ta liddan')).toBeVisible();
  await expect(page.getByRole('progressbar', { name: stage.name })).toHaveAttribute('aria-valuenow', '100');
  await expect(page.locator('.card', { hasText: 'Qayerdan kelgan' }).getByRole('row').nth(1)).toBeVisible();
  // Xodim qatori: shu davrdagi lidlari ochiladi, davrni olib tashlasa bo'ladi
  await page.locator('.card', { hasText: 'Xodimlar ishi' }).getByRole('table').getByRole('button').first().click();
  const span = page.getByRole('button', { name: 'Davrni olib tashlash' }); await expect(span).toContainText('Shu oy'); await span.click(); await expect(span).toHaveCount(0);
  await page.locator('label', { hasText: 'Tahlil' }).click();
  await page.getByRole('button', { name: "O'tgan oy" }).click(); await expect(page.getByText('Bu davrda lid kelmagan')).toBeVisible();
});

test("lid: raqami bor o'quvchi tanlanadi, yangi karta ochilmaydi", async ({ page }) => {
  const s = await school(page); const [kid] = s.pupils;
  const second = await must(page, 'POST', '/api/groups', { ...s.body, name: `Kimyo ${s.t}`, plan: { ...s.body.plan, room_id: s.rooms[1] }, teacher_id: await must(page, 'POST', '/api/staff', { name: `Olim ${s.t}`, phone: `94${s.t}2`, role_id: (await must(page, 'GET', '/api/roles')).find((r: any) => r.key === 'teacher').id, branch_id: s.branch, password: 'vaqtincha-1' }) });
  const source = (await must(page, 'GET', '/api/lists')).find((x: any) => x.list === 'sources').id;
  const id = await must(page, 'POST', '/api/leads', { name: `Onasi ${s.t}`, phone: kid.parent_phone, parent_name: '', parent_phone: '', course_id: null, branch_id: s.branch, source_id: source, staff_id: null, tags: [], note: '' });
  await page.goto(`/lidlar?lid=${id}`);
  await page.getByRole('button', { name: 'Sinov darsiga' }).click();
  const join = page.getByRole('dialog', { name: /sinov darsiga yozish/ });
  await join.getByRole('group', { name: "Kim o'qiydi" }).getByRole('button', { name: kid.name }).click();
  await expect(join.getByRole('button', { name: new RegExp(s.group.name) })).toBeDisabled();
  await expect(join.getByText('Lidning raqami kimniki')).toHaveCount(0);
  await join.getByRole('button', { name: new RegExp(`Kimyo ${s.t}`) }).click();
  await join.getByRole('button', { name: 'Yozish', exact: true }).click();
  await expect(join).toHaveCount(0);
  const { enrolls } = await must(page, 'GET', `/api/students/${kid.id}`);
  expect(enrolls.map((e: any) => e.group_id).sort()).toEqual([s.group.id, second].sort());
});
