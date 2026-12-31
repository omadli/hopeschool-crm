// Chegirma va muzlatish. Summani server hisoblaydi, oynadagisi faqat taxminiy ko'rsatish.
import { ActionIcon, Badge, Button, Group as Row, Menu, NumberInput, SegmentedControl, Select, SimpleGrid, Stack, Text, TextInput } from '@mantine/core';
import { IconArchive, IconArrowBackUp, IconDiscount2, IconDots, IconDownload, IconPlayerStop, IconPlus, IconSnowflake } from '@tabler/icons-react';
import { keepPreviousData, useQuery as useRequest } from '@tanstack/react-query';
import { useState } from 'react';
import { createDiscount, createPause, type DiscountRow, discounts, endPause, type EnrollRow, type GroupRow, lookup, type Pause, stopDiscount, type StudentRow, useDiscounts, useLists, useStudentOne } from '../api.gen';
import { addDays, addMonths, dayText, monthText, num, today, useMine, useMyGroups, useSave } from '../lib';
import { Day, GroupTag } from '../study';
import { Card, Empty, Face, Fail, Form, Head, Line, Load, Pages, Search, Sheet, useQuery } from '../ui';
import { Find, GroupFilter, som, type Who } from './Money';

const size = (d: Pick<DiscountRow, 'percent' | 'value'>) => (d.percent ? `${d.value}%` : som(d.value));
const ym = (d: string) => d.slice(0, 7);
const span = (d: Pick<DiscountRow, 'from' | 'to'>) => (!d.to ? `${monthText(ym(d.from))}dan, doimiy` : d.to === d.from ? monthText(ym(d.from)) : `${monthText(ym(d.from))} – ${monthText(ym(d.to))}`);
function useKinds(list: 'discounts' | 'pauses') {
  const all = useLists().data?.filter((x) => x.list === list) ?? [];
  return { live: all.filter((x) => !x.archived), of: (id: number) => all.find((x) => x.id === id) };
}
const Chips = ({ label, list, value, onPick }: { label: string; list: { id: number; name: string }[]; value?: number; onPick: (id: number) => void }) => (
  <div role="group" aria-label={label}><Text size="sm" fw={500} mb={6}>{label}</Text><Row gap={8}>{list.map((x) => <button key={x.id} type="button" className="chip" aria-pressed={x.id === value} onClick={() => onPick(x.id)}>{x.name}</button>)}</Row></div>
);

