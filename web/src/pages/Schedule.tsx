// Jadval: hafta bo'yicha hamma darslar. Darsni ko'chirish, bekor qilish va qo'shimcha dars shu yerda.
import { ActionIcon, Button, Chip, CloseButton, Group as Row, SegmentedControl, Select, Stack, Text, TextInput } from '@mantine/core';
import { IconArrowBackUp, IconCalendarPlus, IconCalendarShare, IconCalendarX, IconChevronLeft, IconChevronRight, IconSchool } from '@tabler/icons-react';
import { keepPreviousData, useQuery as useRequest } from '@tanstack/react-query';
import { useState } from 'react';
import { useNavigate } from 'react-router';
import { addLesson, type Cancelled, cancelLessons, type GroupRow, type Lesson, type MoveCheck, type MoveItem, moveLessons, restoreLesson, type Schedule as Week, type Suggestion, undoMove, updatePlan, useBranches, useFreeDays, useSchedule, useSuggest, useTeachers } from '../api.gen';
import { addDays, DAYS, dayText, daysText, lasts, later, mondayOf, nearDay, today, useMine, useMyGroups, useSave, weekday } from '../lib';
import { Day, PlanFields, planError, planOf, Time, useRooms } from '../study';
import { Card, Empty, Fail, Form, Head, Load, Sheet, usePhone, useQuery } from '../ui';

