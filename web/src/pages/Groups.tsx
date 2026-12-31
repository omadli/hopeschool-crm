import { ActionIcon, Button, Checkbox, Group as Row, Menu, NumberInput, Progress, Select, SimpleGrid, Stack, Text, TextInput } from '@mantine/core';
import { IconArchive, IconCalendarPlus, IconCalendarShare, IconCalendarX, IconChecklist, IconDots, IconEdit, IconMessage2, IconPlus, IconUserPlus, IconUsers } from '@tabler/icons-react';
import { useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { archiveGroup, createGroup, type GroupRow, type PlanRow, updateGroup, useBranches, useCourses, useSchedule, useTeachers } from '../api.gen';
import { addDays, dayText, daysText, num, today, useMine, useMyGroups, useSave } from '../lib';
import { blank, Day, PlanFields, planError, planOf } from '../study';
import { Ask, Card, Empty, Form, Head, Load, Search, Sheet, useQuery } from '../ui';
import { LetterSheet } from './Letters';
import { CancelSheet, ExtraSheet, MoveModal } from './Schedule';
import { StudentAdd, StudentTable } from './Students';

const planText = (p: PlanRow) => `${daysText(p.days)}, ${p.start}–${p.end}, ${p.room}`;

export function GroupForm({ g, onClose }: { g?: GroupRow; onClose: () => void }) {
  const save = useSave(); const { me } = useMine(); const go = useNavigate();
  const branches = (useBranches().data ?? []).filter((b) => !b.archived && (!me.branch_id || b.id === me.branch_id)); const courses = (useCourses().data ?? []).filter((c) => !c.archived || c.id === g?.course_id); const staff = useTeachers({ query: { enabled: !me.teacher } }).data ?? []; const teachers = me.teacher ? [{ id: me.id, name: me.name, teacher: true }] : staff;
  const [v, setV] = useState({ name: g?.name ?? '', course: g?.course_id ? String(g.course_id) : null, teacher: g ? String(g.teacher_id) : null, branch: g ? String(g.branch_id) : null, price: (g?.price ?? '') as number | string, capacity: (g?.capacity ?? 12) as number | string });
  const [plan, setPlan] = useState(g ? planOf(g) : blank(today())); const old = g && planOf(g);
  const moved = !!old && (['start', 'end', 'room_id'] as const).some((k) => old[k] !== plan[k]) || (!!old && old.days.join() !== plan.days.join());
  const dearer = !!g && v.price !== '' && Number(v.price) !== g.price; const [reprice, setReprice] = useState(false);
  const [since, setSince] = useState(addDays(today(), 1)); const branch = Number(v.branch ?? branches[0]?.id ?? 0);
  function submit() {
    if (!v.name.trim()) return save.setError('Guruh nomini yozing');
    if (!v.teacher) return save.setError("O'qituvchini tanlang");
    const bad = planError(plan); if (bad) return save.setError(bad);
    if (moved && !since) return save.setError('Yangi jadval qaysi kundan boshlanishini tanlang');
    if (v.price === '') return save.setError('Oylik narxini yozing');
    const form = { name: v.name, course_id: v.course ? Number(v.course) : null, branch_id: branch, teacher_id: Number(v.teacher), price: Number(v.price), capacity: Number(v.capacity) || 12, plan: moved ? { ...plan, from: since } : plan, reprice: dearer && reprice }; let id = g?.id ?? 0;
    save.run(async () => { if (g) await updateGroup(g.id, form); else id = await createGroup(form); }, 'Saqlandi', () => { onClose(); if (!g) go(`/guruhlar/${id}`); });
  }
  const people = (teacher: boolean) => teachers.filter((t) => t.teacher === teacher).map((t) => ({ value: String(t.id), label: t.name }));
  return (
    <Sheet opened onClose={onClose} title={g ? 'Guruhni tahrirlash' : "Guruh qo'shish"}>
      <Form save={save} submit={submit}>
        <TextInput label="Guruh nomi" placeholder="Masalan: Ingliz tili B1" data-autofocus withAsterisk value={v.name} onChange={(e) => setV({ ...v, name: e.currentTarget.value })} />
        {courses.length > 0 && <Select label="Kurs" placeholder="Tanlang" clearable data={courses.map((c) => ({ value: String(c.id), label: c.name }))} value={v.course} onChange={(course) => setV({ ...v, course, price: v.price === '' ? (courses.find((c) => String(c.id) === course)?.price ?? '') : v.price })} />}
        <Select label="O'qituvchi" placeholder="Tanlang" withAsterisk searchable allowDeselect={false} data={[{ group: "O'qituvchilar", items: people(true) }, { group: 'Boshqa xodimlar', items: people(false) }].filter((x) => x.items.length)} value={v.teacher} onChange={(teacher) => setV({ ...v, teacher })} />
        {!g && branches.length > 1 && <Select label="Filial" allowDeselect={false} data={branches.map((b) => ({ value: String(b.id), label: b.name }))} value={String(branch)} onChange={(x) => { setV({ ...v, branch: x }); setPlan({ ...plan, room_id: 0 }); }} />}
        <PlanFields value={plan} onChange={setPlan} branch={branch} />
        {!g && <Day label="Darslar qaysi kundan" value={plan.from} onChange={(from) => setPlan({ ...plan, from })} description="Oldin ochilgan guruh bo'lsa, o'tgan kunni tanlang" />}
        {moved && <Day label="Yangi jadval qaysi kundan" value={since} min={today()} onChange={setSince} description="Undan oldingi darslar o'zgarmaydi" />}
        <Row grow align="flex-start">
          <NumberInput label="Oylik narxi" placeholder="300 000" withAsterisk min={0} step={10_000} allowDecimal={false} thousandSeparator=" " suffix=" so'm" value={v.price} onChange={(price) => setV({ ...v, price })} />
          <NumberInput label="Nechta o'rin" min={1} max={200} allowDecimal={false} value={v.capacity} onChange={(capacity) => setV({ ...v, capacity })} />
        </Row>
        {dearer && <Checkbox label="Shu oyning hisobi ham yangi narxda" description="Belgilanmasa, yangi narx keyingi oydan boshlanadi" checked={reprice} onChange={(e) => setReprice(e.currentTarget.checked)} />}
      </Form>
    </Sheet>
  );
}

const KINDS = [['', 'Hammasi'], ['135', 'Toq kunlar'], ['246', 'Juft kunlar'], ['joy', "Bo'sh o'rin bor"]];
export default function Groups() {
  const { me, can } = useMine(); const { q: list } = useMyGroups(); const q = useQuery(); const [adding, setAdding] = useState(false);
  const branches = (useBranches().data ?? []).filter((b) => !b.archived); const teachers = useTeachers({ query: { enabled: !me.teacher } }).data ?? [];
  const kind = q.get('kun') ?? ''; const text = q.get('q')?.toLowerCase() ?? ''; const tid = q.get('oqituvchi'); const bid = q.get('filial');
  const shown = (list.data ?? []).filter((g) => !g.archived && (!tid || g.teacher_id === Number(tid)) && (!bid || g.branch_id === Number(bid)) && (!kind || (kind === 'joy' ? g.members < g.capacity : g.plan.days.join('') === kind)) && g.name.toLowerCase().includes(text));
  return (
    <>
      <Head title={me.teacher ? 'Guruhlarim' : 'Guruhlar'} hint={list.data && `${shown.length} ta`}>{can('guruhlar', 2) && <Button leftSection={<IconPlus size={18} />} onClick={() => setAdding(true)}>Guruh qo'shish</Button>}</Head>
      <Stack gap="sm" mb="md">
        <Row gap="sm">
          <Search placeholder="Guruh nomi" />
          {!me.teacher && <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="O'qituvchi" placeholder="O'qituvchi" clearable searchable data={teachers.filter((t) => list.data?.some((g) => g.teacher_id === t.id && !g.archived)).map((t) => ({ value: String(t.id), label: t.name }))} value={tid ?? null} onChange={(oqituvchi) => q.put({ oqituvchi })} />}
          {!me.teacher && !me.branch_id && branches.length > 1 && <Select flex="1 1 130px" maw={{ sm: 200 }} aria-label="Filial" placeholder="Filial" clearable data={branches.map((b) => ({ value: String(b.id), label: b.name }))} value={bid ?? null} onChange={(filial) => q.put({ filial })} />}
        </Row>
        <div className="pick">{KINDS.map(([k, label]) => <button key={k} type="button" className="chip" aria-pressed={kind === k} onClick={() => q.put({ kun: k })}>{label}</button>)}</div>
      </Stack>
      <Load of={list}>{(all) => (!shown.length ? <Card><Empty>{all.some((g) => !g.archived) ? 'Bunday guruh topilmadi' : "Hali guruh yo'q"}</Empty></Card> : (
        <div className="tilegrid">{shown.map((g) => (
          <Link key={g.id} to={`/guruhlar/${g.id}`} className="card group" style={{ borderTopColor: g.color }}>
            <Text fw={700} size="lg" style={{ overflowWrap: 'anywhere' }}>{g.name}</Text>
            <Text size="sm" c="dimmed" mt={4}>{planText(g.plan)}</Text>
            {!me.teacher && <Text size="sm" mt={4}>{g.teacher}</Text>}
            <Row justify="space-between" mt="md" mb={6}><Text size="sm" fw={600}>{g.members} / {g.capacity} o'quvchi</Text>{g.price != null && <Text size="sm" c="dimmed">{num(g.price)} so'm</Text>}</Row>
            <Progress value={Math.min(100, (g.members / g.capacity) * 100)} size="sm" radius="xl" color={g.members > g.capacity ? 'orange' : undefined} aria-label="Band o'rinlar" />
          </Link>))}</div>
      ))}</Load>
      {adding && <GroupForm onClose={() => setAdding(false)} />}
    </>
  );
}

export function GroupPage() {
  const id = Number(useParams().id); const { q, of } = useMyGroups(); const { can } = useMine(); const go = useNavigate(); const branches = useBranches().data ?? [];
  const [open, setOpen] = useState<'edit' | 'move' | 'cancel' | 'extra' | 'away' | 'add' | 'letter'>(); const close = () => setOpen(undefined); const now = today();
  const near = useSchedule({ from: now, to: addDays(now, 60), group: id }).data; const moves = (near?.lessons ?? []).filter((l) => l.moved);
  const others = [...(near?.lessons ?? []).filter((l) => l.extra).map((l) => ({ day: l.day, text: `Qo'shimcha dars: ${dayText(l.day)}, ${l.start}, ${l.room}` })), ...(near?.cancelled ?? []).map((l) => ({ day: l.day, text: `${dayText(l.day)} kungi dars bekor qilingan` }))].sort((a, b) => a.day.localeCompare(b.day));
  return (
    <Load of={q}>{() => {
      const g = of(id); if (!g) return <Card><Empty>Guruh topilmadi</Empty></Card>;
      const edits = can('guruhlar', 2); const live = !g.archived; const branch = branches.length > 1 && branches.find((b) => b.id === g.branch_id)?.name;
      const facts = [["O'qituvchi", g.teacher], ['Dars vaqti', `${daysText(g.plan.days)}, ${g.plan.start}–${g.plan.end}`], ['Xona', [g.plan.room, branch].filter(Boolean).join(', ')], ["O'quvchilar", `${g.members} / ${g.capacity}${g.trials ? `, ${g.trials} tasi sinovda` : ''}`], ...(g.price != null ? [['Oylik narxi', `${num(g.price)} so'm`]] : [])];
      return (
        <>
          <Head title={<GroupTagBig g={g} />} hint={g.archived ? 'Arxivda' : undefined}>
            {live && (edits || can('kochir') || can('xabarlar')) && <Menu position="bottom-end" width={220}>
              <Menu.Target><ActionIcon variant="default" size={38} aria-label="Amallar"><IconDots size={18} /></ActionIcon></Menu.Target>
              <Menu.Dropdown>
                {edits && <Menu.Item leftSection={<IconEdit size={17} />} onClick={() => setOpen('edit')}>Tahrirlash</Menu.Item>}
                {can('xabarlar') && <Menu.Item leftSection={<IconMessage2 size={17} />} onClick={() => setOpen('letter')}>Xabar yuborish</Menu.Item>}
                {can('kochir') && <Menu.Item leftSection={<IconCalendarShare size={17} />} onClick={() => setOpen('move')}>Darsni ko'chirish</Menu.Item>}
                {can('kochir') && <Menu.Item leftSection={<IconCalendarX size={17} />} onClick={() => setOpen('cancel')}>Darsni bekor qilish</Menu.Item>}
                {can('kochir') && <Menu.Item leftSection={<IconCalendarPlus size={17} />} onClick={() => setOpen('extra')}>Qo'shimcha dars</Menu.Item>}
                {edits && can('arxiv') && <Menu.Item leftSection={<IconArchive size={17} />} onClick={() => setOpen('away')}>Arxivga solish</Menu.Item>}
              </Menu.Dropdown>
            </Menu>}
            {live && can('davomat') && <Button component={Link} to={`/davomat?guruh=${g.id}`} variant="default" leftSection={<IconChecklist size={18} />}>Davomat</Button>}
            {live && can('oquvchilar', 2) && <Button leftSection={<IconUserPlus size={18} />} onClick={() => setOpen('add')}>O'quvchi qo'shish</Button>}
          </Head>
          <Stack>
            <Card>
              <SimpleGrid cols={{ base: 2, sm: 3, lg: 5 }}>{facts.map(([k, v]) => <div key={k}><Text size="xs" c="dimmed">{k}</Text><Text size="sm" fw={600}>{v}</Text></div>)}</SimpleGrid>
              {live && g.plan.from > now && <Text size="sm" className="note" mt="md">Darslar {dayText(g.plan.from)}dan boshlanadi</Text>}
              {live && g.next && <Text size="sm" className="note" mt="md">Yangi jadval {dayText(g.next.from)}dan: {planText(g.next)}</Text>}
              {live && moves.map((l) => <Text key={l.moved!.id} component={Link} to={`/jadval?kun=${l.day}`} size="sm" className="note" display="block" mt="md">{l.moved!.from === l.day ? `${dayText(l.day)} kungi dars: ${l.start}, ${l.room}` : `${dayText(l.moved!.from)} kungi dars ${dayText(l.day)}, ${l.start}ga ko'chirilgan`}</Text>)}
              {live && others.map((x) => <Text key={x.text} component={Link} to={`/jadval?kun=${x.day}`} size="sm" className="note" display="block" mt="md">{x.text}</Text>)}
            </Card>
            {can('oquvchilar') && <Card icon={IconUsers} title="O'quvchilar"><StudentTable filter={{ group: g.id, status: g.archived ? 'ketgan' : 'hozir' }} /></Card>}
          </Stack>
          {open === 'edit' && <GroupForm g={g} onClose={close} />}
          {open === 'move' && <MoveModal g={g} onClose={close} />}
          {open === 'cancel' && <CancelSheet g={g} onClose={close} />}
          {open === 'extra' && <ExtraSheet groups={[]} g={g} onClose={close} />}
          {open === 'letter' && <LetterSheet to={{ scope: 'guruhlar', ids: [g.id], name: g.name }} onClose={close} />}
          {open === 'add' && <StudentAdd groupId={g.id} onClose={close} />}
          {open === 'away' && <Ask name={g.name} text={`${g.members ? `${g.members} o'quvchining bu guruhdagi o'qishi bugun tugaydi. ` : ''}Tarixi saqlanadi, xohlagan payt o'quvchilari bilan qaytarasiz.`} run={() => archiveGroup(g.id, { archived: true })} onClose={close} onDone={() => go('/guruhlar')} />}
        </>
      );
    }}</Load>
  );
}
const GroupTagBig = ({ g }: { g: GroupRow }) => <Row gap="sm" component="span" wrap="nowrap"><span style={{ width: 14, height: 14, borderRadius: 5, background: g.color, flex: 'none' }} /><span style={{ overflowWrap: 'anywhere' }}>{g.name}</span></Row>;
