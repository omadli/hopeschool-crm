// Lidlar: arizadan o'quvchigacha. Bosqich, manba, teg va sabablar Sozlamalardagi ro'yxatlardan keladi.
import { ActionIcon, Alert, Badge, Button, Checkbox, Group as Row, Indicator, Menu, MultiSelect, Popover, SegmentedControl, Select, Stack, Table, Text, Textarea, TextInput } from '@mantine/core';
import { IconChartBar, IconDots, IconDownload, IconFilter, IconLayoutKanban, IconPlus, IconTable, IconX } from '@tabler/icons-react';
import { keepPreviousData, useQuery as useRequest } from '@tanstack/react-query';
import { type DragEvent, useState } from 'react';
import { createLead, type ItemRow, joinLead, leadLookup, type LeadForm, type LeadRow, leads, LeadsState, type List, lookup, manyLeads, ManyWhat, moveLead, type TodoPerson, updateLead, useBranches, useCourses, useLeadOne, useLeads, useLists } from '../api.gen';
import { dayText, daysText, nearDay, phoneText, useMine, useMyGroups, ok, today, useSave, when } from '../lib';
import { GroupTag } from '../study';
import { Card, Empty, Face, Fail, Form, Head, Line, Load, Pages, Phone, Search, Sheet, usePhone, useQuery } from '../ui';
import { LeadCard } from './LeadCard';
import { LeadStats, period, SPANS } from './LeadStats';

/** Ro'yxat elementlari: ishlatilayotganlari va id bo'yicha topish (arxivdagisi ham). */
export function useItems() {
  const all = useLists().data ?? [];
  return { all, live: (list: List) => all.filter((x) => x.list === list && !x.archived), of: (id?: number | null) => all.find((x) => x.id === id) };
}
export const Mark = ({ x, size = 'md' }: { x?: ItemRow; size?: string }) => (x ? <Badge variant="light" tt="none" size={size} color={x.color ?? 'gray'}>{x.name}</Badge> : null);

export const daysIn = (l: LeadRow) => Math.floor((Date.now() - Date.parse(l.stage_at)) / 864e5);
export const closed = (stage?: ItemRow) => stage?.key === 'student' || stage?.key === 'rejected';
export const late = (l: LeadRow, stage?: ItemRow) => !closed(stage) && !!stage?.value && daysIn(l) >= stage.value;
const stayed = (l: LeadRow) => (daysIn(l) ? `${daysIn(l)} kundan beri` : 'Bugun tushgan');
export const formOf = (l: LeadRow): LeadForm => ({ name: l.name, phone: l.phone ?? '', parent_name: l.parent_name, parent_phone: l.parent_phone ?? '', course_id: l.course_id, branch_id: l.branch_id, source_id: l.source_id, staff_id: l.staff_id, tags: l.tags, note: l.note });

export type Act = { kind: 'join' | 'reject' | 'edit'; lead: LeadRow; trial?: boolean };
/** Ba'zi bosqichlar savol so'raydi: qaysi guruh, nima sabab. */
export function useMove(ask: (a: Act) => void) {
  const save = useSave();
  const move = (l: LeadRow, to: ItemRow) => {
    if (to.id === l.stage_id) return;
    if (to.key === 'trial' || to.key === 'student') return ask({ kind: 'join', lead: l, trial: to.key === 'trial' });
    if (to.key === 'rejected') return ask({ kind: 'reject', lead: l });
    save.run(() => moveLead(l.id, { stage_id: to.id }), `${l.name}: ${to.name}`);
  };
  return { save, move };
}

const Chips = ({ label, list, value, onPick }: { label: string; list: ItemRow[]; value?: number; onPick: (id: number) => void }) => (
  <div role="group" aria-label={label}><Text size="sm" fw={500} mb={6}>{label}</Text><Row gap={8}>{list.map((x) => <button key={x.id} type="button" className="chip" aria-pressed={x.id === value} onClick={() => onPick(x.id)}>{x.name}</button>)}</Row></div>
);

