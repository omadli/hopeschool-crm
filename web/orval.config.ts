import { defineConfig } from 'orval';

export default defineConfig({
  crm: {
    input: './openapi.json',
    output: { target: './src/api.gen.ts', client: 'react-query', httpClient: 'fetch' },
  },
});
