import { OWNER, signIn, test } from './umumiy';

test('rahbar kiradi', async ({ page }) => {
  await signIn(page, OWNER.phone, OWNER.password);
  await page.getByRole('heading', { name: /^Salom/ }).waitFor();
  await page.context().storageState({ path: '.auth/rahbar.json' });
});
