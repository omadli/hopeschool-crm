import { expect, must, school, test, today } from './umumiy';

/** Telegram o'rniga webhook'ka yozadi, botning javobini qaytaradi. */
async function write(chat: number, more: object) {
  const res = await fetch(`${process.env.URL ?? 'http://127.0.0.1:8092'}/api/telegram/webhook`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-telegram-bot-api-secret-token': process.env.TELEGRAM_WEBHOOK_SECRET ?? 'mashq' },
    body: JSON.stringify({ update_id: Date.now(), message: { chat: { id: chat, type: 'private' }, from: { id: chat }, ...more } }),
  });
  expect(res.status).toBe(200);
  return (await res.json()).text as string;
}

test('ota-ona botga ulanadi va CRM\'da ko\'rinadi', async ({ page }) => {
  const s = await school(page); const [kid] = s.pupils; const chat = Date.now();
  await must(page, 'PUT', `/api/groups/${s.group.id}/homework`, { day: today(), text: 'Unit 7' });
  await page.goto(`/oquvchilar/${kid.id}`);
  await expect(page.getByText('Botga ulanmagan')).toHaveCount(2);
  expect(await write(chat, { contact: { phone_number: `998${kid.parent_phone}`, user_id: chat } })).toContain(kid.name);
  expect(await write(chat, { text: '📝 Uyga vazifa' })).toContain('Unit 7');
  await page.reload();
  await expect(page.getByText('Botga ulangan', { exact: true })).toHaveCount(1);
  await expect(page.getByText('Botga ulanmagan')).toHaveCount(1);
  await page.goto(`/guruhlar/${s.group.id}`);
  await expect(page.getByRole('row', { name: kid.name }).getByRole('img', { name: 'Botga ulangan' })).toBeVisible();
});
