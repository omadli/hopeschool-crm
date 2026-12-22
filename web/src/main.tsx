import '@mantine/core/styles.css';
import { Button, Container, createTheme, MantineProvider, Stack, Text, Title } from '@mantine/core';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createRoot } from 'react-dom/client';
import { useCreate, useSummary } from './api.gen';

const theme = createTheme({
  colors: {
    brand: ['#eef4ff', '#d9e6ff', '#b3cdff', '#84acf7', '#5189ec', '#2c6bd4', '#2257b3', '#1c468f', '#18386f', '#122a52'],
  },
  primaryColor: 'brand',
  primaryShade: 5,
  defaultRadius: 'xl',
});

// 0-bosqich sinovi: tiplar Rust'dan keladi, sahifa 1-bosqichda almashtiriladi.
function App() {
  const summary = useSummary({ from: '2026-12-01', to: '2026-12-31' });
  const create = useCreate({ mutation: { onSuccess: () => summary.refetch() } });
  const total = summary.data?.status === 200 ? summary.data.data.total : undefined;
  return (
    <Container size="xs" py="xl">
      <Stack>
        <Title order={1}>Dekabr tushumi</Title>
        <Text fz="xl">{total === undefined ? '…' : `${total.toLocaleString('ru-RU')} so'm`}</Text>
        <Button
          loading={create.isPending}
          onClick={() =>
            create.mutate({ data: { amount: 350_000, paid_on: '2026-12-22', idempotency_key: crypto.randomUUID() } })
          }
        >
          Sinov to'lovini qo'shish
        </Button>
      </Stack>
    </Container>
  );
}

createRoot(document.getElementById('root')!).render(
  <MantineProvider theme={theme}>
    <QueryClientProvider client={new QueryClient()}>
      <App />
    </QueryClientProvider>
  </MantineProvider>,
);
