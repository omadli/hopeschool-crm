// Ota-ona va o'quvchi kabineti. Bitta so'rov hamma sahifaga yetadi.
import { ActionIcon, Badge, Button, Grid, Group as Row, RingProgress, Stack, Text } from '@mantine/core';
import { useLocalStorage } from '@mantine/hooks';
import { IconBook2, IconBrandTelegram, IconCalendarMonth, IconCash, IconChecklist, IconChevronLeft, IconChevronRight, IconClock, IconMessage, IconPhone, IconSchool, IconStar } from '@tabler/icons-react';
import { type ReactNode, useState } from 'react';
import { Came, type Family, type MarkRow, useCenter, useFamily, useFamilyLetters } from '../api.gen';
import { addDays, addMonths, dayText, DAYS, daysText, mean, monthText, nearDay, phoneText, share, time, useMine, weekday } from '../lib';
import { Photos } from '../photo';
import { Grade, GroupTag, MarkIcon } from '../study';
import { Card, Empty, Face, Head, Line, Load } from '../ui';
import { som } from './Money';

const stateOf = (m: Pick<MarkRow, 'came' | 'reason'>): [string, string] => (m.came === Came.keldi ? ['Keldi', 'in'] : m.came === Came.kechikdi ? ['Kechikib keldi', 'lt'] : m.reason ? [`Sababli: ${m.reason}`, 'exc'] : ['Kelmadi', 'out']);
const groupOf = (f: Family, id: number) => f.groups.find((g) => g.id === id)!;
const inMonth = (f: Family, m = f.today.slice(0, 7)) => f.marks.filter((x) => x.day.startsWith(m));
/** Oldinda turgan darslar: tugagani va davomati belgilangani chiqmaydi. */
const nextOf = (f: Family) => f.coming.filter((c) => c.day > f.today || (c.end > time() && !f.marks.some((m) => m.came && m.day === c.day && m.group_id === c.group_id)));

/** Sarlavha, farzandni almashtirish va tanlangan farzand ma'lumoti. */
function Page({ title, children }: { title: (first: string, parent: boolean) => string; children: (f: Family, id: number) => ReactNode }) {
  const { kids } = useMine().me; const [saved, pick] = useLocalStorage<number>({ key: 'farzand', getInitialValueInEffect: false });
  const kid = kids.find((k) => k.id === saved) ?? kids[0];
  if (!kid) return <Empty>Farzandingiz topilmadi. Markazga qo'ng'iroq qiling</Empty>;
  return (
    <>
      <Head title={title(kid.name.split(' ')[0], kid.parent)} hint={kids.length < 2 ? kid.name : undefined} />
      {kids.length > 1 && <div className="pick" style={{ marginBottom: 14 }}>{kids.map((k) => <button key={k.id} type="button" className="chip kid" aria-pressed={k.id === kid.id} onClick={() => pick(k.id)}><Face name={k.name} size={28} />{k.name}</button>)}</div>}
      <One key={kid.id} id={kid.id}>{(f) => children(f, kid.id)}</One>
    </>
  );
}
const One = ({ id, children }: { id: number; children: (f: Family) => ReactNode }) => <Load of={useFamily(id)}>{children}</Load>;

const Hero = ({ top, big, sub, right }: { top: ReactNode; big: ReactNode; sub?: ReactNode; right?: ReactNode }) => <Row className="hero" justify="space-between" wrap="nowrap" mb="md"><div style={{ minWidth: 0 }}><Text size="sm">{top}</Text><div className="big">{big}</div>{sub && <Text size="sm">{sub}</Text>}</div>{right}</Row>;

