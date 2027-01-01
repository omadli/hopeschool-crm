import { expect } from '@playwright/test';

let n = Date.now() * 1000 + Math.floor(Math.random() * 1000);
/** Telegram o'rniga webhook'ka yozadi, botning javobini qaytaradi. */
export async function write(chat: number, more: object) {
  const res = await fetch(`${process.env.URL ?? 'http://127.0.0.1:8092'}/api/telegram/webhook`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-telegram-bot-api-secret-token': process.env.TELEGRAM_WEBHOOK_SECRET ?? 'mashq-mashq-mashq-mashq-mashq' },
    body: JSON.stringify({ update_id: n++, message: { chat: { id: chat, type: 'private' }, from: { id: chat }, ...more } }),
  });
  expect(res.status).toBe(200);
  const text = await res.text();
  return text ? (JSON.parse(text).text as string) : '';
}
