import { expect, fits, must, school, test } from './umumiy';

// Har bir sahifa kompyuter, planshet va telefonda, yorug' va tungi ko'rinishda ochiladi: xato ham, yonga chiqish ham bo'lmasin.
for (const [width, scheme] of [[1440, 'light'], [768, 'dark'], [360, 'light'], [360, 'dark']] as const) {
  test(`hamma sahifa ${width} ${scheme}`, async ({ page }) => {
    const s = await school(page);
    await page.addInitScript((x) => localStorage.setItem('mantine-color-scheme-value', x), scheme);
    await page.setViewportSize({ width, height: 800 });
    for (const url of ['/', `/davomat?guruh=${s.group.id}`, `/davomat?guruh=${s.group.id}&qism=baho`, '/jadval', '/guruhlar', `/guruhlar/${s.group.id}`, '/oquvchilar', `/oquvchilar/${s.pupils[0].id}`, '/qoldirganlar', '/lidlar', '/formalar', '/lidlar?korinish=jadval', '/lidlar?korinish=tahlil&davr=hammasi', '/tolovlar', '/qarzdorlar', '/chegirmalar', '/kassa', '/moliya', '/maosh', '/xodimlar', '/sozlamalar', '/sozlamalar?bolim=filial', '/sozlamalar?bolim=kurs', '/sozlamalar?bolim=bayram', '/tarix', '/tarix?bolim=kirish', '/arxiv', '/profil']) {
      await page.goto(url);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      await expect(page.locator('[aria-busy]')).toHaveCount(0);
      await expect(page.locator('main')).not.toContainText(/\b20\d\d-\d\d-\d\d\b/);
      await fits(page);
    }
  });
}

test('bayram sanasi kun.oy.yil ko\'rinishida', async ({ page }) => {
  const name = `Bayram ${Date.now()}`;
  await must(page, 'POST', '/api/holidays', { name, from: '2035-03-21', to: '2035-03-23' });
  const id = (await must(page, 'GET', '/api/holidays')).find((h: { name: string }) => h.name === name).id;
  await page.goto('/sozlamalar?bolim=bayram');
  await expect(page.locator('.line', { hasText: name })).toContainText('21.03.2035 – 23.03.2035');
  await must(page, 'POST', `/api/holidays/${id}/archive`, { archived: true });
});
