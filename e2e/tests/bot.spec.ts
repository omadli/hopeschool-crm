import { expect, must, school, test, today } from './umumiy';
import { write } from './bot';

test('ota-ona botga ulanadi va CRM\'da ko\'rinadi', async ({ page }) => {
  const s = await school(page); const [kid] = s.pupils; const chat = Date.now();
  await must(page, 'PUT', `/api/groups/${s.group.id}/homework`, { day: today(), text: 'Unit 7' });
  const enroll = (await must(page, 'GET', `/api/students/${kid.id}`)).enrolls[0].id;
  await must(page, 'PUT', `/api/groups/${s.group.id}/marks`, { day: today(), items: [{ enroll_id: enroll, came: 'keldi', reason: '' }] });
  await page.goto(`/oquvchilar/${kid.id}`);
  await expect(page.getByText('Botga ulanmagan')).toHaveCount(2);
  expect(await write(chat, { contact: { phone_number: `998${kid.parent_phone}`, user_id: chat } })).toContain(kid.name);
  expect(await write(chat, { text: '📝 Uyga vazifa' })).toContain('Unit 7');
  // Davomat widget bo'lib alohida ketadi: javobning o'zi bo'sh
  if (process.env.TELEGRAM_BOT_TOKEN) await write(chat, { text: 'Davomat' });
  await page.reload();
  await expect(page.getByText('Botga ulangan', { exact: true })).toHaveCount(1);
  await expect(page.getByText('Botga ulanmagan')).toHaveCount(1);
  await page.goto(`/guruhlar/${s.group.id}`);
  await expect(page.getByRole('row', { name: kid.name }).getByRole('img', { name: 'Botga ulangan' })).toBeVisible();
});
