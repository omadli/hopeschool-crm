// Sahifa ochilish vaqti, uzoqdagi server sharoitida: har so'rov 150 ms kechikadi, tezlik 8 Mbit/s.
// node ochilish.mjs http://127.0.0.1:8092 900000009 parol
import { chromium } from '@playwright/test';

const [url, phone, password] = process.argv.slice(2);
const browser = await chromium.launch({ channel: 'chrome' });
const median = (a) => a.sort((x, y) => x - y)[Math.floor(a.length / 2)];
const context = await browser.newContext({ baseURL: url });
const login = await context.request.post('/api/login', { data: { phone, password, device: 'HS-OCHILISH' } });
if (!login.ok()) throw new Error(`kirilmadi: ${login.status()}`);
const state = await context.storageState();

async function visit(path, ready) {
  const page = await (await browser.newContext({ baseURL: url, storageState: state })).newPage();
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Network.enable');
  await cdp.send('Network.emulateNetworkConditions', { offline: false, latency: 150, downloadThroughput: 1e6, uploadThroughput: 1e6 });
  let files = 0;
  page.on('request', () => files++);
  const open = async (go) => { files = 0; const start = Date.now(); await go(); await page.locator(ready).first().waitFor(); return [Date.now() - start, files]; };
  const first = await open(() => page.goto(path, { waitUntil: 'commit' }));
  await page.waitForLoadState('networkidle');
  const again = await open(() => page.goto(path, { waitUntil: 'commit' }));
  await page.waitForLoadState('networkidle');
  const move = await open(() => page.locator('nav a[href="/guruhlar"]').first().click().then(() => page.waitForURL('**/guruhlar')).then(() => page.locator('main a[href^="/guruhlar/"]').first().waitFor()));
  await page.context().close();
  return { first, again, move };
}
const runs = [];
for (let i = 0; i < 5; i++) runs.push(await visit('/', 'main h1, main h2'));
const say = (k) => `${median(runs.map((r) => r[k][0]))} ms, ${median(runs.map((r) => r[k][1]))} so'rov`;
console.log(`Birinchi marta ${say('first')} | qayta ${say('again')} | Guruhlarga o'tish ${say('move')}`);
await browser.close();
