// Telegram ichida ochilgan kabinet. Telegram kerakli ma'lumotni manzilning # qismida beradi, uning skripti shart emas.
import type { QueryClient } from '@tanstack/react-query';
import { getMeQueryKey, telegramIn } from './api.gen';

const given = new URLSearchParams(location.hash.slice(1));
const data = given.get('tgWebAppData');
export const telegram = { inside: given.has('tgWebAppVersion'), dark: false, error: '' };

const tell = (event: string, params = {}) => (window as { TelegramWebviewProxy?: { postEvent(e: string, p: string): void } }).TelegramWebviewProxy?.postEvent(event, JSON.stringify(params));

/** Sahifa chizilishidan oldin: parolsiz kiradi va kerakli farzandni tanlaydi. */
export async function enter(client: QueryClient) {
  const url = new URL(location.href); const kid = Number(url.searchParams.get('farzand'));
  if (kid) localStorage.setItem('farzand', String(kid));
  if (!telegram.inside) return;
  try {
    const bg = JSON.parse(given.get('tgWebAppThemeParams') ?? '{}').bg_color as string | undefined;
    telegram.dark = !!bg && [1, 3, 5].reduce((n, i) => n + parseInt(bg.slice(i, i + 2), 16), 0) < 384;
  } catch { /* rang noma'lum: yorug' qoladi */ }
  // Imzo manzilda qolmasin: nusxa olinsa yoki tarixda ko'rinsa, birov kirib olmasin.
  url.searchParams.delete('farzand'); url.hash = '';
  history.replaceState(null, '', url);
  if (data) {
    // index.html oldindan so'ragan "kirmagan" javobi ishlatib yuboriladi: keyinroq haqiqiy javob o'rniga chiqib qolmasin.
    void fetch(getMeQueryKey()[0]).catch(() => {});
    try { client.setQueryData(getMeQueryKey(), await telegramIn({ data })); } catch (e) { telegram.error = (e as Error).message; }
  }
  tell('web_app_ready'); tell('web_app_expand');
  // Ro'yxatni pastga tortganda kabinet yopilib ketmasin.
  tell('web_app_setup_swipe_behavior', { allow_vertical_swipe: false });
}
