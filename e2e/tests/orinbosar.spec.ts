import { expect, fits, must, school, test, today, unique } from './umumiy';

for (const width of [1280, 390]) test(`o'rniga kirgan o'qituvchi ${width}`, async ({ page }) => {
  const s = await school(page); const other = { name: `Orinbosar ${s.t}`, phone: `97${unique()}7` };
  const role = (await must(page, 'GET', '/api/roles')).find((r: any) => r.key === 'teacher').id;
  const id = await must(page, 'POST', '/api/staff', { ...other, role_id: role, branch_id: s.branch, password: 'vaqtincha-1' });
  const kid = await must(page, 'GET', `/api/students/${s.pupils[0].id}`);
  await must(page, 'PUT', `/api/groups/${s.group.id}/marks`, { day: today(), items: [{ enroll_id: kid.enrolls[0].id, came: 'keldi', reason: '' }] });
  await page.setViewportSize({ width, height: 850 });
  await page.goto(`/davomat?guruh=${s.group.id}`);
  await page.getByRole('button', { name: width < 500 ? 'Almashtirish' : /darsni kim o'tdi/ }).click();
  const sheet = page.getByRole('dialog');
  await sheet.getByRole('combobox', { name: /Darsni kim o'tdi/ }).click();
  await page.getByRole('option', { name: other.name }).click();
  await sheet.getByRole('button', { name: 'Saqlash' }).click();
  await expect(sheet).toBeHidden();
  await expect(width < 500 ? page.getByText(`Darsni o'tdi: ${other.name}`) : page.getByText("o'rniga", { exact: true })).toBeVisible();
  await fits(page);
  if (process.env.RASM) await page.screenshot({ path: `${process.env.RASM}/orin-${width}.png` });
  expect((await must(page, 'GET', `/api/wages/${id}`)).months[0].lessons).toBe(1);
});
