import { createHmac } from 'node:crypto';
import { expect, fits, must, person, school, test, today } from './umumiy';
import { write } from './bot';

/** Telegram ilovasi kabinetni ochganda manzilga qo'shadigan imzoli qism. */
function launch(id: number) {
  const fields: Record<string, string> = { auth_date: String(Math.floor(Date.now() / 1000)), signature: 'x', user: JSON.stringify({ id, first_name: 'Gulnora' }) };
  const key = createHmac('sha256', 'WebAppData').update(process.env.TELEGRAM_BOT_TOKEN!).digest();
  const hash = createHmac('sha256', key).update(Object.entries(fields).map(([k, v]) => `${k}=${v}`).join('\n')).digest('hex');
  return `#${new URLSearchParams({ tgWebAppData: String(new URLSearchParams({ ...fields, hash })), tgWebAppVersion: '9.6', tgWebAppThemeParams: '{"bg_color":"#17212b"}' })}`;
}

test('ota-ona kabinetni bot ichida parolsiz ochadi', async ({ page, browser }) => {
  test.skip(!process.env.TELEGRAM_BOT_TOKEN, 'bot ulanmagan');
  const s = await school(page); const [kid] = s.pupils; const chat = Date.now();
  const sister = await must(page, 'POST', '/api/students', { name: `Aziza ${s.t}`, phone: '', parent_name: '', parent_phone: kid.parent_phone, group_id: null, trial: false });
  await must(page, 'PUT', `/api/groups/${s.group.id}/homework`, { day: today(), text: 'Unit 7' });
  const phone = await person(browser, 360, true); const p = phone.page;

  await p.goto(`/${launch(chat)}`);
  await expect(p.getByRole('alert')).toContainText('Raqamimni yuborish');
  await write(chat, { contact: { phone_number: `998${kid.parent_phone}`, user_id: chat } });
  await p.goto('about:blank');
  await p.goto(`/farzandlarim?farzand=${kid.id}${launch(chat)}`);
  await expect(p.getByText('Unit 7')).toBeVisible();
  await expect(p.getByRole('button', { name: kid.name })).toHaveAttribute('aria-pressed', 'true');
  await expect(p.locator('html')).toHaveAttribute('data-mantine-color-scheme', 'dark');
  expect(p.url()).not.toContain('tgWebApp');
  await fits(p);
  await p.reload();
  await expect(p.getByText('Unit 7')).toBeVisible();
  // Boshqa farzand haqidagi xabardan ochilsa, o'sha farzand turadi
  await p.goto('about:blank');
  await p.goto(`/farzandlarim?farzand=${sister}${launch(chat)}`);
  await expect(p.getByRole('button', { name: `Aziza ${s.t}` })).toHaveAttribute('aria-pressed', 'true');
  await p.goto('/profil');
  await expect(p.getByText('Telegram bot orqali parolsiz kirasiz')).toBeVisible();
  await phone.done();
});