export function LeadSheet({ lead, people, onOpen, onClose }: { lead?: LeadRow; people: TodoPerson[]; onOpen?: (id: number) => void; onClose: () => void }) {
  const { me, can } = useMine(); const items = useItems(); const courses = useCourses().data ?? []; const branches = useBranches().data ?? []; const save = useSave();
  const [v, setV] = useState<LeadForm>(lead ? formOf(lead) : { name: '', phone: '', parent_name: '', parent_phone: '', course_id: null, branch_id: me.branch_id ?? null, source_id: 0, staff_id: people.some((p) => p.id === me.id) ? me.id : null, tags: [], note: '' });
  const put = (p: Partial<LeadForm>) => { save.setError(''); setV({ ...v, ...p }); };
  const phones = !lead || can('telefon'); const full = !lead && v.phone.length === 9;
  const twins = useRequest({ queryKey: ['lead-lookup', v.phone], queryFn: () => leadLookup({ phone: v.phone }), enabled: full, staleTime: 0 }).data ?? [];
  const kids = useRequest({ queryKey: ['lookup', v.phone], queryFn: () => lookup({ phone: v.phone }), enabled: full && can('oquvchilar', 2), staleTime: 0 }).data ?? [];
  const pick = (list: { id: number; name: string; archived: boolean }[], old?: number | null) => list.filter((x) => !x.archived || x.id === old).map((x) => ({ value: String(x.id), label: x.name }));
  const submit = () => {
    if (phones && v.phone.length < 9) return save.setError("Raqamni to'liq yozing");
    if (!v.name.trim()) return save.setError('Ismini yozing');
    if (v.parent_phone && v.parent_phone.length < 9) return save.setError("Ota-ona raqami to'liq emas");
    if (!v.source_id) return save.setError('Qayerdan kelganini tanlang');
    save.run(() => (lead ? updateLead(lead.id, v) : createLead(v)), lead ? 'Saqlandi' : `${v.name.trim()} qo'shildi`, onClose);
  };
  const sources = items.all.filter((x) => x.list === 'sources' && (!x.archived || x.id === lead?.source_id));
  return (
    <Sheet opened onClose={onClose} size="lg" title={lead ? 'Lidni tahrirlash' : "Lid qo'shish"}>
      <Form save={save} submit={submit}>
        <div className="two">
          {phones && <Phone label="Telefon raqami" autoFocus withAsterisk value={v.phone} onChange={(phone) => put({ phone })} />}
          <TextInput label="Ismi" placeholder="Masalan: Madina Karimova" withAsterisk maxLength={80} value={v.name} onChange={(e) => put({ name: e.currentTarget.value })} />
        </div>
        {(twins.length > 0 || kids.length > 0) && <Alert color="yellow" title="Bu raqam tizimda bor"><Stack gap={4}>
          {twins.map((x) => <Row key={x.id} justify="space-between"><Text size="sm">{x.name}, {items.of(x.stage_id)?.name.toLowerCase()}</Text><button type="button" className="link" onClick={() => onOpen?.(x.id)}>Ochish</button></Row>)}
          {kids.map((x) => <Text key={x.id} size="sm">{x.name}, o'quvchi</Text>)}
        </Stack></Alert>}
        <div className="two">
          <Select label="Kurs" placeholder="Tanlang" clearable data={pick(courses, lead?.course_id)} value={v.course_id ? String(v.course_id) : null} onChange={(x) => put({ course_id: x ? Number(x) : null })} />
          {!me.branch_id && branches.length > 1 && <Select label="Filial" placeholder="Tanlang" clearable data={pick(branches, lead?.branch_id)} value={v.branch_id ? String(v.branch_id) : null} onChange={(x) => put({ branch_id: x ? Number(x) : null })} />}
        </div>
        <Chips label="Qayerdan keldi" list={sources} value={v.source_id} onPick={(source_id) => put({ source_id })} />
        <div className="two">
          <TextInput label="Ota-onasi" placeholder="Ixtiyoriy" maxLength={80} value={v.parent_name} onChange={(e) => put({ parent_name: e.currentTarget.value })} />
          {phones && <Phone label="Ota-ona telefoni" value={v.parent_phone} onChange={(parent_phone) => put({ parent_phone })} />}
        </div>
        <Extras v={v} lead={lead} people={people} put={put} />
        <Textarea label="Izoh" placeholder="Masalan: kechqurun qo'ng'iroq qilish" autosize minRows={2} maxRows={6} maxLength={1000} value={v.note} onChange={(e) => put({ note: e.currentTarget.value })} />
      </Form>
    </Sheet>
  );
}
/** Mas'ul va teglar: formada ham, kartada ham. */
export function Extras({ v, lead, people, put, disabled }: { v: Pick<LeadForm, 'staff_id' | 'tags'>; lead?: LeadRow; people: TodoPerson[]; put: (p: Partial<LeadForm>) => void; disabled?: boolean }) {
  const items = useItems(); const tags = items.all.filter((x) => x.list === 'tags' && (!x.archived || v.tags.includes(x.id)));
  const staff = people.map((p) => ({ value: String(p.id), label: p.name }));
  if (lead?.staff_id && !people.some((p) => p.id === lead.staff_id)) staff.push({ value: String(lead.staff_id), label: lead.staff });
  return (
    <div className="two">
      <Select label="Mas'ul" placeholder="Belgilanmagan" clearable disabled={disabled} data={staff} value={v.staff_id ? String(v.staff_id) : null} onChange={(x) => put({ staff_id: x ? Number(x) : null })} />
      <MultiSelect label="Teglar" placeholder={v.tags.length ? undefined : 'Tanlang'} disabled={disabled} data={tags.map((x) => ({ value: String(x.id), label: x.name }))} value={v.tags.map(String)} onChange={(x) => put({ tags: x.map(Number) })} />
    </div>
  );
}

function JoinSheet({ lead, trial, onClose }: { lead: LeadRow; trial: boolean; onClose: () => void }) {
  const card = useLeadOne(lead.id); const { live, of } = useMyGroups(); const save = useSave(); const [gid, setGid] = useState<number>(); const [whose, setWhose] = useState('self');
  const { can } = useMine(); const [kid, setKid] = useState<number>(); const asks = !lead.student_id && !!lead.phone && can('oquvchilar', 2);
  const own = useRequest({ queryKey: ['lookup', lead.phone], queryFn: () => lookup({ phone: lead.phone! }), enabled: asks, staleTime: 0 }).data?.filter((x) => !x.archived) ?? []; const known = own.find((x) => x.id === kid);
  const groups = live.filter((g) => !lead.branch_id || g.branch_id === lead.branch_id);
  return (
    <Sheet opened onClose={onClose} title={`${lead.name}: ${trial ? 'sinov darsiga yozish' : "o'qishga qabul qilish"}`}>
      <Load of={card}>{(c) => {
        const tried = trial ? undefined : c.groups.find((g) => g.trial); const busy = [...c.groups.map((g) => g.group_id), ...(known?.groups ?? [])];
        const submit = () => (!tried && !gid ? save.setError('Guruhni tanlang') : save.run(() => joinLead(lead.id, { group_id: tried ? null : gid, trial, parents: whose === 'parent', student_id: kid ?? null }), trial ? `${lead.name} sinov darsiga yozildi` : `${lead.name} o'qishga qabul qilindi`, onClose));
        return (
          <Form save={save} submit={submit} label={trial ? 'Yozish' : 'Qabul qilish'} hide={!tried && !groups.length}>
            {own.length > 0 && !tried && <div role="group" aria-label="Kim o'qiydi"><Text size="sm" fw={500} mb={6}>Bu raqamda o'quvchi bor. Kim o'qiydi?</Text><Row gap={8}>{[...own, { id: undefined, name: `Yangi: ${lead.name}` }].map((x) => <button key={x.id ?? 0} type="button" className="chip" aria-pressed={kid === x.id} onClick={() => { setKid(x.id); setGid(undefined); }}>{x.name}</button>)}</Row></div>}
            {tried ? <Text size="sm">«{of(tried.group_id)?.name}» guruhida sinovda. Qabul qilinsa, bugundan pul hisoblanadi.</Text>
              : !groups.length ? <Empty>Bu filialda guruh yo'q</Empty>
              : <Stack gap={8} role="group" aria-label="Guruh">{groups.map((g) => (
                <button key={g.id} type="button" className="moveline choose" aria-pressed={gid === g.id} disabled={busy.includes(g.id)} onClick={() => { save.setError(''); setGid(g.id); }}>
                  <GroupTag g={g} /><Text size="xs" c="dimmed" mt={2}>{daysText(g.plan.days)}, {g.plan.start}. {g.teacher}{busy.includes(g.id) ? ". Shu guruhda o'qiyapti" : ''}</Text>
                </button>))}</Stack>}
            {!lead.student_id && !kid && !lead.parent_phone && groups.length > 0 && <div><Text size="sm" fw={500} mb={6}>Lidning raqami kimniki</Text><SegmentedControl fullWidth aria-label="Lidning raqami kimniki" value={whose} onChange={setWhose} data={[{ value: 'self', label: "O'quvchining o'zi" }, { value: 'parent', label: 'Ota-onasi' }]} /><Text size="xs" c="dimmed" mt={6}>Davomat va to'lov xabarlari ota-ona raqamiga boradi</Text></div>}
          </Form>
        );
      }}</Load>
    </Sheet>
  );
}
function RejectSheet({ lead, onClose }: { lead: LeadRow; onClose: () => void }) {
  const save = useSave(); const items = useItems(); const [why, setWhy] = useState<number>(); const stage = items.live('stages').find((x) => x.key === 'rejected');
  return (
    <Sheet opened onClose={onClose} title={`${lead.name}: rad etish`}>
      <Form save={save} label="Rad etish" submit={() => (why && stage ? save.run(() => moveLead(lead.id, { stage_id: stage.id, reject_id: why }), `${lead.name} rad etildi`, onClose) : save.setError('Sababini tanlang'))}>
        <Chips label="Sababi" list={items.live('rejects')} value={why} onPick={(id) => { save.setError(''); setWhy(id); }} />
        {items.of(lead.stage_id)?.key === 'trial' && <Text size="sm" c="dimmed">Sinovdagi guruhidan ham chiqadi.</Text>}
      </Form>
    </Sheet>
  );
}

function Tile({ l, onOpen, move }: { l: LeadRow; onOpen: () => void; move: (l: LeadRow, to: ItemRow) => void }) {
  const { can } = useMine(); const items = useItems(); const courses = useCourses().data; const branches = useBranches().data;
  const stage = items.of(l.stage_id); const edits = can('lidlar', 2); const task = l.todos[0]; const shut = closed(stage); const stuck = late(l, stage);
  return (
    <div className="lead" data-late={stuck || undefined} data-lead={l.id} draggable={edits} title="Ikki marta bosing: to'liq ma'lumot" onDoubleClick={onOpen} onDragStart={(e) => e.dataTransfer.setData('text/plain', String(l.id))}>
      <Row justify="space-between" wrap="nowrap" align="flex-start" gap={4}>
        <button type="button" className="lead-name" onClick={onOpen}>{l.name}</button>
        {edits && <Menu position="bottom-end" width={220}>
          <Menu.Target><ActionIcon variant="subtle" color="gray" size={32} aria-label={`${l.name}: bosqichni o'zgartirish`} onDoubleClick={(e) => e.stopPropagation()}><IconDots size={17} /></ActionIcon></Menu.Target>
          <Menu.Dropdown><Menu.Label>Bosqichga o'tkazish</Menu.Label>{items.live('stages').filter((x) => x.id !== l.stage_id).map((x) => <Menu.Item key={x.id} onClick={() => move(l, x)}>{x.name}</Menu.Item>)}</Menu.Dropdown>
        </Menu>}
      </Row>
      <Text size="xs" c="dimmed">{[courses?.find((c) => c.id === l.course_id)?.name, branches?.find((b) => b.id === l.branch_id)?.name].filter(Boolean).join(', ')}</Text>
      <Text size="xs" c={stuck ? 'red.8' : 'dimmed'}>{shut ? when(l.stage_at) : stayed(l)}</Text>
      {task ? <Text size="xs" mt={5} fw={500} c={task.due ? 'red.8' : undefined}>{nearDay(task.day)} {task.time}: {task.text}</Text> : !shut && <Text size="xs" mt={5} c="orange.8">Vazifa yo'q</Text>}
      {l.reject_id && <Text size="xs" mt={2} c="red.8">{items.of(l.reject_id)?.name}</Text>}
      <Row gap={4} mt={8}><Mark x={items.of(l.source_id)} size="sm" />{l.tags.map((t) => <Mark key={t} x={items.of(t)} size="sm" />)}{l.staff && <Text size="xs" c="dimmed" ml="auto">{l.staff}</Text>}</Row>
    </div>
  );
}

const PICKS = ['bosqich', 'manba', 'kurs', 'masul', 'teg'] as const;
function Filters({ people, board }: { people: TodoPerson[]; board: boolean }) {
  const q = useQuery(); const items = useItems(); const courses = useCourses().data ?? []; const keys = PICKS.filter((k) => !board || k !== 'bosqich'); const n = keys.filter((k) => q.get(k)).length;
  const named = (l: { id: number; name: string }[]) => l.map((x) => ({ value: String(x.id), label: x.name }));
  const about = { bosqich: ['Bosqich', named(items.live('stages'))], manba: ['Manba', named(items.live('sources'))], kurs: ['Kurs', named(courses.filter((c) => !c.archived))], masul: ["Mas'ul", [{ value: '0', label: 'Belgilanmagan' }, ...named(people)]], teg: ['Teg', named(items.live('tags'))] } as const;
  return (
    <Popover position="bottom-start" width={280} shadow="md" trapFocus>
      <Popover.Target><Indicator label={n} size={18} disabled={!n}><Button variant="default" leftSection={<IconFilter size={17} />}>Filtr</Button></Indicator></Popover.Target>
      <Popover.Dropdown><Stack gap="sm">
        {keys.map((k) => <Select key={k} label={about[k][0]} placeholder="Hammasi" clearable comboboxProps={{ withinPortal: false }} data={[...about[k][1]]} value={q.get(k) ?? null} onChange={(x) => q.put({ [k]: x, sahifa: null })} />)}
        {n > 0 && <Button variant="default" onClick={() => q.put({ ...Object.fromEntries(keys.map((k) => [k, null])), sahifa: null })}>Tozalash</Button>}
      </Stack></Popover.Dropdown>
    </Popover>
  );
}

/** Belgilangan lidlarga birdan: oddiy bosqich, mas'ul yoki teg. */
function Many({ ids, people, clear }: { ids: number[]; people: TodoPerson[]; clear: () => void }) {
  const items = useItems(); const save = useSave();
  const run = (what: ManyWhat, to: number) => save.run(async () => { const r = await manyLeads({ ids, what, to }); ok(`${r.done} ta lid o'zgardi${r.skipped ? `. ${r.skipped} tasi o'zgarmadi: sinovda, o'quvchi bo'lgan yoki boshqa filialda` : ''}`); }, undefined, clear);
  const menus: [string, ManyWhat, { id: number; name: string }[]][] = [['Bosqich', ManyWhat.bosqich, items.live('stages').filter((x) => !x.key || x.key === 'new')], ["Mas'ul", ManyWhat.masul, people], ['Teg', ManyWhat.teg, items.live('tags')]];
  return (
    <div className="sumbox" style={{ marginBottom: 12 }}>
      <Row gap={8}><Text size="sm" fw={600} mr={4}>{ids.length} ta tanlandi</Text>
        {menus.map(([label, what, list]) => list.length > 0 && <Menu key={what}><Menu.Target><Button variant="default" size="sm" loading={save.busy}>{label}</Button></Menu.Target><Menu.Dropdown mah={320} style={{ overflowY: 'auto' }}>{list.map((x) => <Menu.Item key={x.id} onClick={() => run(what, x.id)}>{x.name}</Menu.Item>)}</Menu.Dropdown></Menu>)}
        <button type="button" className="link" style={{ fontSize: 14 }} onClick={clear}>Bekor qilish</button></Row>
      {save.error && <Text size="sm" c="red.8" mt={8} role="alert">{save.error}</Text>}
    </div>
  );
}

export default function Leads() {
  const q = useQuery(); const phone = usePhone(); const { me, can } = useMine(); const items = useItems(); const courses = useCourses().data; const view = q.get('korinish'); const table = view === 'jadval'; const stats = view === 'tahlil'; const id = (k: string) => (q.get(k) ? Number(q.get(k)) : undefined);
  const state = Object.values(LeadsState).find((x) => x === q.get('holat'));
  const filter = { q: q.get('q'), source: id('manba'), course: id('kurs'), staff: id('masul'), tag: id('teg'), form: id('forma'), state }; const span = q.get('davr'); const rowsOf = { ...filter, stage: id('bosqich'), ...(span && period(span)) };
  const list = useLeads(table ? { ...rowsOf, page: q.page } : { ...filter, board: true }, { query: { placeholderData: keepPreviousData, refetchInterval: 60_000 } });
  // Filtr o'zgarsa tanlov tushib qoladi: ko'rinmay turgan lid o'zgarib ketmasin.
  const now = JSON.stringify(rowsOf); const [chosen, setChosen] = useState<{ of: string; ids: number[] }>({ of: '', ids: [] }); const ids = chosen.of === now ? chosen.ids : []; const choose = (x: number[]) => setChosen({ of: now, ids: x });
  const file = useSave(); const branches = useBranches().data;
  const excel = () => file.run(async () => {
    const rows: LeadRow[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await leads({ ...rowsOf, page: i }); rows.push(...d.rows); pages = d.pages; }
    const name = (x?: number | null) => items.of(x)?.name;
    await (await import('../excel')).toExcel('Lidlar', ['Ismi', 'Telefon', 'Ota-onasi', 'Ota-ona telefoni', 'Kurs', 'Filial', 'Manba', 'Bosqich', 'Rad sababi', "Mas'ul", 'Teglar', 'Izoh', 'Kelgan kuni'], rows.map((l) => [l.name, l.phone && phoneText(l.phone), l.parent_name, l.parent_phone && phoneText(l.parent_phone), courses?.find((c) => c.id === l.course_id)?.name, branches?.find((b) => b.id === l.branch_id)?.name, name(l.source_id), name(l.stage_id), name(l.reject_id), l.staff, l.tags.map(name).join(', '), l.note, dayText(today(Date.parse(l.created_at)))]));
  });
  const [adding, setAdding] = useState(false); const [act, setAct] = useState<Act>(); const [over, setOver] = useState<number>(); const [picked, setPicked] = useState<number>();
  const { save, move } = useMove(setAct); const show = (x: number) => q.put({ lid: String(x) }); const edits = can('lidlar', 2);
  const people = list.data?.people ?? []; const open = id('lid');
  const quick: [string, Record<string, string | null>][] = [['Hammasi', { holat: null, masul: null }], ...(people.some((p) => p.id === me.id) ? [['Meniki', { holat: null, masul: String(me.id) }] as [string, Record<string, string | null>]] : []), ['Turib qolgan', { holat: 'turib', masul: null }], ["Vazifasi yo'q", { holat: 'vazifasiz', masul: null }]];
  return (
    <>
      <Head title="Lidlar" hint={!stats && list.data && `${list.data.total} ta`}>{table && can('excel') && !!list.data?.total && <Button variant="default" loading={file.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}{edits && <Button leftSection={<IconPlus size={18} />} onClick={() => setAdding(true)}>Lid qo'shish</Button>}</Head>
      <Row gap="sm" mb="sm" align="flex-end">
        <Search placeholder={can('telefon') ? 'Ism yoki telefon' : 'Ism'} />
        <Filters people={people} board={!table} />
        <SegmentedControl aria-label="Ko'rinish" ml={{ sm: 'auto' }} value={table || stats ? view : 'doska'} onChange={(v) => q.put({ korinish: v === 'doska' ? null : v, sahifa: null })} data={[{ value: 'doska', label: <Row gap={6} wrap="nowrap"><IconLayoutKanban size={17} />Doska</Row> }, { value: 'jadval', label: <Row gap={6} wrap="nowrap"><IconTable size={17} />Jadval</Row> }, { value: 'tahlil', label: <Row gap={6} wrap="nowrap"><IconChartBar size={17} />Tahlil</Row> }]} />
      </Row>
      {!stats && <div className="pick" style={{ marginBottom: 14 }}>{quick.map(([label, set]) => <button key={label} type="button" className="chip" aria-pressed={(q.get('holat') ?? null) === set.holat && (q.get('masul') ?? null) === set.masul} onClick={() => q.put({ ...set, sahifa: null })}>{label}</button>)}
        {table && span && span !== 'hammasi' && <button type="button" className="chip" aria-pressed aria-label="Davrni olib tashlash" onClick={() => q.put({ davr: null, sahifa: null })}>{SPANS.find((x) => x[0] === span)?.[1]} kelganlari<IconX size={15} /></button>}{q.get('forma') && <button type="button" className="chip" aria-pressed aria-label="Forma filtrini olib tashlash" onClick={() => q.put({ forma: null, sahifa: null })}>Bitta formadan<IconX size={15} /></button>}</div>}
      {(save.error || file.error) && <div style={{ marginBottom: 12 }}><Fail text={save.error || file.error} /></div>}
      {stats ? <LeadStats filter={{ ...filter, state: undefined, ...period(span) }} span={span} onSpan={(davr) => q.put({ davr })} onStaff={(masul) => q.put({ masul, korinish: 'jadval', davr: span ?? 'shu', holat: null, sahifa: null })} /> : <Load of={list}>{(d) => {
        const n = (s: number) => d.counts.find((c) => c.stage_id === s)?.n ?? 0;
        // Arxivlangan bosqichda lid qolgan bo'lsa, u ham ko'rinadi.
        const lanes = items.all.filter((x) => x.list === 'stages' && (!x.archived || n(x.id) > 0)); const cur = lanes.find((x) => x.id === picked) ?? lanes[0];
        const inside = (s: ItemRow) => { const rows = d.rows.filter((l) => l.stage_id === s.id); return <>{rows.map((l) => <Tile key={l.id} l={l} move={move} onOpen={() => show(l.id)} />)}{n(s.id) > rows.length && <Button variant="default" size="xs" onClick={() => q.put({ korinish: 'jadval', bosqich: String(s.id), sahifa: null })}>Hammasi: {n(s.id)} ta</Button>}</>; };
        const all = d.rows.every((l) => ids.includes(l.id));
        if (table) return (
          <Card>
            {ids.length > 0 && <Many ids={ids} people={people} clear={() => choose([])} />}
            {!d.rows.length ? <Empty>Bunday lid topilmadi</Empty> : phone ? d.rows.map((l) => <button key={l.id} type="button" className="pickline" onClick={() => show(l.id)}><Line left={<Face name={l.name} />} title={l.name} sub={l.phone && phoneText(l.phone)} right={<Mark x={items.of(l.stage_id)} />} /></button>) : (
              <Table className="tbl" highlightOnHover>
                <Table.Thead><Table.Tr>{edits && <Table.Th w={44}><Checkbox aria-label="Sahifadagi hammasini tanlash" checked={all} indeterminate={!all && d.rows.some((l) => ids.includes(l.id))} onChange={() => choose(all ? ids.filter((x) => !d.rows.some((l) => l.id === x)) : [...new Set([...ids, ...d.rows.map((l) => l.id)])])} /></Table.Th>}{['Ismi', 'Kurs', 'Manba', 'Bosqich', "Mas'ul", 'Kelgan'].map((x) => <Table.Th key={x}>{x}</Table.Th>)}</Table.Tr></Table.Thead>
                <Table.Tbody>{d.rows.map((l) => (
                  <Table.Tr key={l.id} onClick={() => show(l.id)}>
                    {edits && <Table.Td onClick={(e) => e.stopPropagation()}><Checkbox aria-label={`${l.name}: tanlash`} checked={ids.includes(l.id)} onChange={() => choose(ids.includes(l.id) ? ids.filter((x) => x !== l.id) : [...ids, l.id])} /></Table.Td>}
                    <Table.Td><button type="button" className="lead-name">{l.name}</button>{l.phone && <Text size="xs" c="dimmed">{phoneText(l.phone)}</Text>}</Table.Td>
                    <Table.Td>{courses?.find((c) => c.id === l.course_id)?.name}</Table.Td><Table.Td><Mark x={items.of(l.source_id)} /></Table.Td>
                    <Table.Td><Mark x={items.of(l.stage_id)} /></Table.Td><Table.Td>{l.staff}</Table.Td><Table.Td>{when(l.created_at)}</Table.Td>
                  </Table.Tr>))}</Table.Tbody>
              </Table>)}
            <Pages total={d.pages} value={q.page} onChange={(x) => q.put({ sahifa: String(x) })} />
          </Card>
        );
        if (phone) return cur && (
          <>
            <div className="pick" style={{ marginBottom: 12 }}>{lanes.map((x) => <button key={x.id} type="button" className="chip" aria-pressed={x.id === cur.id} onClick={() => setPicked(x.id)}>{x.name}<span>{n(x.id)}</span></button>)}</div>
            <Stack gap={10}>{n(cur.id) ? inside(cur) : <Empty>Bu bosqichda lid yo'q</Empty>}</Stack>
          </>
        );
        const drop = (s: ItemRow) => (e: DragEvent) => { e.preventDefault(); setOver(undefined); const l = d.rows.find((x) => x.id === Number(e.dataTransfer.getData('text/plain'))); if (l) move(l, s); };
        return (
          <div className="board">{lanes.map((s) => (
            <section key={s.id} className="lane" aria-label={s.name} data-over={over === s.id || undefined} onDragOver={(e) => { if (!edits || s.archived) return; e.preventDefault(); setOver(s.id); }} onDragLeave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) setOver(undefined); }} onDrop={drop(s)}>
              <Row justify="space-between" mb={10} wrap="nowrap"><Row gap={8} wrap="nowrap"><i className="lane-dot" style={{ background: `var(--mantine-color-${s.color ?? 'gray'}-5)` }} /><Text size="sm" fw={600}>{s.name}</Text></Row><Text size="sm" fw={600} c="dimmed">{n(s.id)}</Text></Row>
              <div className="lane-body">{inside(s)}{!n(s.id) && <Text size="sm" c="dimmed" ta="center" py="lg">Bo'sh</Text>}</div>
            </section>))}</div>
        );
      }}</Load>}
      {open && <LeadCard key={open} id={open} people={people} ask={setAct} onOpen={show} onClose={() => q.put({ lid: null })} />}
      {adding && <LeadSheet people={people} onOpen={(x) => { setAdding(false); show(x); }} onClose={() => setAdding(false)} />}
      {act?.kind === 'edit' && <LeadSheet lead={act.lead} people={people} onClose={() => setAct(undefined)} />}
      {act?.kind === 'join' && <JoinSheet lead={act.lead} trial={!!act.trial} onClose={() => setAct(undefined)} />}
      {act?.kind === 'reject' && <RejectSheet lead={act.lead} onClose={() => setAct(undefined)} />}
    </>
  );
}
