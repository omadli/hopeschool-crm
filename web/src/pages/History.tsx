// Amallar va kirishlar tarixi. Yozuvlarni hech kim, rahbar ham o'zgartira olmaydi.
import { Badge, Button, Group as Row, SegmentedControl, Select, Text, ThemeIcon } from '@mantine/core';
import { keepPreviousData } from '@tanstack/react-query';
import { IconArchive, IconArrowBackUp, IconDeviceDesktop, IconDeviceMobile, IconEdit, IconPlus } from '@tabler/icons-react';
import { endSession, type Kind, type LoginRow, type LoginsState, useActions, useLogins } from '../api.gen';
import { deviceName, phoneText, useMine, useSave, when } from '../lib';
import { Card, Empty, Fail, Head, Line, Load, Pages, Search, useQuery } from '../ui';

const KIND: Record<Kind, [string, string, typeof IconPlus]> = { add: ["Qo'shildi", 'green', IconPlus], edit: ["O'zgardi", 'brand', IconEdit], archive: ['Arxivlandi', 'gray', IconArchive], restore: ['Qaytarildi', 'violet', IconArrowBackUp] };
const keep = { query: { placeholderData: keepPreviousData } };

function Actions() {
  const q = useQuery(); const list = useActions({ q: q.get('q'), who: q.get('kim'), kind: q.get('amal') as Kind | undefined, page: q.page }, keep);
  return (
    <Card title="Amallar" hint={list.data && `${list.data.total} ta yozuv`}>
      <Row gap="sm" mb="sm">
        <Search placeholder="Ism, nom yoki qiymat" />
        <Select flex="1 1 130px" maw={{ sm: 200 }} aria-label="Kim" placeholder="Kim" clearable data={list.data?.people ?? []} value={q.get('kim') ?? null} onChange={(kim) => q.put({ kim, sahifa: null })} />
        <Select flex="1 1 130px" maw={{ sm: 200 }} aria-label="Amal" placeholder="Amal" clearable data={Object.entries(KIND).map(([value, [label]]) => ({ value, label }))} value={q.get('amal') ?? null} onChange={(amal) => q.put({ amal, sahifa: null })} />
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
function Logins() {
  const { me } = useMine(); const save = useSave(); const q = useQuery();
  const list = useLogins({ q: q.get('q'), state: q.get('holat') as LoginsState, page: q.page }, keep);
  return (
    <Card title="Kirishlar" hint={list.data && `${list.data.total} ta yozuv`}>
      <Row gap="sm" mb="sm">
        <Search placeholder="Ism, raqam yoki IP" />
        <Select flex="1 1 130px" maw={{ sm: 200 }} aria-label="Holat" placeholder="Holat" clearable data={STATES} value={q.get('holat') ?? null} onChange={(holat) => q.put({ holat, sahifa: null })} />
      </Row>
      <Fail text={save.error} />
      <Load of={list}>{(d) => (
        <>
          {!d.rows.length && <Empty>Kirish topilmadi</Empty>}
          {d.rows.map((l) => {
            const [label, color] = state(l); const I = /iPhone|Android|iPad/.test(l.agent) ? IconDeviceMobile : IconDeviceDesktop;
            return <Line key={l.id} left={<ThemeIcon variant="light" size={36} radius="xl" color={color}><I size={18} /></ThemeIcon>} title={l.who ?? "Noma'lum raqam"} sub={<>{l.phone && <>{phoneText(l.phone)}<br /></>}{l.telegram && 'Telegram orqali, '}{deviceName(l.agent)}, IP {l.ip}<br />{when(l.at)}{l.device && <>, qurilma ID {l.device.slice(0, 8)}</>}</>}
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
      <SegmentedControl mb="md" w={{ base: '100%', sm: 'auto' }} aria-label="Bo'lim" value={tab} onChange={(v) => q.put({ bolim: v === 'kirish' ? v : null, q: null, kim: null, amal: null, holat: null, sahifa: null })} data={[{ value: 'amal', label: 'Amallar' }, { value: 'kirish', label: 'Kirishlar' }]} />
      {tab === 'kirish' ? <Logins key="k" /> : <Actions key="a" />}
    </>
  );
}
