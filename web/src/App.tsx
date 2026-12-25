import { ActionIcon, AppShell, Avatar, Box, Center, Group as Row, Image, Loader, Menu, Modal, NavLink, ScrollArea, Text, useComputedColorScheme, useMantineColorScheme } from '@mantine/core';
import { useDisclosure } from '@mantine/hooks';
import { IconArchive, IconArrowsExchange, IconBell, IconCalendarWeek, IconCashRegister, IconChecklist, IconDiscount2, IconForms, IconGridDots, IconHeart, IconHistory, IconHome, IconLogout, IconMessage2, IconMoon, IconReceipt, IconSchool, IconSettings, IconShieldCheck, IconStar, IconSun, IconUserCircle, IconUserDollar, IconUserOff, IconUserSearch, IconUsers, IconWallet, type Icon } from '@tabler/icons-react';
import { type ReactNode, useEffect } from 'react';
import { Link, Navigate, NavLink as RouteLink, Route, Routes, useLocation } from 'react-router';
import { useCenter, useMe } from './api.gen';
import { HttpError } from './http';
import { leave, useMine, useSave } from './lib';
import logo from './logo.png';
import Archive from './pages/Archive';
import { FamilyAttendance, FamilyGrades, FamilyHome } from './pages/Family';
import { Finance } from './pages/Finance';
import Forms, { FormPage } from './pages/Forms';
import { FormOpen } from './pages/FormView';
import Groups, { GroupPage } from './pages/Groups';
import History from './pages/History';
import { Home } from './pages/Home';
import Journal from './pages/Journal';
import Leads from './pages/Leads';
import Letters from './pages/Letters';
import { Login, NewPassword } from './pages/Login';
import { Debtors, Payments } from './pages/Money';
import { Profile } from './pages/Profile';
import { Discounts } from './pages/Relief';
import Risks from './pages/Risks';
import Schedule from './pages/Schedule';
import Settings from './pages/Settings';
import Staff from './pages/Staff';
import Students, { StudentPage } from './pages/Students';
import { Till } from './pages/Till';
import Todos from './pages/Todos';
import { WagePage, Wages } from './pages/Wage';
import { Fail } from './ui';

