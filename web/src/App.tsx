import { ActionIcon, AppShell, Avatar, Box, Center, Group as Row, Image, Loader, Menu, Modal, NavLink, ScrollArea, Text, useComputedColorScheme, useMantineColorScheme } from '@mantine/core';
import { useDisclosure } from '@mantine/hooks';
import { type Icon, IconArchive, IconGridDots, IconHistory, IconHome, IconLogout, IconMoon, IconSettings, IconShieldCheck, IconSun, IconUserCircle } from '@tabler/icons-react';
import { lazy, type ReactNode, Suspense, useEffect } from 'react';
import { Link, Navigate, NavLink as RouteLink, Route, Routes, useLocation } from 'react-router';
import { useCenter, useMe } from './api.gen';
import { HttpError } from './http';
import { leave, useMine, useSave } from './lib';
import logo from './logo.png';
import { Home } from './pages/Home';
import { Login, NewPassword } from './pages/Login';
import { Profile } from './pages/Profile';
import { Fail } from './ui';

const Settings = lazy(() => import('./pages/Settings'));
const Staff = lazy(() => import('./pages/Staff'));
const History = lazy(() => import('./pages/History'));
const Archive = lazy(() => import('./pages/Archive'));

// Yangi sahifa = shu ro'yxatga bitta qator. tab: telefonda pastki menyuda turadi, qolgani "Yana" ichida.
type Item = { to: string; label: string; icon: Icon; page: ReactNode; tab?: boolean; show: boolean };
function useMenu(): { title?: string; items: Item[] }[] {
  const { me, settings, history } = useMine();
  return [
    { items: [{ to: '/', label: 'Bosh sahifa', icon: IconHome, page: <Home />, tab: true, show: true }] },
    {
      title: 'Sozlamalar',
      items: [
        { to: '/xodimlar', label: 'Xodimlar va rollar', icon: IconShieldCheck, page: <Staff />, tab: true, show: me.owner },
        { to: '/sozlamalar', label: 'Markaz sozlamalari', icon: IconSettings, page: <Settings />, tab: true, show: settings },
        { to: '/tarix', label: 'Tarix va kirishlar', icon: IconHistory, page: <History />, show: history },
        { to: '/arxiv', label: 'Arxiv', icon: IconArchive, page: <Archive />, show: settings },
      ],
    },
    { items: [{ to: '/profil', label: 'Profilim', icon: IconUserCircle, page: <Profile />, show: true }] },
  ].map((s) => ({ ...s, items: s.items.filter((i) => i.show) })).filter((s) => s.items.length);
}

