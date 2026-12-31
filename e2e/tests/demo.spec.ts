import { expect, fits, test } from './umumiy';

test.use({ rad: true, storageState: { cookies: [], origins: [] }, viewport: { width: 360, height: 740 } });

test('demo manzilida rol tugmalari chiqadi, haqiqiy manzilda oddiy kirish oynasi', async ({ page, baseURL }) => {
  const demo = new URL(baseURL!); demo.hostname = 'demo.localhost'; let sent: unknown;
  // Sinov bazasida demo odamlari yo'q: faqat nima yuborilgani tekshiriladi
  await page.route('**/api/login', (r) => { sent = r.request().postDataJSON(); return r.fulfill({ status: 401, json: { message: 'Demo hali tayyor emas' } }); });
  await page.goto(demo.href); await expect(page.getByRole('heading', { name: 'Hope School CRM: demo' })).toBeVisible(); await fits(page);
  for (const name of ['Rahbar', 'Qabul xodimi', "O'qituvchi", 'Ota-ona', "O'quvchi"]) await expect(page.getByRole('button', { name, exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Ota-ona' }).click(); await expect.poll(() => sent).toMatchObject({ phone: '900001001' });
  await page.goto('/'); await expect(page.getByLabel('Telefon raqam')).toBeVisible(); await expect(page.getByRole('button', { name: 'Rahbar', exact: true })).toHaveCount(0);
});
