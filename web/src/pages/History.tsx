// Amallar va kirishlar tarixi. Yozuvlarni hech kim, rahbar ham o'zgartira olmaydi.
import { Badge, Box, Button, Group as Row, Select, Tabs, Text, ThemeIcon } from '@mantine/core';
import { keepPreviousData } from '@tanstack/react-query';
import { IconArchive, IconArrowBackUp, IconDeviceDesktop, IconDeviceMobile, IconEdit, IconListDetails, IconLogin2, IconPlus, IconTrash } from '@tabler/icons-react';
import { endSession, type Kind, type LoginRow, type LoginsGadget, type LoginsHow, type LoginsState, useActions, useLogins } from '../api.gen';
import { deviceName, phoneText, useMine, useSave, when } from '../lib';
import { Day } from '../study';
import { Card, Empty, Fail, Head, Line, Load, Pages, Search, useQuery } from '../ui';

const KIND: Record<Kind, [string, string, typeof IconPlus]> = { add: ["Qo'shildi", 'green', IconPlus], edit: ["O'zgardi", 'brand', IconEdit], archive: ['Arxivlandi', 'gray', IconArchive], restore: ['Qaytarildi', 'violet', IconArrowBackUp], erase: ["O'chirildi", 'red', IconTrash] };
const F = { flex: '1 1 110px', maw: { sm: 190 } } as const;
function Filter({ label, name, data }: { label: string; name: string; data: string[] | { value: string; label: string }[] }) {
  const q = useQuery();
  return <Select {...F} aria-label={label} placeholder={label} clearable data={data} value={q.get(name) ?? null} onChange={(v) => q.put({ [name]: v, sahifa: null })} />;
}
/** Ikki kun orasi, ikkalasi ham kiradi. Biri bo'sh qolsa bo'ladi. */
function Dates() {
  const q = useQuery(); const [from, to] = [q.get('dan'), q.get('gacha')];
  return (
    <>
      <Box flex="1 1 150px" maw={{ sm: 190 }}><Day aria-label="Qaysi kundan" placeholder="Kundan" clearable value={from ?? ''} max={to} onChange={(dan) => q.put({ dan, sahifa: null })} /></Box>
      <Box flex="1 1 150px" maw={{ sm: 190 }}><Day aria-label="Qaysi kungacha" placeholder="Kungacha" clearable value={to ?? ''} min={from} onChange={(gacha) => q.put({ gacha, sahifa: null })} /></Box>
    </>
  );
}
const keep = { query: { placeholderData: keepPreviousData } };

function Actions() {
  const q = useQuery(); const list = useActions({ q: q.get('q'), who: q.get('kim'), kind: q.get('amal') as Kind | undefined, from: q.get('dan'), to: q.get('gacha'), page: q.page }, keep);
  return (
    <Card title="Amallar" hint={list.data && `${list.data.total} ta yozuv`}>
      <Row gap="sm" mb="sm">
        <Search placeholder="Ism, nom yoki qiymat" />
        <Filter label="Kim" name="kim" data={list.data?.people ?? []} />
        <Filter label="Amal" name="amal" data={Object.entries(KIND).map(([value, [label]]) => ({ value, label }))} />
        <Dates />
      </Row>
      <Load of={list}>{(d) => (
        <>
          {!d.rows.length && <Empty>Yozuv topilmadi</Empty>}
          {d.rows.map((a) => { const [label, color, I] = KIND[a.kind]; return <Line key={a.id} left={<ThemeIcon variant="light" size={36} radius="xl" color={color}><I size={17} /></ThemeIcon>} title={a.what} sub={<>{a.changes.map((x, i) => <Text key={i} size="sm" c="var(--mantine-color-text)">{x}</Text>)}{a.who}, {when(a.at)}</>} right={<Badge variant="light" tt="none" color={color} visibleFrom="sm">{label}</Badge>} />; })}
          <Pages total={d.pages} value={q.page} onChange={(n) => q.put({ sahifa: String(n) })} />
        </>
      )}</Load>
    </Card>
  );
}