function Shell() {
  const { me } = useMine(); const center = useCenter().data;
  const [more, sheet] = useDisclosure();
  const { pathname } = useLocation(); const save = useSave();
  const { setColorScheme } = useMantineColorScheme(); const dark = useComputedColorScheme('light') === 'dark';
  const sections = useMenu(); const items = sections.flatMap((s) => s.items);
  const tabs = items.filter((i) => i.tab); const rest = items.filter((i) => !i.tab);
  const on = (to: string) => (to === '/' ? pathname === '/' : pathname.startsWith(to));
  useEffect(() => { window.scrollTo(0, 0); }, [pathname]);
  const name = center?.name ?? 'Hope School';
  const out = () => save.run(leave);

  return (
    <>
      <AppShell layout="alt" header={{ height: 64 }} navbar={{ width: 252, breakpoint: 'md', collapsed: { mobile: true } }} padding={{ base: 'sm', sm: 'xl' }}>
        <AppShell.Navbar className="shell" p="md" visibleFrom="md">
          <Image src={logo} h={58} w="fit-content" className="logo" mb="lg" alt={name} />
          <ScrollArea flex={1}>
            <nav aria-label="Bo'limlar">
              {sections.map((s, i) => (
                <div key={i} className="menu-part">
                  {s.title && <div className="menu-title">{s.title}</div>}
                  {s.items.map((it) => <NavLink key={it.to} component={RouteLink} to={it.to} className="nav" variant="filled" active={on(it.to)} aria-current={on(it.to) ? 'page' : undefined} label={it.label} leftSection={<it.icon size={21} stroke={1.8} />} />)}
                </div>
              ))}
            </nav>
          </ScrollArea>
        </AppShell.Navbar>
        <AppShell.Header className="shell" px={{ base: 'sm', sm: 'xl' }}>
          <Row h="100%" justify="space-between" wrap="nowrap">
            <Box hiddenFrom="md" component={Link} to="/"><Image src={logo} h={44} w="auto" className="logo" alt={name} /></Box>
            <span />
            <Row gap="sm" wrap="nowrap">
              <ActionIcon variant="default" size={40} radius="md" aria-label={dark ? "Yorug' ko'rinish" : "Tungi ko'rinish"} onClick={() => setColorScheme(dark ? 'light' : 'dark')}>{dark ? <IconSun size={19} /> : <IconMoon size={19} />}</ActionIcon>
              <Menu position="bottom-end" width={230}>
                <Menu.Target><button type="button" aria-label="Profil" className="me"><Avatar name={me.name} color="brand" size={40} /><Text size="sm" fw={600} visibleFrom="sm" lh={1.25}>{me.name}<Text span display="block" size="xs" c="dimmed">{me.role}</Text></Text></button></Menu.Target>
                <Menu.Dropdown>
                  <Menu.Item component={Link} to="/profil" leftSection={<IconUserCircle size={17} />}>Profilim</Menu.Item>
                  <Menu.Item leftSection={<IconLogout size={17} />} onClick={out}>Chiqish</Menu.Item>
                </Menu.Dropdown>
              </Menu>
            </Row>
          </Row>
        </AppShell.Header>
        <AppShell.Main>
          <Fail text={save.error} />
          <Suspense fallback={<Center h={240}><Loader /></Center>}>
            <Routes>
              {items.map((i) => <Route key={i.to} path={i.to} element={i.page} />)}
              <Route path="*" element={<Navigate to="/" replace />} />
            </Routes>
          </Suspense>
        </AppShell.Main>
      </AppShell>
      <nav className="tabs" aria-label="Asosiy menyu">
        {tabs.map((i) => <Link key={i.to} to={i.to} className={`tab${on(i.to) ? ' active' : ''}`} aria-current={on(i.to) ? 'page' : undefined}><i.icon size={23} stroke={1.8} />{i.label.split(' ')[0].replace('Bosh', 'Asosiy').replace('Markaz', 'Sozlama')}</Link>)}
        <button type="button" className={`tab${rest.some((i) => on(i.to)) ? ' active' : ''}`} onClick={sheet.open}><IconGridDots size={23} stroke={1.8} />Yana</button>
      </nav>
      <Modal opened={more} onClose={sheet.close} className="sheet" radius="lg" centered title={<Text fw={700} size="lg">Hamma bo'limlar</Text>}>
        <div className="tiles">
          {rest.map((i) => <Link key={i.to} to={i.to} className="tile" onClick={sheet.close}><i.icon size={25} stroke={1.7} />{i.label}</Link>)}
          <button type="button" className="tile" onClick={out}><IconLogout size={25} stroke={1.7} />Chiqish</button>
        </div>
      </Modal>
    </>
  );
}

export function App() {
  const { data, error, refetch } = useMe(); const center = useCenter().data;
  useEffect(() => { if (center) document.title = `${center.name} CRM`; }, [center]);
  if (error instanceof HttpError && error.status === 401) return <Login />;
  if (!data) return <Center h="100dvh" p="md">{error ? <Fail text={error.message} retry={() => refetch()} /> : <Loader aria-label="Yuklanmoqda" />}</Center>;
  return data.must_change ? <NewPassword /> : <Shell />;
}
