import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react()],
  // Ikkita fayl: kutubxonalar (yangilashda o'zgarmaydi) va sayt. O'nlab mayda fayl uzoq serverdan navbat bilan keladi.
  // Kerak bo'lgandagina yuklanadiganlar (Excel, qurilma izi, rasm siqish) alohida qoladi.
  build: { rolldownOptions: { output: { codeSplitting: { groups: [{ name: 'lib', test: /node_modules/, tags: ['$initial'] }] } } } },
  server: { proxy: { '/api': process.env.API_URL ?? 'http://127.0.0.1:8080' } },
});