function state(l: LoginRow): [string, string] {
  if (l.limited) return ['Vaqtincha yopilgan', 'red'];
  if (!l.ok) return ['Kira olmadi', 'red'];
  if (l.new_device) return ['Yangi qurilma', 'orange'];
  return l.session_id ? ['Hozir ochiq', 'green'] : ['Tugagan', 'gray'];
}
const STATES = [{ value: 'open', label: 'Hozir ochiq' }, { value: 'new', label: 'Yangi qurilma' }, { value: 'failed', label: 'Kira olmagan' }];
const GADGETS = [{ value: 'phone', label: 'Telefon yoki planshet' }, { value: 'computer', label: 'Kompyuter' }];
const HOWS = [{ value: 'password', label: 'Parol bilan' }, { value: 'telegram', label: 'Telegram orqali' }];
function Logins() {
  const { me } = useMine(); const save = useSave(); const q = useQuery();
  const list = useLogins({ q: q.get('q'), state: q.get('holat') as LoginsState, how: q.get('yoli') as LoginsHow, gadget: q.get('qurilma') as LoginsGadget, from: q.get('dan'), to: q.get('gacha'), page: q.page }, keep);
  return (
    <Card title="Kirishlar" hint={list.data && `${list.data.total} ta yozuv`}>
      <Row gap="sm" mb="sm">
        <Search placeholder="Ism, raqam, IP yoki qurilma" />
        <Filter label="Holat" name="holat" data={STATES} />
        <Filter label="Qurilma" name="qurilma" data={GADGETS} />
        <Filter label="Kirish yo'li" name="yoli" data={HOWS} />
        <Dates />
      </Row>
      <Fail text={save.error} />
      <Load of={list}>{(d) => (
        <>
          {!d.rows.length && <Empty>Kirish topilmadi</Empty>}
          {d.rows.map((l) => {
            const [label, color] = state(l); const I = /iPhone|Android|iPad/.test(l.agent) ? IconDeviceMobile : IconDeviceDesktop;
            return <Line key={l.id} left={<ThemeIcon variant="light" size={36} radius="xl" color={color}><I size={18} /></ThemeIcon>} title={l.who ?? "Noma'lum raqam"} sub={<>{l.phone && <>{phoneText(l.phone)}<br /></>}{l.telegram ? 'Telegram orqali' : 'Parol bilan'}, {deviceName(l.agent)}, IP {l.ip}<br />{when(l.at)}{l.device && <>, qurilma ID {l.device.slice(0, 8)}</>}{l.agent && <Text size="xs" ff="monospace" mt={4} style={{ overflowWrap: 'anywhere' }}>{l.agent}</Text>}</>}
              right={<><Badge variant="light" tt="none" color={color}>{label}</Badge>{l.session_id && me.owner && <Button mt={8} ml="auto" display="block" size="xs" variant="default" aria-label={`${l.who}: tizimdan chiqarish`} onClick={() => save.run(() => endSession(l.session_id!), `${l.who} tizimdan chiqarildi`)}>Chiqarish</Button>}</>} />;
          })}
          <Pages total={d.pages} value={q.page} onChange={(n) => q.put({ sahifa: String(n) })} />
        </>
      )}</Load>
    </Card>
  );
}

export default function History() {
  const q = useQuery(); const tab = q.get('bolim') === 'kirish' ? 'kirish' : 'amal';
  return (
    <>
      <Head title="Tarix va kirishlar" hint="Kim nima qildi, qaysi qurilmadan kirdi" />
      <Tabs value={tab} onChange={(v) => q.put({ bolim: v === 'kirish' ? v : null, q: null, kim: null, amal: null, holat: null, qurilma: null, yoli: null, dan: null, gacha: null, sahifa: null })} keepMounted={false}>
        <Tabs.List mb="md"><Tabs.Tab value="amal" leftSection={<IconListDetails size={17} />}>Amallar tarixi</Tabs.Tab><Tabs.Tab value="kirish" leftSection={<IconLogin2 size={17} />}>Kirishlar</Tabs.Tab></Tabs.List>
        <Tabs.Panel value="amal"><Actions /></Tabs.Panel>
        <Tabs.Panel value="kirish"><Logins /></Tabs.Panel>
      </Tabs>
    </>
  );
}