const Why = ({ what = 'Yangi vaqt', ...p }: { what?: string; value: string; onChange: (v: string) => void }) => <TextInput label="Sababi (ixtiyoriy)" description={`${what} ota-ona, o'quvchi va o'qituvchiga botdan o'zi boradi. Sababi faqat xodimlarga ko'rinadi`} placeholder="Masalan: o'qituvchi kasal" maxLength={200} value={p.value} onChange={(e) => p.onChange(e.currentTarget.value)} />;
/** Server har tanlovdan keyin tekshiradi: bandlik saqlashdan oldin ko'rinadi. */
const useCheck = (g: GroupRow, items: MoveItem[], ready: boolean) => useRequest({ queryKey: ['tekshiruv', g.id, items], queryFn: () => moveLessons(g.id, { items, reason: '', dry: true }), enabled: ready && items.length > 0, staleTime: 0 });
/** Saqlashdan oldingi ogohlantirish: joy band yoki o'quvchining boshqa darsi bor. */
const Verdict = ({ got, quiet }: { got?: MoveCheck; quiet: boolean }) => <>
  {got?.error && !quiet && <Text size="sm" c="red.8" role="alert">{got.error}</Text>}
  {!got?.error && !!got?.kids && <Text size="sm" className="note">{got.kids} o'quvchining shu vaqtda boshqa guruhda darsi bor</Text>}
</>;
const complete = (s: Omit<MoveItem, 'from'>) => !!s.day && !!s.start && !!s.end && !!s.room_id;

/** Bitta dars. */
function One({ g, lessons: fresh, date, to, done }: { g: GroupRow; lessons: Lesson[]; date?: string; to?: string; done: () => void }) {
  const [lessons] = useState(fresh); // saqlangach ro'yxat oyna yopilguncha yangilanadi, ko'chgan dars unda bo'lmaydi
  const save = useSave(); const rooms = useRooms(g.branch_id); const now0 = today(); const start = (l: Lesson, day = ''): MoveItem => ({ from: l.day, day, start: l.start, end: l.end, room_id: l.room_id });
  const first = lessons.find((l) => l.day === date) ?? lessons.find((l) => l.day >= now0) ?? lessons.at(-1);
  const [s, setS] = useState(first && start(first, to)); const [reason, setReason] = useState('');
  const free = useFreeDays(g.id, { day: s?.from ?? now0, start: s?.start ?? '', end: s?.end ?? '', room_id: s?.room_id ?? 0 }, { query: { enabled: !!s && !!s.start && s.end > s.start, placeholderData: keepPreviousData } }).data ?? [];
  const check = useCheck(g, s ? [s] : [], !!s && complete(s)); const got = check.data?.[0];
  if (!s || !first) return <Text size="sm">Yaqin kunlarda ko'chiriladigan dars yo'q.</Text>;
  const now = lessons.find((l) => l.day === s.from)!; const put = (p: Partial<MoveItem>) => { save.setError(''); setS({ ...s, ...p }); };
  const submit = () => (!s.day ? save.setError('Yangi kunni tanlang') : !complete(s) ? save.setError("Vaqtni to'liq yozing") : save.run(() => moveLessons(g.id, { items: [s], reason, dry: false }), `${g.name}: ${dayText(s.day)}, soat ${s.start}ga ko'chirildi`, done));
  return (
    <Form save={save} submit={submit} label="Ko'chirish">
      {date ? <Text size="sm">Hozir: {nearDay(s.from).toLowerCase()}, {now.start}, {now.room}</Text>
        : <Select label="Qaysi dars" allowDeselect={false} data={lessons.map((l) => ({ value: l.day, label: `${nearDay(l.day)}, ${l.start}${l.day < now0 ? " (o'tib ketgan)" : ''}` }))} value={s.from} onChange={(v) => { save.setError(''); setS(start(lessons.find((l) => l.day === v)!)); }} />}
      <div>
        <Text size="sm" fw={500} mb={6}>Qaysi kunga</Text>
        {free.length > 0 && <Chip.Group value={s.day} onChange={(v) => put({ day: v as string })}><Row gap={6} mb="xs">{free.map((d) => <Chip key={d} value={d} size="sm">{nearDay(d)}</Chip>)}</Row></Chip.Group>}
        <Day aria-label="Yangi kun" min={now0} value={s.day} onChange={(day) => put({ day })} description={free.length ? "Yuqoridagi kunlarda o'qituvchi ham, xona ham bo'sh" : undefined} />
      </div>
      <Row grow align="flex-start"><Time label="Boshlanishi" value={s.start} onChange={(v) => put({ start: v })} /><Time label="Tugashi" value={s.end} onChange={(v) => put({ end: v })} /></Row>
      <Select label="Xona" allowDeselect={false} data={rooms} value={String(s.room_id)} onChange={(v) => put({ room_id: Number(v) })} />
      <Verdict got={got} quiet={!!save.error} />
      <Why value={reason} onChange={setReason} />
      <Text size="sm" c="dimmed">Faqat shu dars ko'chadi, oylik to'lov o'zgarmaydi.</Text>
    </Form>
  );
}

/** Muddat ichidagi hamma darslar: tizim har biriga bo'sh joy taklif qiladi. */
function Many({ g, date, done }: { g: GroupRow; date?: string; done: () => void }) {
  const first = date && date > today() ? date : today(); const [a, setA] = useState(first); const [b, setB] = useState(addDays(first, 6));
  const wrong = !a || !b ? 'Kunni tanlang' : b < a ? "Boshlanishidan keyin bo'lsin" : b > addDays(a, 59) ? "Ko'pi bilan 2 oy. Uzoqroq bo'lsa, «Doimiy»ni tanlang" : '';
  const tips = useSuggest(g.id, { from: a, to: b }, { query: { enabled: !wrong, staleTime: Infinity } });
  return (
    <Stack>
      <Row grow align="flex-start"><Day label="Qaysi kundan" min={today()} value={a} onChange={setA} /><Day label="Qaysi kungacha" min={today()} value={b} onChange={setB} error={wrong} /></Row>
      {!wrong && <Load of={tips}>{(d) => <Lines key={`${a}${b}`} g={g} tips={d} done={done} />}</Load>}
    </Stack>
  );
}
function Lines({ g, tips: fresh, done }: { g: GroupRow; tips: Suggestion[]; done: () => void }) {
  const [tips] = useState(fresh); const save = useSave(); const rooms = useRooms(g.branch_id); const [reason, setReason] = useState('');
  const [lines, setLines] = useState<MoveItem[]>(() => tips.map((t) => ({ ...(t.to ?? { ...t.now, day: '' }), from: t.now.day })));
  const ready = lines.every(complete); const check = useCheck(g, lines, ready); const errors = ready ? check.data?.map((c) => c.error) : lines.map((l) => (complete(l) ? null : "Bo'sh joy topilmadi, kun va vaqtni o'zingiz tanlang"));
  const put = (from: string, p: Partial<MoveItem>) => { save.setError(''); setLines(lines.map((l) => (l.from === from ? { ...l, ...p } : l))); };
  if (!lines.length) return <Text size="sm">Bu muddatda ko'chiriladigan dars yo'q.</Text>;
  const submit = () => { const bad = errors?.find(Boolean); return bad ? save.setError(bad) : save.run(() => moveLessons(g.id, { items: lines, reason, dry: false }), `${g.name}: ${lines.length} ta dars ko'chirildi`, done); };
  return (
    <Form save={save} submit={submit} label={`${lines.length} ta darsni ko'chirish`}>
      <Text size="sm">{lines.length} ta dars. Yangi vaqtni tizim taklif qildi, kerak bo'lsa o'zgartiring.</Text>
      {lines.map((l, i) => { const now = tips.find((t) => t.now.day === l.from)!.now; const e = errors?.[i]; return (
        <div key={l.from} className="moveline">
          <Row justify="space-between" wrap="nowrap" mb={6}><Text size="sm" fw={600}>{nearDay(l.from)}, {now.start}</Text><CloseButton size="md" aria-label={`${dayText(l.from)}: ko'chirilmasin`} title="Bu dars o'z vaqtida qoladi" onClick={() => setLines(lines.filter((x) => x !== l))} /></Row>
          <div className="movegrid">
            <Day aria-label={`${dayText(l.from)}: yangi kun`} min={today()} value={l.day} onChange={(day) => put(l.from, { day })} />
            <Time aria-label={`${dayText(l.from)}: yangi vaqt`} value={l.start} onChange={(v) => put(l.from, { start: v, end: v && later(v, lasts(now.start, now.end)) })} />
            <Select aria-label={`${dayText(l.from)}: xona`} allowDeselect={false} data={rooms} value={String(l.room_id)} onChange={(v) => put(l.from, { room_id: Number(v) })} />
          </div>
          <Text size="xs" mt={4} c={e ? 'red.8' : 'dimmed'}>{e ?? (l.day ? `${nearDay(l.day)}, ${l.start}–${l.end}` : '')}</Text>
        </div>); })}
      <Why value={reason} onChange={setReason} />
    </Form>
  );
}

/** Shu kundan boshlab guruhning doimiy jadvali. */
function Always({ g, date, done }: { g: GroupRow; date?: string; done: () => void }) {
  const save = useSave(); const tomorrow = addDays(today(), 1); const [p, setP] = useState({ ...planOf(g), from: date && date > tomorrow ? date : tomorrow });
  const submit = () => { const bad = p.from ? planError(p) : 'Kunni tanlang'; return bad ? save.setError(bad) : save.run(() => updatePlan(g.id, p), `${g.name}: yangi jadval ${dayText(p.from)}dan`, done); };
  return (
    <Form save={save} submit={submit} label="Jadvalni o'zgartirish">
      <Text size="sm">Hozir: {daysText(g.plan.days).toLowerCase()}, {g.plan.start}–{g.plan.end}, {g.plan.room}</Text>
      <Day label="Qaysi kundan boshlab" min={today()} value={p.from} onChange={(from) => setP({ ...p, from })} />
      <PlanFields value={p} onChange={(x) => { save.setError(''); setP(x); }} branch={g.branch_id} />
      <Text size="sm" c="dimmed">Oldingi darslar va oylik to'lov o'zgarmaydi. Yangi jadval ota-ona, o'quvchi va o'qituvchiga botdan o'zi boradi.</Text>
    </Form>
  );
}

const KINDS = [{ value: 'one', label: 'Bitta dars' }, { value: 'many', label: 'Bir necha dars' }, { value: 'always', label: 'Doimiy' }];
/** Guruhning yaqin darslari. Uzoqroq kundagi dars bosilgan bo'lsa ham ro'yxatga tushadi. */
const useNear = (id: number, date?: string) => { const now = today(); const far = date && date > addDays(now, 45); return useSchedule({ from: far ? date : addDays(now, -14), to: far ? date : addDays(now, 45), group: id }); };
export function MoveModal({ g, date, to, onClose }: { g: GroupRow; date?: string; to?: string; onClose: () => void }) {
  const { can } = useMine(); const [kind, setKind] = useState('one'); const near = useNear(g.id, date);
  return (
    <Sheet opened onClose={onClose} title={`${g.name}: darsni ko'chirish`}>
      <SegmentedControl fullWidth mb="md" aria-label="Nimani ko'chirish" value={kind} onChange={setKind} data={can('guruhlar', 2) ? KINDS : KINDS.slice(0, 2)} />
      {kind === 'one' ? <Load of={near}>{(d) => <One g={g} lessons={d.lessons.filter((l) => l.can_move)} date={date} to={to} done={onClose} />}</Load> : kind === 'many' ? <Many g={g} date={date} done={onClose} /> : <Always g={g} date={date} done={onClose} />}
    </Sheet>
  );
}

/** Bitta yoki bir nechta darsni bekor qilish. */
export function CancelSheet({ g, date, onClose }: { g: GroupRow; date?: string; onClose: () => void }) {
  const near = useNear(g.id, date); const save = useSave(); const [days, setDays] = useState<string[]>(date ? [date] : []); const [all, setAll] = useState(false); const [reason, setReason] = useState(''); const now = today();
  const submit = () => (days.length ? save.run(() => cancelLessons(g.id, { days, reason }), `${g.name}: ${days.length > 1 ? `${days.length} ta dars` : `${dayText(days[0])} kungi dars`} bekor qilindi`, onClose) : save.setError('Darsni tanlang'));
  return (
    <Sheet opened onClose={onClose} title={`${g.name}: darsni bekor qilish`}>
      <Load of={near}>{(d) => { const list = d.lessons.filter((l) => l.can_move && (l.day >= now || l.day === date)); const shown = all ? list : list.filter((l, i) => i < 6 || days.includes(l.day)); return !list.length ? <Text size="sm">Yaqin kunlarda dars yo'q.</Text> : (
        <Form save={save} submit={submit} label={days.length > 1 ? `${days.length} ta darsni bekor qilish` : 'Darsni bekor qilish'}>
          <div>
            <Text size="sm" fw={500} mb={6}>Qaysi darslar bo'lmaydi</Text>
            <Chip.Group multiple value={days} onChange={(v) => { save.setError(''); setDays(v); }}><Row gap={6}>{shown.map((l) => <Chip key={l.day} value={l.day} size="sm">{nearDay(l.day)}</Chip>)}</Row></Chip.Group>
            {shown.length < list.length && <Button variant="default" size="xs" mt="xs" onClick={() => setAll(true)}>Keyingi darslar</Button>}
          </div>
          <Why what="Dars bo'lmasligi" value={reason} onChange={setReason} />
          <Text size="sm" c="dimmed">Oylik to'lov o'zgarmaydi. Dars boshqa kuni o'tilsa, bekor qilmay «Ko'chirish»ni tanlang.</Text>
        </Form>); }}</Load>
    </Sheet>
  );
}

