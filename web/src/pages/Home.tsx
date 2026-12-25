import { Badge, Box, SimpleGrid, Text, ThemeIcon } from '@mantine/core';
import { IconBell, IconCalendarEvent, IconCheck, IconChevronRight, IconPhoneCall, IconPhoto, IconRocket } from '@tabler/icons-react';
import { Link } from 'react-router';
import { useBranches, useCenter, usePeople, useRisks, useSchedule, useStudents, useTodos, useWaiting } from '../api.gen';
import { dayText, time, today, useMine, useMyGroups } from '../lib';
import { Card, Empty, Face, Head, Line, Load } from '../ui';
import { Streak } from '../study';
import { MoneyNow } from './Money';
import { Todo } from './Todos';

/** Tizimni ishga tushirish: bajarilgani o'zi belgilanadi, hammasi bo'lsa ro'yxat yo'qoladi. */
function Start() {
  const { me, can } = useMine(); const center = useCenter().data; const branches = useBranches().data; const people = usePeople({ query: { enabled: me.owner } }).data; const groups = useMyGroups().q.data; const kids = useStudents({}, { query: { enabled: can('oquvchilar') } }).data;
  if (!center || !branches || (me.owner && !people)) return null;
  const steps = [
    { to: '/sozlamalar', done: !!center.phone, title: "Markaz ma'lumotini to'ldiring", text: 'Telefon, ish vaqti, Telegram kanal va guruh' },
    { to: '/sozlamalar?bolim=filial', done: branches.some((b) => !b.archived && b.rooms.length), title: "Filiallarni qo'shing", text: "Nomi, manzili va xonalari" },
    ...(me.owner ? [{ to: '/xodimlar', done: people!.filter((p) => !p.archived).length > 1, title: "Xodimlarni qo'shing", text: "Har kimga o'z roli va paroli beriladi" }] : []),
    ...(groups ? [{ to: '/guruhlar', done: groups.length > 0, title: 'Guruhlarni oching', text: "O'qituvchi, dars kunlari va xona" }] : []),
    ...(kids ? [{ to: '/oquvchilar', done: kids.counts.all > 0, title: "O'quvchilarni qo'shing", text: "Bittalab yoki daftardan Excel orqali" }] : []),
  ];
  const left = steps.filter((s) => !s.done).length;
  if (!left) return null;
  return (
    <Card icon={IconRocket} title="Boshlash uchun" hint={`${left} ta ish qoldi`}>
      {steps.map((s) => (
        <Link key={s.to} to={s.to} className="rowlink">
          <ThemeIcon variant={s.done ? 'filled' : 'default'} color="green" radius="xl" size={30}>{s.done && <IconCheck size={17} aria-label="Bajarildi" />}</ThemeIcon>
          <div style={{ flex: 1 }}><Text size="sm" fw={600} td={s.done ? 'line-through' : undefined}>{s.title}</Text><Text size="xs" c="dimmed">{s.text}</Text></div>
          <IconChevronRight size={18} />
        </Link>
      ))}
    </Card>
  );
}

function Today() {
  const now = today(); const week = useSchedule({ from: now, to: now }); const { q, of } = useMyGroups(); const { me, can } = useMine(); const marks = can('davomat'); const off = week.data?.holidays[0];
  return (
    <Card icon={IconCalendarEvent} title="Bugungi darslar" hint={off ? `Bugun bayram: ${off.name}` : week.data && `${week.data.lessons.length} ta dars`} right={<Text component={Link} to="/jadval" size="sm" c="brand" fw={600}>Jadval</Text>}>
      <Load of={{ data: q.data && week.data, error: q.error ?? week.error, refetch: () => { q.refetch(); week.refetch(); } }}>{(d) => (d.lessons.length ? d.lessons.map((l) => { const g = of(l.group_id); return g && <Line key={g.id} to={marks ? `/davomat?guruh=${g.id}` : `/guruhlar/${g.id}`} left={<span style={{ width: 4, height: 34, borderRadius: 3, background: g.color, flex: 'none' }} />} title={g.name} sub={[l.room, !me.teacher && g.teacher].filter(Boolean).join(', ')} right={<><Text size="sm" fw={600}>{l.start}–{l.end}</Text>{marks && (l.marked || l.start <= time()) && <Badge size="sm" variant="light" tt="none" color={l.marked ? 'green' : 'yellow'}>{l.marked ? 'Davomat kiritilgan' : 'Davomat belgilanmagan'}</Badge>}</>} />; }) : <Empty>Bugun dars yo'q</Empty>)}</Load>
    </Card>
  );
}

function Missing() {
  const rows = useRisks().data?.rows.filter((x) => !x.contact) ?? []; const { of } = useMyGroups();
  if (!rows.length) return null;
  return (
    <Card icon={IconPhoneCall} title="Bog'lanish kerak" hint={`${rows.length} o'quvchi ketma-ket dars qoldirgan`} right={<Text component={Link} to="/qoldirganlar" size="sm" c="brand" fw={600}>Hammasi</Text>}>
      {rows.slice(0, 5).map((x) => <Line key={x.enroll_id} to={`/qoldirganlar?holat=kutmoqda&q=${encodeURIComponent(x.name)}`} left={<Face name={x.name} size={34} />} title={x.name} sub={of(x.group_id)?.name} right={<Streak n={x.streak} />} />)}
    </Card>
  );
}

function Due() {
  const rows = useTodos({ query: { refetchInterval: 60_000 } }).data?.mine.filter((x) => x.due) ?? [];
  if (!rows.length) return null;
  return <Card icon={IconBell} title="Eslatmalar" hint={`${rows.length} ta ish kutmoqda`} right={<Text component={Link} to="/eslatmalar" size="sm" c="brand" fw={600}>Hammasi</Text>}>{rows.slice(0, 5).map((x) => <Todo key={x.id} x={x} />)}</Card>;
}

/** Saqlangan, lekin ota-onalarga yuborilmagan lavhalar. */
function Waiting() {
  const rows = useWaiting().data ?? []; if (!rows.length) return null;
  return (
    <Card icon={IconPhoto} title="Darsdan lavhalar" hint="Ota-onalarga hali yuborilmagan, ko'rib chiqing">
      {rows.map((x) => <Line key={x.id} to={`/davomat?guruh=${x.group_id}&qism=lavha&kun=${x.day}`} title={x.group} sub={`${dayText(x.day)}, ${x.who}`} right={<Text size="sm" fw={600}>{x.count} ta</Text>} />)}
    </Card>
  );
}

export function Home() {
  const { me, can, study, settings } = useMine(); const branch = useBranches().data?.find((b) => b.id === me.branch_id);
  return (
    <>
      <Head title={`Salom, ${me.name.split(' ')[0]}!`} hint={[me.role, branch?.name].filter(Boolean).join(', ')} />
      {can('tolovlar') && <Box mb="md"><MoneyNow /></Box>}
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        <Due />
        {me.shares && can('davomat') && <Waiting />}
        {settings && <Start />}
        {study && <Today />}
        {can('davomat') && <Missing />}
      </SimpleGrid>
    </>
  );
}
