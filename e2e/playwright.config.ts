import { defineConfig } from '@playwright/test';

// Ishlab turgan tizimda, haqiqiy Chrome'da. Faqat sinov bazasida: testlar ma'lumot qo'shadi.
export default defineConfig({
  testDir: 'tests',
  timeout: 45_000,
  expect: { timeout: 10_000 },
  fullyParallel: true,
  workers: 4,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['github'], ['list'], ['html', { open: 'never' }]] : 'list',
  use: { baseURL: process.env.URL ?? 'http://localhost:8092', channel: 'chrome', viewport: { width: 1440, height: 1000 }, actionTimeout: 10_000, trace: 'retain-on-failure', screenshot: 'only-on-failure' },
  projects: [
    { name: 'kirish', testMatch: 'kirish.setup.ts' },
    { name: 'chrome', testMatch: '*.spec.ts', dependencies: ['kirish'], use: { storageState: '.auth/rahbar.json' } },
  ],
});