/** Jadvaldan tashqari bitta dars. */
export function ExtraSheet({ groups, g: given, onClose }: { groups: GroupRow[]; g?: GroupRow; onClose: () => void }) {
  const [id, setId] = useState(given?.id); const g = given ?? groups.find((x) => x.id === id);
  return (
    <Sheet opened onClose={onClose} title={given ? `${given.name}: qo'shimcha dars` : "Qo'shimcha dars"}>
      <Stack>
        {!given && <Select label="Guruh" placeholder="Tanlang" searchable nothingFoundMessage="Topilmadi" allowDeselect={false} data={groups.map((x) => ({ value: String(x.id), label: x.name }))} value={id ? String(id) : null} onChange={(v) => setId(Number(v))} />}
        {g && <Extra key={g.id} g={g} done={onClose} />}
      </Stack>
    </Sheet>
  );
}
function Extra({ g, done }: { g: GroupRow; done: () => void }) {
  const save = useSave(); const rooms = useRooms(g.branch_id); const [reason, setReason] = useState(''); const [s, setS] = useState({ day: '', start: g.plan.start, end: g.plan.end, room_id: g.plan.room_id });
  const put = (p: Partial<typeof s>) => { save.setError(''); setS({ ...s, ...p }); }; const ready = complete(s) && s.end > s.start;
  const free = useFreeDays(g.id, { start: s.start, end: s.end, room_id: s.room_id }, { query: { enabled: !!s.start && s.end > s.start, placeholderData: keepPreviousData } }).data ?? [];
  const check = useRequest({ queryKey: ['tekshiruv', g.id, s], queryFn: () => addLesson(g.id, { ...s, reason: '', dry: true }), enabled: ready, staleTime: 0 });
  const submit = () => (!s.day ? save.setError('Kunni tanlang') : !complete(s) ? save.setError("Vaqtni to'liq yozing") : save.run(() => addLesson(g.id, { ...s, reason, dry: false }), `${g.name}: ${dayText(s.day)}, soat ${s.start}ga dars qo'yildi`, done));
  return (
    <Form save={save} submit={submit} label="Dars qo'yish">
      <div>
        <Text size="sm" fw={500} mb={6}>Qaysi kunga</Text>
        {free.length > 0 && <Chip.Group value={s.day} onChange={(v) => put({ day: v as string })}><Row gap={6} mb="xs">{free.map((d) => <Chip key={d} value={d} size="sm">{nearDay(d)}</Chip>)}</Row></Chip.Group>}
        <Day aria-label="Dars kuni" min={today()} value={s.day} onChange={(day) => put({ day })} description={free.length ? "Yuqoridagi kunlarda o'qituvchi ham, xona ham bo'sh" : undefined} />
      </div>
      <Row grow align="flex-start"><Time label="Boshlanishi" value={s.start} onChange={(v) => put({ start: v })} /><Time label="Tugashi" value={s.end} onChange={(v) => put({ end: v })} /></Row>
      <Select label="Xona" allowDeselect={false} data={rooms} value={String(s.room_id)} onChange={(v) => put({ room_id: Number(v) })} />
      <Verdict got={ready ? check.data : undefined} quiet={!!save.error} />
      <Why what="Dars kuni va vaqti" value={reason} onChange={setReason} />
      <Text size="sm" c="dimmed">Oylik to'lov o'zgarmaydi.</Text>
    </Form>
  );
}