export function DiscountSheet({ student, group, onClose }: { student?: Who; group?: number; onClose: () => void }) {
  const [who, setWho] = useState(student);
  return (
    <Sheet opened onClose={onClose} title={who ? `${who.name}: chegirma` : 'Chegirma berish'}>
      {who ? <GiveForm who={who} group={group} onClose={onClose} /> : <Find label="Kimga beriladi?" onPick={setWho} />}
    </Sheet>
  );
}
function GiveForm({ who, group, onClose }: { who: Who; group?: number; onClose: () => void }) {
  const one = useStudentOne(who.id); const kinds = useKinds('discounts');
  return <Load of={one}>{(s) => { const open = s.enrolls.filter((e) => !e.to); return !open.length ? <Empty>Hozir hech qaysi guruhda o'qimayapti</Empty> : kinds.live.length > 0 && <GiveFields who={who} groups={open.map((e) => e.group_id)} group={group} onClose={onClose} />; }}</Load>;
}
function GiveFields({ who, groups, group, onClose }: { who: Who; groups: number[]; group?: number; onClose: () => void }) {
  const save = useSave(); const { of } = useMyGroups(); const kinds = useKinds('discounts'); const now = today().slice(0, 7);
  const [gid, setGid] = useState(group ?? groups[0]); const [kind, setKind] = useState(kinds.live[0].id); const [percent, setPercent] = useState(true);
  const [value, setValue] = useState<number | string>(kinds.live[0].value ?? ''); const [from, setFrom] = useState(now); const [to, setTo] = useState<string | null>(null); const [note, setNote] = useState('');
  const months = (first: string, n: number) => Array.from({ length: n }, (_, i) => addMonths(first, i)).map((x) => ({ value: x, label: monthText(x) }));
  const price = of(gid)?.price; const v = Number(value) || 0; const cut = price ? Math.min(price, percent ? (v === 100 ? price : Math.round((price * v) / 1e5) * 1000) : v) : 0;
  const submit = () => (v > 0 ? save.run(() => createDiscount({ student_id: who.id, group_id: gid, kind_id: kind, percent, value: v, from: `${from}-01`, to: to && `${to}-01`, note }), `${who.name}: chegirma berildi`, onClose) : save.setError('Miqdorini yozing'));
  return (
    <Form save={save} submit={submit} label="Chegirma berish">
      {groups.length > 1 ? <Select label="Guruh" allowDeselect={false} data={groups.map((g) => ({ value: String(g), label: of(g)?.name ?? '' }))} value={String(gid)} onChange={(g) => setGid(Number(g))} /> : <Text size="sm">{of(gid)?.name}</Text>}
      <Chips label="Turi" list={kinds.live} value={kind} onPick={(id) => { setKind(id); const usual = kinds.of(id)?.value; if (usual) { setPercent(true); setValue(usual); } }} />
      <Row align="flex-end" wrap="nowrap">
        <NumberInput flex={1} label="Miqdori" placeholder={percent ? '10' : '50 000'} withAsterisk min={0} max={percent ? 100 : undefined} step={percent ? 5 : 10_000} allowDecimal={false} allowNegative={false} thousandSeparator=" " suffix={percent ? '%' : " so'm"} value={value} onChange={setValue} />
        <SegmentedControl aria-label="Foiz yoki so'm" data={[{ value: 'percent', label: 'Foiz' }, { value: 'sum', label: "So'm" }]} value={percent ? 'percent' : 'sum'} onChange={(x) => { setPercent(x === 'percent'); setValue(''); }} />
      </Row>
      <SimpleGrid cols={2} spacing="sm">
        <Select label="Qaysi oydan" allowDeselect={false} data={months(now, 4)} value={from} onChange={(x) => { setFrom(x!); if (to && to < x!) setTo(null); }} />
        <Select label="Oxirgi oyi" placeholder="Doimiy" clearable data={months(from, 12)} value={to} onChange={setTo} />
      </SimpleGrid>
      <TextInput label="Izoh" placeholder="Ixtiyoriy" maxLength={300} value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      {!!price && v > 0 && <div className="note"><Text size="sm">To'liq oyga <Text span td="line-through" c="dimmed">{num(price)}</Text> <Text span fw={700}>{som(price - cut)}</Text></Text></div>}
    </Form>
  );
}

function PauseSheet({ name, e, onClose }: { name: string; e: EnrollRow; onClose: () => void }) {
  const save = useSave(); const kinds = useKinds('pauses'); const now = today(); const month = `${now.slice(0, 7)}-01`;
  const [from, setFrom] = useState(now); const [to, setTo] = useState(addDays(now, 13)); const [picked, setPicked] = useState<number>(); const kind = picked ?? kinds.live[0]?.id;
  const submit = () => (!kind ? save.setError('Sababini tanlang') : to < from ? save.setError("Oxirgi kuni boshlanishidan keyin bo'lsin") : save.run(() => createPause(e.id, { from, to, kind_id: kind }), `${name}: o'qishi muzlatildi`, onClose));
  return (
    <Sheet opened onClose={onClose} title={`${name}: muzlatish`}>
      <Form save={save} submit={submit} label="Muzlatish">
        <Text size="sm">Guruhdagi joyi saqlanadi. Shu kunlarga davomat ham, pul ham yozilmaydi.</Text>
        <SimpleGrid cols={2} spacing="sm">
          <Day label="Qaysi kundan" value={from} min={e.from > month ? e.from : month} max={addDays(now, 183)} onChange={setFrom} />
          <Day label="Oxirgi kuni" value={to} min={from > now ? from : now} max={addDays(from, 183)} onChange={setTo} />
        </SimpleGrid>
        <Chips label="Sababi" list={kinds.live} value={kind} onPick={setPicked} />
      </Form>
    </Sheet>
  );
}
export const Frozen = ({ p }: { p?: Pause | null }) => (p ? <Badge variant="light" color="cyan" tt="none" leftSection={<IconSnowflake size={12} />}>{p.from > today() ? `${dayText(p.from)}dan muzlatiladi` : `${dayText(p.to)}gacha muzlatilgan`}</Badge> : null);

/** O'quvchining bitta guruhdagi chegirmasi va shu o'qish ustidagi amallar. */
export function EnrollMore({ s, e, g }: { s: StudentRow; e: EnrollRow; g: GroupRow }) {
  const { can } = useMine(); const save = useSave(); const [open, setOpen] = useState<'pause' | 'discount'>(); const close = () => setOpen(undefined);
  const ice = can('muzlat') && !e.trial; const cut = can('chegirma') && can('tolovlar');
  if (e.to || s.archived || !(ice || cut)) return null;
  return (
    <>
      <Menu position="bottom-end" width={230}>
        <Menu.Target><ActionIcon variant="default" size={32} loading={save.busy} aria-label={`${g.name}: amallar`}><IconDots size={16} /></ActionIcon></Menu.Target>
        <Menu.Dropdown>
          {ice && !e.pause && <Menu.Item leftSection={<IconSnowflake size={17} />} onClick={() => setOpen('pause')}>Muzlatish</Menu.Item>}
          {ice && e.pause && <Menu.Item leftSection={<IconArrowBackUp size={17} />} onClick={() => save.run(() => endPause(e.pause!.id), e.pause!.from > today() ? 'Muzlatish bekor qilindi' : `${s.name} bugundan o'qiydi`)}>{e.pause.from > today() ? 'Muzlatishni bekor qilish' : 'Bugundan qaytdi'}</Menu.Item>}
          {cut && <Menu.Item leftSection={<IconDiscount2 size={17} />} onClick={() => setOpen('discount')}>Chegirma berish</Menu.Item>}
        </Menu.Dropdown>
      </Menu>
      <Fail text={save.error} />
      {open === 'pause' && <PauseSheet name={s.name} e={e} onClose={close} />}
      {open === 'discount' && <DiscountSheet student={s} group={g.id} onClose={close} />}
    </>
  );
}
/** O'quvchi sahifasidagi amaldagi chegirmalari. Yo'q bo'lsa va aka-ukasi ham o'qisa, eslatib qo'yadi. */
export function StudentDiscounts({ s, group, trial }: { s: StudentRow; group: number; trial: boolean }) {
  const { can } = useMine(); const student = s.id; const [open, setOpen] = useState(false); const phone = s.parent_phone;
  const kin = useRequest({ queryKey: ['lookup', phone], queryFn: () => lookup({ phone: phone! }), enabled: !!phone && !trial && can('chegirma') && can('oquvchilar', 2) }).data?.filter((x) => x.id !== s.id && !x.archived && x.groups.length > 0) ?? [];
  const list = useDiscounts({ student, over: false }).data?.rows.filter((d) => d.group_id === group); const kinds = useKinds('discounts');
  return <>{list?.map((d) => <Text key={d.id} size="sm" mt={4}>Chegirma {size(d)}: {kinds.of(d.kind_id)?.name}. {span(d)}</Text>)}
    {list?.length === 0 && kin.length > 0 && <Text size="sm" mt={4}>Shu oiladan {kin.map((x) => x.name).join(', ')} ham o'qiydi. <button type="button" className="link" onClick={() => setOpen(true)}>Chegirma berish</button></Text>}
    {open && <DiscountSheet student={s} group={group} onClose={() => setOpen(false)} />}
  </>;
}

function DiscountLine({ d }: { d: DiscountRow }) {
  const { can } = useMine(); const { of } = useMyGroups(); const kinds = useKinds('discounts'); const save = useSave(); const [sure, setSure] = useState(false);
  const now = today().slice(0, 7); const over = !!d.to && ym(d.to) < now; const ends = !over && ym(d.from) <= now && (!d.to || ym(d.to) > now); const g = of(d.group_id); const edits = can('chegirma') && !over && (ends || can('arxiv'));
  return (
    <div className="risk" data-discount={d.id}>
      <Line to={can('oquvchilar') ? `/oquvchilar/${d.student_id}` : undefined} left={<Face name={d.name} size={42} />} title={d.name}
        sub={<Stack gap={2} mt={2}><Row gap={8}>{g && <GroupTag g={g} />}</Row><span>{kinds.of(d.kind_id)?.name}. {span(d)}</span>{d.note && <span style={{ overflowWrap: 'anywhere' }}>{d.note}</span>}</Stack>}
        right={<Text fw={700} style={{ whiteSpace: 'nowrap' }} c={over ? 'dimmed' : undefined}>{over ? 'Tugagan' : size(d)}</Text>} />
      {edits && <Row gap={8}>
        {ends && <Button size="xs" variant="default" disabled={save.busy} leftSection={<IconPlayerStop size={15} />} onClick={() => save.run(() => stopDiscount(d.id, { mistake: false }), "Shu oy oxirgisi bo'ldi")}>Shu oydan keyin tugatish</Button>}
        {can('arxiv') && <Button size="xs" variant="default" disabled={save.busy} leftSection={<IconArchive size={15} />} onClick={() => setSure(true)}>Xato berilgan</Button>}
      </Row>}
      <Fail text={save.error} />
      {sure && <Sheet opened onClose={() => setSure(false)} title={`${d.name}: chegirma`}><Form save={save} label="Bekor qilish" submit={() => save.run(() => stopDiscount(d.id, { mistake: true }), 'Chegirma bekor qilindi', () => setSure(false))}><Text size="sm">Chegirma shu oydan ham olinadi va joriy oy hisobi qayta chiqadi. O'tgan oylar o'zgarmaydi.</Text></Form></Sheet>}
    </div>
  );
}

export function Discounts() {
  const { get, put, page } = useQuery(); const { can } = useMine(); const { of } = useMyGroups(); const kinds = useKinds('discounts'); const save = useSave(); const [give, setGive] = useState(false);
  const state = get('holat'); const filter = { q: get('q'), group: Number(get('guruh')) || undefined, kind: Number(get('tur')) || undefined, over: state === 'tugagan' ? true : state === 'hammasi' ? undefined : false };
  const list = useDiscounts({ ...filter, page }, { query: { placeholderData: keepPreviousData } });
  const excel = () => save.run(async () => {
    const rows: DiscountRow[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await discounts({ ...filter, page: i }); rows.push(...d.rows); pages = d.pages; }
    await (await import('../excel')).toExcel('Chegirmalar', ["O'quvchi", 'Guruh', 'Turi', 'Miqdori', 'Muddati', 'Izoh', 'Kim berdi'], rows.map((d) => [d.name, of(d.group_id)?.name, kinds.of(d.kind_id)?.name, size(d), span(d), d.note, d.who]));
  });
  return (
    <>
      <Head title="Chegirmalar" hint={list.data && `${list.data.total} ta. Shu oy ${som(list.data.sum)} kam olinadi`}>
        {can('excel') && !!list.data?.total && <Button variant="default" loading={save.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}
        {can('chegirma') && can('oquvchilar') && <Button leftSection={<IconPlus size={18} />} onClick={() => setGive(true)}>Chegirma berish</Button>}
      </Head>
      <Stack gap="md">
        <Row gap="sm">
          <Search placeholder="O'quvchi ismi" />
          <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="Turi" placeholder="Turi" clearable data={kinds.live.map((x) => ({ value: String(x.id), label: x.name }))} value={get('tur') ?? null} onChange={(v) => put({ tur: v, sahifa: null })} />
          <GroupFilter />
        </Row>
        <div className="pick">{([[undefined, 'Amalda'], ['tugagan', 'Tugagan'], ['hammasi', 'Hammasi']] as const).map(([k, label]) => <button key={label} type="button" className="chip" aria-pressed={state === k} onClick={() => put({ holat: k ?? null, sahifa: null })}>{label}</button>)}</div>
        <Fail text={save.error} />
        <Card><Load of={list}>{(d) => (d.rows.length ? <><div className="rows">{d.rows.map((x) => <DiscountLine key={x.id} d={x} />)}</div><Pages total={d.pages} value={page} onChange={(n) => put({ sahifa: String(n) })} /></> : <Empty>Chegirma yo'q</Empty>)}</Load></Card>
      </Stack>
      {give && <DiscountSheet onClose={() => setGive(false)} />}
    </>
  );
}