// Yangi sahifa = shu ro'yxatga bitta qator. one: bittasining sahifasi. tab: telefonda pastki menyuda turadi, qolgani "Yana" ichida.
type Item = { to: string; label: string; icon: Icon; page: ReactNode; one?: ReactNode; tab?: boolean; show: boolean };
function useMenu(): { title?: string; items: Item[] }[] {
  const { me, can, study, settings, history } = useMine();
  // Ota-ona va o'quvchi: xodim raqami yo'q
  if (me.id == null) return [{ items: [
    { to: '/', label: 'Bosh sahifa', icon: IconHome, page: <FamilyHome />, tab: true, show: true },
    { to: '/davomat', label: 'Davomat', icon: IconChecklist, page: <FamilyAttendance />, tab: true, show: true },
    { to: '/baholar', label: 'Baholar', icon: IconStar, page: <FamilyGrades />, tab: true, show: true },
    { to: '/profil', label: 'Profilim', icon: IconUserCircle, page: <Profile />, tab: true, show: true },
  ] }];
  return [
    { items: [{ to: '/', label: 'Bosh sahifa', icon: IconHome, page: <Home />, tab: true, show: true }, { to: '/eslatmalar', label: 'Eslatmalar', icon: IconBell, page: <Todos />, show: true }] },
    { title: 'Qabul', items: [{ to: '/lidlar', label: 'Lidlar', icon: IconUserSearch, page: <Leads />, show: can('lidlar') }, { to: '/formalar', label: 'Formalar', icon: IconForms, page: <Forms />, one: <FormPage />, show: can('marketing') }] },
    {
      title: "O'quv",
      items: [
        { to: '/davomat', label: 'Davomat', icon: IconChecklist, page: <Journal />, tab: true, show: can('davomat') },
        { to: '/jadval', label: 'Jadval', icon: IconCalendarWeek, page: <Schedule />, tab: true, show: study },
        { to: '/guruhlar', label: me.teacher ? 'Guruhlarim' : 'Guruhlar', icon: IconSchool, page: <Groups />, one: <GroupPage />, tab: !can('davomat'), show: study },
        { to: '/oquvchilar', label: me.teacher ? "O'quvchilarim" : "O'quvchilar", icon: IconUsers, page: <Students />, one: <StudentPage />, tab: true, show: can('oquvchilar') },
        { to: '/qoldirganlar', label: 'Dars qoldirganlar', icon: IconUserOff, page: <Risks />, show: can('davomat') },
        { to: '/xabarlar', label: 'Xabarlar', icon: IconMessage2, page: <Letters />, show: can('xabarlar') },
      ],
    },
    {
      title: 'Moliya',
      items: [
        { to: '/tolovlar', label: "To'lovlar", icon: IconReceipt, page: <Payments />, show: can('tolovlar') },
        { to: '/qarzdorlar', label: 'Qarzdorlar', icon: IconUserDollar, page: <Debtors />, show: can('tolovlar') },
        { to: '/chegirmalar', label: 'Chegirmalar', icon: IconDiscount2, page: <Discounts />, show: can('tolovlar') },
        { to: '/kassa', label: 'Kassa', icon: IconCashRegister, page: <Till />, show: can('kassa') },
        { to: '/moliya', label: 'Kirim va chiqim', icon: IconArrowsExchange, page: <Finance />, show: can('moliya') },
        { to: '/maosh', label: me.teacher ? 'Maoshim' : 'Maosh', icon: IconWallet, page: me.teacher ? <WagePage /> : <Wages />, one: <WagePage />, show: can('maosh') },
      ],
    },
    {
      title: 'Sozlamalar',
      items: [
        { to: '/xodimlar', label: 'Xodimlar va rollar', icon: IconShieldCheck, page: <Staff />, show: me.owner },
        { to: '/sozlamalar', label: 'Markaz sozlamalari', icon: IconSettings, page: <Settings />, show: settings },
        { to: '/tarix', label: 'Tarix va kirishlar', icon: IconHistory, page: <History />, show: history },
        { to: '/arxiv', label: 'Arxiv', icon: IconArchive, page: <Archive />, show: settings || can('arxiv') },
      ],
    },
    { items: [
      { to: '/farzandlarim', label: 'Farzandlarim', icon: IconHeart, page: <FamilyHome full />, show: me.kids.length > 0 },
      { to: '/profil', label: 'Profilim', icon: IconUserCircle, page: <Profile />, show: true },
    ] },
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
          <Image src={logo} h={64} w="fit-content" className="logo" mx="auto" mb="lg" alt={name} />
          <ScrollArea flex={1} mr={-10} pr={10} scrollbarSize={6}>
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
          <Routes>
            {items.map((i) => <Route key={i.to} path={i.to} element={i.page} />)}
            {items.map((i) => i.one && <Route key={i.to} path={`${i.to}/:id`} element={i.one} />)}
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </AppShell.Main>
      </AppShell>
      <nav className="tabs" aria-label="Asosiy menyu">
        {tabs.map((i) => <Link key={i.to} to={i.to} className={`tab${on(i.to) ? ' active' : ''}`} aria-current={on(i.to) ? 'page' : undefined}><i.icon size={23} stroke={1.8} />{i.label.split(' ')[0].replace('Bosh', 'Asosiy').replace(/larim$/, 'lar')}</Link>)}
        {rest.length > 0 && <button type="button" className={`tab${rest.some((i) => on(i.to)) ? ' active' : ''}`} onClick={sheet.open}><IconGridDots size={23} stroke={1.8} />Yana</button>}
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

/** Forma havolasi kirmagan odamga ham ochiladi. */
export const App = () => <Routes><Route path="/f/:slug" element={<FormOpen />} /><Route path="*" element={<Inside />} /></Routes>;
function Inside() {
  const { data, error, refetch } = useMe(); const center = useCenter().data;
  useEffect(() => { if (center) document.title = `${center.name} CRM`; }, [center]);
  if (error instanceof HttpError && error.status === 401) return <Login />;
  if (!data) return <Center h="100dvh" p="md">{error ? <Fail text={error.message} retry={() => refetch()} /> : <Loader aria-label="Yuklanmoqda" />}</Center>;
  return data.must_change ? <NewPassword /> : <Shell />;
}