function Grid({ monday, week, first, pick, open, move, of }: { monday: string; week: Week; first: string; pick: (l: Lesson) => void; open: (x: Cancelled) => void; move?: (l: Lesson, to: string) => void; of: (id: number) => GroupRow | undefined }) {
  const phone = usePhone(); const [over, setOver] = useState<string>(); const [day, setDay] = useState(String(weekday(first)));
  const slots = (i: number) => {
    const date = addDays(monday, i); const off = week.holidays.find((h) => h.from <= date && date <= h.to); const list = week.lessons.filter((l) => l.day === date); const gone = week.gone.filter((x) => x.day === date); const none = week.cancelled.filter((x) => x.day === date);
    return <>
      {off && <div className="slot off">{off.name}</div>}
      {list.map((l) => { const g = of(l.group_id)!; return (
        <button key={l.group_id} type="button" className="slot" style={{ borderLeftColor: g.color }} draggable={!!move && l.can_move} onDragStart={(e) => e.dataTransfer.setData('text/plain', `${l.group_id}|${date}`)} onClick={() => pick(l)}>
          <b>{g.name}</b><span>{l.start}–{l.end}</span><span>{l.room}</span><span>{g.teacher}</span>{l.moved && <span className="moved">{l.moved.from === date ? "Vaqti o'zgargan" : `${dayText(l.moved.from)}dan ko'chgan`}</span>}{l.extra && <span className="moved">Qo'shimcha dars</span>}
        </button>); })}
      {gone.map((x) => <div key={`k${x.group_id}`} className="slot gone"><b>{of(x.group_id)!.name}</b><span>{dayText(x.to)}ga ko'chdi</span></div>)}
      {none.map((x) => <button key={`b${x.id}`} type="button" className="slot gone" onClick={() => open(x)}><b>{of(x.group_id)!.name}</b><span>{x.start}–{x.end}</span><span>Bekor qilingan</span></button>)}
      {phone && !off && !list.length && !gone.length && !none.length && <Empty>Dars yo'q</Empty>}
    </>;
  };
  if (phone) return <Stack gap={8}><SegmentedControl fullWidth size="sm" aria-label="Kun" value={day} onChange={setDay} data={DAYS.map((d, i) => ({ value: String(i + 1), label: <span className="wd">{d}<b>{Number(addDays(monday, i).slice(8))}</b></span> }))} />{slots(Number(day) - 1)}</Stack>;
  return (
    <div style={{ overflowX: 'auto' }}><div className="week">
      {DAYS.map((d, i) => { const date = addDays(monday, i); const now = date === week.today; return (
        <Stack key={d} gap={8} className="wday" data-over={over === date || undefined} onDragOver={move && ((e) => { e.preventDefault(); setOver(date); })} onDragLeave={() => setOver(undefined)}
          onDrop={move && ((e) => { e.preventDefault(); setOver(undefined); const [id, from] = e.dataTransfer.getData('text/plain').split('|'); const l = week.lessons.find((x) => x.group_id === Number(id) && x.day === from); if (l && from !== date) move(l, date); })}>
          <Text ta="center" size="sm" fw={now ? 700 : 500} c={now ? 'brand' : 'dimmed'} aria-current={now ? 'date' : undefined}>{d}, {Number(date.slice(8))}</Text>{slots(i)}
        </Stack>); })}
    </div></div>
  );
}

export default function Schedule() {
  const { me, can } = useMine(); const phone = usePhone(); const q = useQuery(); const go = useNavigate(); const { q: groups, of, live } = useMyGroups(); const save = useSave(); const edits = can('kochir');
  const [picked, setPicked] = useState<Lesson>(); const [none, setNone] = useState<Cancelled>(); const [sheet, setSheet] = useState<{ kind: 'cancel' | 'extra'; g?: GroupRow; date?: string }>(); const [move, setMove] = useState<{ l: Lesson; to?: string }>(); const now = today();
  const day = /^\d{4}-\d\d-\d\d$/.test(q.get('kun') ?? '') ? q.get('kun')! : now; const monday = mondayOf(day); const sunday = addDays(monday, 6);
  const teachers = useTeachers({ query: { enabled: !me.teacher } }).data ?? []; const branches = (useBranches().data ?? []).filter((b) => !b.archived); const tid = q.get('oqituvchi'); const bid = q.get('filial');
  const week = useSchedule({ from: monday, to: sunday }, { query: { placeholderData: keepPreviousData } });
  const mine = (id: number) => { const g = of(id); return !!g && (!tid || g.teacher_id === Number(tid)) && (!bid || g.branch_id === Number(bid)); };
  const close = () => { setPicked(undefined); setNone(undefined); save.setError(''); }; const g = picked && of(picked.group_id); const m = picked?.moved;
  const both = { data: groups.data && week.data, error: groups.error ?? week.error, refetch: () => { groups.refetch(); week.refetch(); } };
  return (
    <>
      <Head title="Jadval" hint={!edits ? 'Haftalik darslar' : phone ? "O'zgartirish uchun darsni bosing" : "O'zgartirish uchun darsni bosing, ko'chirish uchun boshqa kunga suring"}>
        {!me.teacher && <Select flex={{ base: '1 1 130px', xs: 'none' }} w={{ xs: 210 }} aria-label="O'qituvchi" placeholder="O'qituvchi" clearable searchable data={teachers.filter((t) => live.some((x) => x.teacher_id === t.id)).map((t) => ({ value: String(t.id), label: t.name }))} value={tid ?? null} onChange={(v) => q.put({ oqituvchi: v })} />}
        {!me.teacher && !me.branch_id && branches.length > 1 && <Select flex={{ base: '1 1 130px', xs: 'none' }} w={{ xs: 180 }} aria-label="Filial" placeholder="Filial" clearable data={branches.map((b) => ({ value: String(b.id), label: b.name }))} value={bid ?? null} onChange={(v) => q.put({ filial: v })} />}
        {edits && live.length > 0 && <Button leftSection={<IconCalendarPlus size={18} />} onClick={() => setSheet({ kind: 'extra' })}>Qo'shimcha dars</Button>}
      </Head>
      <Card>
        <Row justify="space-between" mb="md" gap="xs">
          <Row gap={6} wrap="nowrap" justify="space-between" w={{ base: '100%', sm: 'auto' }}><ActionIcon variant="default" size={40} aria-label="Oldingi hafta" onClick={() => q.put({ kun: addDays(monday, -7) })}><IconChevronLeft size={18} /></ActionIcon><Text fw={600} miw={{ base: 0, sm: 210 }} ta="center">{dayText(monday)} – {dayText(sunday)}</Text><ActionIcon variant="default" size={40} aria-label="Keyingi hafta" onClick={() => q.put({ kun: addDays(monday, 7) })}><IconChevronRight size={18} /></ActionIcon></Row>
          {monday !== mondayOf(now) && <Button variant="default" fullWidth={phone} onClick={() => q.put({ kun: null })}>Shu hafta</Button>}
        </Row>
        <Load of={both}>{(d) => (!live.length ? <Empty>Hali guruh yo'q</Empty> : <Grid key={monday} monday={monday} first={day} of={of} week={{ ...d, lessons: d.lessons.filter((l) => mine(l.group_id)), gone: d.gone.filter((l) => mine(l.group_id)), cancelled: d.cancelled.filter((l) => mine(l.group_id)) }} pick={setPicked} open={setNone} move={edits ? (l, to) => setMove({ l, to }) : undefined} />)}</Load>
      </Card>
      {picked && g && !move && !sheet && <Sheet opened onClose={close} title={g.name}><Stack>
        <Text size="sm">{nearDay(picked.day)}, {picked.start}–{picked.end}, {picked.room}. {g.teacher}</Text>
        {m && <Text size="sm" className="note">{m.from === picked.day ? "Shu kunning vaqti yoki xonasi o'zgartirilgan" : `${dayText(m.from)} kungi dars shu kunga ko'chirilgan`}{m.reason ? `. Sababi: ${m.reason}` : ''}. {m.who}</Text>}
        {picked.extra && <Text size="sm" className="note">Jadvaldan tashqari dars{picked.extra.reason ? `. Sababi: ${picked.extra.reason}` : ''}. {picked.extra.who}</Text>}
        <Fail text={save.error} />
        {edits && picked.can_move && <Button size="md" leftSection={<IconCalendarShare size={18} />} onClick={() => setMove({ l: picked })}>Ko'chirish</Button>}
        {edits && picked.can_move && <Button size="md" variant="default" leftSection={<IconCalendarX size={18} />} onClick={() => setSheet({ kind: 'cancel', g, date: picked.day })}>Bekor qilish</Button>}
        {edits && picked.can_move && m && (m.stuck ? <Text size="sm" c="dimmed">O'z vaqtiga qaytarib bo'lmaydi. {m.stuck}.</Text> : <Button size="md" variant="default" loading={save.busy} onClick={() => save.run(() => undoMove(m.id), `${g.name}: dars o'z vaqtida`, close)}>O'z vaqtiga qaytarish</Button>)}
        <Button size="md" variant="default" leftSection={<IconSchool size={18} />} onClick={() => go(`/guruhlar/${g.id}`)}>Guruh sahifasi</Button>
      </Stack></Sheet>}
      {none && !sheet && <Sheet opened onClose={close} title={of(none.group_id)!.name}><Stack>
        <Text size="sm" className="note">{nearDay(none.day)}, {none.start}–{none.end}. Dars bekor qilingan{none.reason ? `. Sababi: ${none.reason}` : ''}. {none.who}</Text>
        <Fail text={save.error} />
        {edits && (none.stuck ? <Text size="sm" c="dimmed">Tiklab bo'lmaydi. {none.stuck}.</Text> : <Button size="md" leftSection={<IconArrowBackUp size={18} />} loading={save.busy} onClick={() => save.run(() => restoreLesson(none.id), `${of(none.group_id)!.name}: dars tiklandi`, close)}>Darsni tiklash</Button>)}
        {edits && <Button size="md" variant="default" leftSection={<IconCalendarPlus size={18} />} onClick={() => setSheet({ kind: 'extra', g: of(none.group_id) })}>O'rniga boshqa kun dars qo'yish</Button>}
      </Stack></Sheet>}
      {sheet?.kind === 'cancel' && <CancelSheet g={sheet.g!} date={sheet.date} onClose={() => { setSheet(undefined); close(); }} />}
      {sheet?.kind === 'extra' && <ExtraSheet groups={live} g={sheet.g} onClose={() => { setSheet(undefined); close(); }} />}
      {move && of(move.l.group_id) && <MoveModal g={of(move.l.group_id)!} date={move.l.day} to={move.to} onClose={() => { setMove(undefined); close(); }} />}
    </>
  );
}
