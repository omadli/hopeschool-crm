import '@fontsource-variable/inter';
import '@mantine/core/styles.css';
import '@mantine/dates/styles.css';
import '@mantine/notifications/styles.css';
import './app.css';
import { Collapse, createTheme, MantineProvider, mergeThemeOverrides } from '@mantine/core';
import 'dayjs/locale/uz-latn';
import { DatesProvider } from '@mantine/dates';
import { Notifications } from '@mantine/notifications';
import { QueryCache, QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useMemo } from 'react';
import { createRoot } from 'react-dom/client';
import { BrowserRouter } from 'react-router';
import { App } from './App';
import { getMeQueryKey, useCenter } from './api.gen';
import { HttpError } from './http';
import { enter, telegram } from './telegram';
import { PALETTES } from './theme';

const theme = createTheme({
  fontFamily: "'Inter Variable', 'Segoe UI', sans-serif",
  headings: { fontFamily: "'Inter Variable', 'Segoe UI', sans-serif", fontWeight: '700' },
  colors: { brand: PALETTES.blue.colors, dark: ['#d5dbe7', '#b6bfd0', '#929db3', '#69758d', '#3d475b', '#323a4b', '#262e3f', '#1b2130', '#171c28', '#141821'] },
  primaryColor: 'brand',
  primaryShade: { light: 5, dark: 5 },
  defaultRadius: 'md',
  // Surilib ochilayotgan blok ichidagi ro'yxat yashirinib qolardi
  components: { Collapse: Collapse.extend({ defaultProps: { transitionDuration: 0 } }) },
  cursorType: 'pointer',
});

const denied = (e: Error) => e instanceof HttpError && e.status > 0 && e.status < 500;
const client: QueryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 30_000, retry: (n, e) => !denied(e) && n < 2 } },
  // Sessiya tugagan bo'lsa, qaysi sahifada bo'lsa ham kirish oynasi chiqadi.
  queryCache: new QueryCache({ onError: (e, q) => { if (e instanceof HttpError && e.status === 401 && q.queryKey[0] !== getMeQueryKey()[0]) client.invalidateQueries({ queryKey: getMeQueryKey() }); } }),
});

// Yangi versiya chiqqach, ochiq turgan eski sahifa eski faylni topolmaydi: sahifa bir marta yangilanadi.
addEventListener('vite:preloadError', (e) => {
  if (Date.now() - Number(sessionStorage.getItem('reload')) < 10_000) return;
  sessionStorage.setItem('reload', String(Date.now()));
  e.preventDefault();
  location.reload();
});

function Root() {
  const color = useCenter().data?.color ?? 'blue';
  const mine = useMemo(() => mergeThemeOverrides(theme, { colors: { brand: (PALETTES[color] ?? PALETTES.blue).colors } }), [color]);
  return (
    <MantineProvider theme={mine} defaultColorScheme={telegram.dark ? 'dark' : 'light'}>
      <Notifications position="bottom-right" autoClose={2500} limit={2} />
      <DatesProvider settings={{ locale: 'uz-latn', firstDayOfWeek: 1, weekendDays: [0] }}><BrowserRouter><App /></BrowserRouter></DatesProvider>
    </MantineProvider>
  );
}
await enter(client);
createRoot(document.getElementById('root')!).render(<QueryClientProvider client={client}><Root /></QueryClientProvider>);