function Calendar({ f }: { f: Family }) {
  const now = f.today.slice(0, 7); const [month, setMonth] = useState(now); const first = `${month}-01`; const rank = ['out', 'exc', 'lt', 'in'];
  const days = Array.from({ length: 31 }, (_, i) => addDays(first, i)).filter((d) => d.startsWith(month)); const step = (n: number) => setMonth(addMonths(month, n));
  return (
    <Card icon={IconCalendarMonth} title={monthText(month)} right={<Row gap={6} wrap="nowrap"><ActionIcon variant="default" size={38} aria-label="Oldingi oy" disabled={month <= f.since.slice(0, 7)} onClick={() => step(-1)}><IconChevronLeft size={18} /></ActionIcon><ActionIcon variant="default" size={38} aria-label="Keyingi oy" disabled={month >= addMonths(now, 1)} onClick={() => step(1)}><IconChevronRight size={18} /></ActionIcon></Row>}>
      <div className="cal">
        {DAYS.map((d) => <div key={d} className="wd">{d}</div>)}
        {Array.from({ length: weekday(first) - 1 }, (_, i) => <div key={i} />)}
        {days.map((d) => {
          const own = f.marks.filter((m) => m.day === d && m.came); const plan = f.coming.filter((c) => c.day === d); const off = f.holidays.find((h) => h.from <= d && d <= h.to);
          const cls = own.length ? own.map((m) => stateOf(m)[1]).sort((a, b) => rank.indexOf(a) - rank.indexOf(b))[0] : plan.length ? 'plan' : off ? 'hol' : 'off';
          const text = own.length ? own.map((m) => `${groupOf(f, m.group_id).name}: ${stateOf(m)[0]}`).join(', ') : plan.length ? plan.map((c) => `${groupOf(f, c.group_id).name}, ${c.start}`).join(', ') : off?.name ?? "Dars yo'q";
          return <div key={d} className={`${cls}${d === f.today ? ' today' : ''}`} title={`${dayText(d)}. ${text}`} role="img" aria-label={`${dayText(d)}. ${text}`}>{Number(d.slice(8))}</div>;
        })}
      </div>
      <Row gap="md" mt="md" className="cal-key">{[['in', 'Keldi'], ['lt', 'Kechikdi'], ['exc', 'Sababli'], ['out', 'Kelmadi'], ['hol', 'Bayram'], ['plan', 'Dars bor']].map(([c, t]) => <Row key={c} gap={7}><i className={c} /><Text size="xs">{t}</Text></Row>)}</Row>
    </Card>
  );
}
function Coming({ f }: { f: Family }) {
  const list = nextOf(f).slice(0, 5);
  return <Card icon={IconClock} title="Yaqin darslar">{!list.length && <Empty>Yaqin kunlarda dars yo'q</Empty>}{list.map((c) => { const g = groupOf(f, c.group_id); return <Line key={c.group_id + c.day + c.start} title={<GroupTag g={g} />} sub={[g.teacher, c.room].filter(Boolean).join(', ')} right={<><Text size="sm" fw={600}>{c.start}</Text><Text size="xs" c="dimmed">{nearDay(c.day, f.today)}</Text></>} />; })}</Card>;
}
function Tasks({ f, limit }: { f: Family; limit: number }) {
  const [all, setAll] = useState(false); const list = all ? f.tasks : f.tasks.slice(0, limit);
  return (
    <Card icon={IconBook2} title="Uyga vazifa">
      {!list.length && <Empty>Vazifa yo'q</Empty>}
      {list.map((t) => <div key={`${t.group_id} ${t.day}`} className="line" style={{ display: 'block' }}><Row justify="space-between" gap="xs"><GroupTag g={groupOf(f, t.group_id)} /><Text size="xs" c="dimmed">{dayText(t.day)} darsida berilgan</Text></Row>{t.text && <Text size="sm" mt={6} style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{t.text}</Text>}<Photos list={t.photos} base="/api/family/photos" /></div>)}
      {list.length < f.tasks.length && <Button fullWidth variant="default" mt="sm" onClick={() => setAll(true)}>Oldingi vazifalar</Button>}
    </Card>
  );
}
function Grades({ f }: { f: Family }) {
  const [size, setSize] = useState(10); const list = f.marks.filter((m) => m.grade != null || m.remark);
  return (
    <Card icon={IconStar} title={f.parent ? "Baholar va o'qituvchi izohi" : 'Baholar'}>
      {!list.length && <Empty>Hali baho yo'q</Empty>}
      {list.slice(0, size).map((m) => <Line key={`${m.enroll_id} ${m.day}`} title={<GroupTag g={groupOf(f, m.group_id)} />} sub={<>{dayText(m.day)}{m.remark && <Text size="sm" c="bright" mt={3}>{m.remark}</Text>}</>} right={<Grade m={m} />} />)}
      {list.length > size && <Button fullWidth variant="default" mt="sm" onClick={() => setSize(size + 20)}>Yana ko'rsatish</Button>}
    </Card>
  );
}
function Groups({ f }: { f: Family }) {
  const list = f.groups.filter((g) => g.open);
  return <Card icon={IconSchool} title={list.length > 1 ? 'Guruhlar' : 'Guruh'}>{!list.length && <Empty>Hozir guruhda emas</Empty>}{list.map((g) => <Line key={g.id} left={<Face name={g.teacher} />} title={<GroupTag g={g} />} sub={<>O'qituvchi: {g.teacher}<br />{daysText(g.days)}, {g.start}–{g.end}</>} right={g.trial && <Badge variant="light" color="violet" tt="none">Sinov darsi</Badge>} />)}</Card>;
}
function Pay({ f }: { f: Family }) {
  // Yangilash paytida eski server bu maydonni bermasligi mumkin.
  if (!f.parent || !f.money) return null;
  return (
    <Card icon={IconCash} title="To'lov">
      {!f.money.length && <Empty>Hammasi to'langan</Empty>}
      {f.money.map((d) => <Line key={d.group_id} title={<GroupTag g={groupOf(f, d.group_id)} />} sub={<>{d.debt > 0 && <Text size="sm" c="red">Muddati o'tgan: {som(d.debt)}</Text>}{d.left > 0 && <Text size="sm">{d.due ? `${dayText(d.due)} gacha: ` : "To'lanadi: "}{som(d.left)}</Text>}</>} />)}
    </Card>
  );
}
/** Botga borgan xabarlar. Yo'q bo'lsa, karta ham chiqmaydi. */
function Letters({ id }: { id: number }) {
  const [all, setAll] = useState(false); const list = useFamilyLetters(id).data ?? [];
  if (!list.length) return null;
  return (
    <Card icon={IconMessage} title="Markazdan xabarlar">
      {(all ? list : list.slice(0, 2)).map((x) => <div key={x.id} className="line" style={{ display: 'block' }}><Row justify="space-between" gap="xs"><Text size="sm" fw={600}>{x.who}</Text><Text size="xs" c="dimmed">{x.at && dayText(new Date(Date.parse(x.at) + 5 * 36e5).toISOString().slice(0, 10))}</Text></Row><Text size="sm" mt={4} style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{x.text}</Text></div>)}
      {!all && list.length > 2 && <Button fullWidth variant="default" mt="sm" onClick={() => setAll(true)}>Oldingi xabarlar</Button>}
    </Card>
  );
}
function Contacts() {
  const c = useCenter().data; if (!c) return null;
  const call = (tel?: string) => tel && <Button key={tel} component="a" href={`tel:+998${tel}`} variant="default" leftSection={<IconPhone size={18} />}>{phoneText(tel)}</Button>;
  const link = (to: string | undefined, label: string) => to && <Button component="a" href={to} target="_blank" rel="noreferrer" variant="default" leftSection={<IconBrandTelegram size={18} />}>{label}</Button>;
  if (!c.phone && !c.channel && !c.group) return null;
  return <Card icon={IconPhone} title="Markaz bilan aloqa" hint={c.hours}><Stack gap="xs">{call(c.phone)}{call(c.phone2)}{link(c.channel, 'Telegram kanal')}{link(c.group, 'Telegram guruh')}</Stack></Card>;
}

/** full: xodimning "Farzandlarim" sahifasi, baholar ham shu yerda. */
export function FamilyHome({ full }: { full?: boolean }) {
  return (
    <Page title={(first, parent) => (full ? 'Farzandlarim' : parent ? 'Farzandim' : `Salom, ${first}!`)}>{(f, id) => {
      const next = nextOf(f)[0]; const now = f.marks.find((m) => m.day === f.today && m.came); const rate = share(inMonth(f));
      const soon = next && `${nearDay(next.day, f.today).toLowerCase()}, ${next.start}`;
      return (
        <>
          <Hero
            top={`Bugun, ${dayText(f.today)}`}
            big={now ? stateOf(now)[0] : next ? `Keyingi dars: ${soon}` : "Yaqin kunlarda dars yo'q"}
            sub={now ? <>{groupOf(f, now.group_id).name}{next && `. Keyingi dars: ${soon}`}</> : next && [groupOf(f, next.group_id).name, next.room].filter(Boolean).join(', ')}
            right={rate !== undefined && <Stack gap={0} align="center" flex="none"><RingProgress size={84} thickness={8} roundCaps rootColor="rgba(255,255,255,.25)" sections={[{ value: rate, color: '#fff' }]} label={<Text ta="center" fw={700}>{rate}%</Text>} role="img" aria-label={`Shu oy darslarning ${rate} foiziga kelgan`} /><Text size="xs">Shu oy davomat</Text></Stack>}
          />
          <Grid gap="md">
            <Grid.Col span={{ base: 12, md: 7 }}><Stack><Tasks f={f} limit={2} /><Letters id={id} /><Coming f={f} />{full && <Grades f={f} />}</Stack></Grid.Col>
            <Grid.Col span={{ base: 12, md: 5 }}><Stack><Pay f={f} /><Calendar f={f} /><Groups f={f} /><Contacts /></Stack></Grid.Col>
          </Grid>
        </>
      );
    }}</Page>
  );
}

export const FamilyAttendance = () => (
  <Page title={() => 'Davomat'}>{(f) => <Visits f={f} />}</Page>
);
function Visits({ f }: { f: Family }) {
  const [size, setSize] = useState(10); const list = f.marks.filter((m) => m.came); const now = inMonth(f).filter((m) => m.came); const came = now.filter((m) => m.came !== Came.kelmadi).length;
  return (
    <Grid gap="md">
      <Grid.Col span={{ base: 12, md: 5 }}><Calendar f={f} /></Grid.Col>
      <Grid.Col span={{ base: 12, md: 7 }}><Card icon={IconChecklist} title="Darslar" hint={now.length ? `Shu oy ${now.length} ta darsdan ${came} tasiga kelgan` : undefined}>
        {!list.length && <Empty>Hali davomat belgilanmagan</Empty>}
        {list.slice(0, size).map((m) => <Line key={`${m.enroll_id} ${m.day}`} left={<MarkIcon m={m} />} title={stateOf(m)[0]} sub={<GroupTag g={groupOf(f, m.group_id)} />} right={<Text size="sm">{dayText(m.day)}</Text>} />)}
        {list.length > size && <Button fullWidth variant="default" mt="sm" onClick={() => setSize(size + 20)}>Yana ko'rsatish</Button>}
      </Card></Grid.Col>
    </Grid>
  );
}

export const FamilyGrades = () => (
  <Page title={() => 'Baholar'}>{(f) => { const m = mean(inMonth(f)); return (
    <>
      <Hero top="Shu oy o'rtacha baho" big={m.text} sub={m.n ? `${m.n} ta baho` : "Shu oy hali baho yo'q"} />
      <Grid gap="md"><Grid.Col span={{ base: 12, md: 7 }}><Grades f={f} /></Grid.Col><Grid.Col span={{ base: 12, md: 5 }}><Tasks f={f} limit={5} /></Grid.Col></Grid>
    </>
  ); }}</Page>
);
