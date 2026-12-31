// Kirim va chiqim: xarajat yoziladi, oylik hisobni server qiladi.
import { ActionIcon, Badge, Button, Group as Row, NumberInput, Select, SimpleGrid, Stack, Table, Text, Textarea, TextInput, ThemeIcon, Tooltip } from '@mantine/core';
import { IconArrowBackUp, IconDownload, IconPlus, IconReceipt } from '@tabler/icons-react';
import { keepPreviousData } from '@tanstack/react-query';
import { useState } from 'react';
import { Link } from 'react-router';
import { cancelExpense, createExpense, type ExpenseRow, expenses, type MonthMoney, useBranches, useExpenses, useFinance, useLists } from '../api.gen';
import { addDays, addMonths, dayText, monthText, num, today, useMine, useSave } from '../lib';
import { Day } from '../study';
import { Card, Empty, Fail, Form, Head, Line, Load, Pages, Search, Sheet, useQuery } from '../ui';
import { Kpi, som } from './Money';

const signed = (n: number) => (n < 0 ? `−${som(-n)}` : som(n));
export function useCosts() {
  const { can } = useMine(); const all = useLists().data?.filter((x) => x.list === 'costs') ?? [];
  return { live: all.filter((x) => !x.archived && x.key !== 'salary'), shown: all.filter((x) => !x.archived && (x.key !== 'salary' || can('maosh'))), of: (id: number) => all.find((x) => x.id === id) };
}
/** Xodimga ochiq filiallar: bittasiga biriktirilgan bo'lsa, faqat o'sha. */
export function usePlaces() {
  const { me } = useMine(); const all = useBranches().data ?? [];
  return { live: all.filter((b) => !b.archived && (!me.branch_id || b.id === me.branch_id)), of: (id?: number | null) => (id ? all.find((b) => b.id === id)?.name : 'Umumiy') ?? '', all: !me.branch_id };
}

/** Pul qayerdan berildi: filial kassasidan yoki "karta". */
export const boxesOf = (live: { id: number; name: string }[]) => [...live.map((b) => ({ id: String(b.id), name: live.length > 1 ? `Kassadan, ${b.name}` : 'Kassadan naqd' })), { id: 'karta', name: 'Karta yoki hisobdan' }];
export const Chips = <T extends number | string>({ label, list, value, onPick }: { label: string; list: { id: T; name: string }[]; value?: T; onPick: (id: T) => void }) => (
  <div role="group" aria-label={label}><Text size="sm" fw={500} mb={6}>{label}</Text><Row gap={8}>{list.map((x) => <button key={x.id} type="button" className="chip" aria-pressed={x.id === value} onClick={() => onPick(x.id)}>{x.name}</button>)}</Row></div>
);

export function ExpenseSheet({ onClose }: { onClose: () => void }) {
  const save = useSave(); const costs = useCosts(); const places = usePlaces(); const { can } = useMine();
  const boxes = boxesOf(places.live).filter((b) => b.id !== 'karta' || can('moliya')); // kassir faqat kassadan yozadi
  const [kind, setKind] = useState<number>(); const [amount, setAmount] = useState<number | string>(''); const [picked, setFrom] = useState<string>(); const [place, setPlace] = useState<string | null>(null); const [day, setDay] = useState(today()); const [note, setNote] = useState('');
  const [key] = useState(() => crypto.randomUUID()); // qayta bosilsa ham bitta xarajat
  const from = picked ?? (boxes.length === 1 ? boxes[0].id : undefined);
  const cash = from !== undefined && from !== 'karta'; const only = places.all ? undefined : places.live[0]?.id;
  const submit = () => {
    if (!kind) return save.setError('Turini tanlang');
    if (!(Number(amount) > 0)) return save.setError('Summani yozing');
    if (!from) return save.setError('Pul qayerdan olinganini tanlang');
    save.run(() => createExpense({ kind_id: kind, amount: Number(amount), cash, branch_id: cash ? Number(from) : only ?? (place ? Number(place) : null), day, note, key }), `${som(Number(amount))} yozildi`, onClose);
  };
  return (
    <Sheet opened onClose={onClose} title="Xarajat yozish">
      <Form save={save} submit={submit}>
        <NumberInput size="md" label="Summa" placeholder="500 000" withAsterisk data-autofocus min={0} step={10_000} allowDecimal={false} allowNegative={false} thousandSeparator=" " suffix=" so'm" value={amount} onChange={setAmount} />
        <Chips label="Turi" list={costs.live} value={kind} onPick={setKind} />
        {boxes.length > 1 && <Chips label="Pul qayerdan olindi" list={boxes} value={from} onPick={setFrom} />}
        {from === 'karta' && places.all && places.live.length > 1 && <Select label="Qaysi filial uchun" placeholder="Umumiy" clearable data={places.live.map((b) => ({ value: String(b.id), label: b.name }))} value={place} onChange={setPlace} />}
        <Day label="Sana" value={day} min={addDays(today(), -31)} max={today()} onChange={setDay} />
        <TextInput label="Izoh" placeholder="Printer qog'ozi" maxLength={300} value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      </Form>
    </Sheet>
  );
}
export function CancelSheet({ x, name, onClose }: { x: Pick<ExpenseRow, 'id' | 'amount' | 'day' | 'cash'>; name: string; onClose: () => void }) {
  const save = useSave(); const [reason, setReason] = useState('');
  return (
    <Sheet opened onClose={onClose} title={`${som(x.amount)}: bekor qilish`}>
      <Form save={save} label="Bekor qilish" submit={() => (reason.trim() ? save.run(() => cancelExpense(x.id, { reason }), 'Bekor qilindi', onClose) : save.setError('Sababini yozing'))}>
        <Text size="sm">{name}, {dayText(x.day)}. Yozuv o'chmaydi: bekor qilingani va sababi ko'rinib turadi.{x.cash && ' Pul kassaga qaytgan deb hisoblanadi.'}</Text>
        <Textarea label="Sababi" placeholder="Summa adashib yozilgan" withAsterisk data-autofocus autosize minRows={2} maxLength={300} value={reason} onChange={(e) => setReason(e.currentTarget.value)} />
      </Form>
    </Sheet>
  );
}

/** Aniq sonlari pastdagi jadvalda. */
function Months({ list }: { list: MonthMoney[] }) {
  const top = Math.max(1, ...list.flatMap((m) => [m.income, m.spent])); const high = (n: number) => `${(Math.max(n, 0) / top) * 100}%`;
  return (
    <div className="months" aria-hidden>
      <Row gap="md" mb="xs">{[['in', 'Kirim'], ['out', 'Chiqim']].map(([c, t]) => <Row key={c} gap={7}><i className={c} /><Text size="xs">{t}</Text></Row>)}</Row>
      <div className="plot">{list.toReversed().map((m) => <Tooltip key={m.month} label={<>{monthText(m.month.slice(0, 7))}<br />Kirim: {signed(m.income)}<br />Chiqim: {signed(m.spent)}</>}><div><div><i className="in" style={{ height: high(m.income) }} /><i className="out" style={{ height: high(m.spent) }} /></div><Text size="xs" c="dimmed">{monthText(m.month.slice(0, 7)).split(' ')[0]}</Text></div></Tooltip>)}</div>
    </div>
  );
}

export function Finance() {
  const { get, put, page } = useQuery(); const { can } = useMine(); const costs = useCosts(); const places = usePlaces(); const save = useSave();
  const [adding, setAdding] = useState(false); const [away, setAway] = useState<ExpenseRow>();
  const now = today().slice(0, 7); const oy = get('oy') ?? now; const branch = Number(get('filial')) || undefined; const month = `${oy}-01`;
  const sums = useFinance({ month, branch }, { query: { placeholderData: keepPreviousData } });
  const filter = { month, branch, kind: Number(get('tur')) || undefined, q: get('q') };
  const list = useExpenses({ ...filter, page }, { query: { placeholderData: keepPreviousData } });
  const excel = () => save.run(async () => {
    const rows: ExpenseRow[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await expenses({ ...filter, page: i }); rows.push(...d.rows); pages = d.pages; }
    await (await import('../excel')).toExcel('Xarajatlar', ['Sana', 'Turi', 'Kimga', 'Filial', 'Pul qayerdan olindi', "Summa, so'm", 'Izoh', 'Kim yozdi'], rows.map((x) => [dayText(x.day), costs.of(x.kind_id)?.name, x.person, places.of(x.branch_id), x.cash ? 'Kassadan' : 'Karta yoki hisobdan', x.reversal ? -x.amount : x.amount, x.note, x.who]));
  });
  return (
    <>
      <Head title="Kirim va chiqim" hint={monthText(oy)}>
        {can('excel') && !!list.data?.total && <Button variant="default" loading={save.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}
        <Button leftSection={<IconPlus size={18} />} onClick={() => setAdding(true)}>Xarajat yozish</Button>
      </Head>
      <Stack gap="md">
        <Row gap="sm">
          <Select flex="1 1 140px" maw={{ sm: 200 }} aria-label="Oy" allowDeselect={false} data={Array.from({ length: 12 }, (_, i) => addMonths(now, -i)).map((x) => ({ value: x, label: monthText(x) }))} value={oy} onChange={(v) => put({ oy: v === now ? null : v, sahifa: null })} />
          {places.live.length > 1 && <Select flex="1 1 140px" maw={{ sm: 220 }} aria-label="Filial" placeholder="Hamma filial" clearable data={places.live.map((b) => ({ value: String(b.id), label: b.name }))} value={get('filial') ?? null} onChange={(v) => put({ filial: v, sahifa: null })} />}
        </Row>
        <Fail text={save.error} />
        <Load of={sums}>{(d) => { const m = d.months[0]; const left = m.income - m.spent; return <>
          <SimpleGrid cols={{ base: 1, xs: 3 }} spacing="sm">
            <Kpi to={can('tolovlar') ? `/tolovlar?oy=${oy}` : undefined} label="Kirim" value={signed(m.income)} hint="O'quvchilar to'lovi" />
            <Kpi label="Chiqim" value={signed(m.spent)} hint={can('maosh') ? 'Berilgan maosh ham ichida' : 'Maoshdan tashqari'} />
            <Kpi label={left < 0 ? 'Zarar' : 'Foyda'} value={som(Math.abs(left))} hint={can('maosh') ? 'Kirimdan chiqim ayirilgani' : 'Maosh ayirilmagan'} red={left < 0} />
          </SimpleGrid>
          {d.shared > 0 && <Text size="sm" c="dimmed">Umumiy xarajat bu hisobga kirmagan: {som(d.shared)}</Text>}
          <SimpleGrid cols={{ base: 1, md: 2 }} spacing="md">
            <Card title="Nimaga ketdi">{d.kinds.length ? d.kinds.map((k) => { const c = costs.of(k.kind_id); return (
              <Link key={k.kind_id} to={`?${new URLSearchParams({ ...(oy !== now && { oy }), ...(branch && { filial: String(branch) }), tur: String(k.kind_id) })}`} className="line"><Text size="sm" fw={600} style={{ flex: 1 }}>{c?.name}</Text><Text size="xs" c="dimmed">{m.spent > 0 && `${Math.round((k.sum / m.spent) * 100)}%`}</Text><Text size="sm" fw={600}>{num(k.sum)}</Text></Link>); }) : <Empty>Bu oyda xarajat yo'q</Empty>}</Card>
            <Card title="Oxirgi 6 oy"><Months list={d.months} /><Table horizontalSpacing={4}><Table.Thead><Table.Tr><Table.Th>Oy</Table.Th><Table.Th ta="right">Kirim</Table.Th><Table.Th ta="right">Chiqim</Table.Th><Table.Th ta="right">Farq</Table.Th></Table.Tr></Table.Thead><Table.Tbody>{d.months.map((x) => <Table.Tr key={x.month}><Table.Td>{monthText(x.month.slice(0, 7)).split(' ')[0]}</Table.Td>{[x.income, x.spent, x.income - x.spent].map((n, i) => <Table.Td key={i} ta="right" fw={i === 2 ? 600 : undefined} c={i === 2 && n < 0 ? 'red' : undefined} style={{ whiteSpace: 'nowrap' }}>{n < 0 ? '−' : ''}{num(Math.abs(n))}</Table.Td>)}</Table.Tr>)}</Table.Tbody></Table></Card>
          </SimpleGrid>
        </>; }}</Load>
        <Card title="Xarajatlar" hint={list.data && `${list.data.total} ta, jami ${signed(list.data.sum)}`}>
          <Row gap="sm" mb="sm">
            <Search placeholder="Izohdan qidirish" />
            <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="Turi" placeholder="Turi" clearable data={costs.shown.map((x) => ({ value: String(x.id), label: x.name }))} value={get('tur') ?? null} onChange={(v) => put({ tur: v, sahifa: null })} />
          </Row>
          <Load of={list}>{(d) => (d.rows.length ? <><div>{d.rows.map((x) => { const c = costs.of(x.kind_id); return (
            <div key={x.id} data-expense={x.id}><Line left={<ThemeIcon variant="light" size={38} radius="xl" color={c?.color ?? 'gray'}><IconReceipt size={18} /></ThemeIcon>}
              title={<Row gap={8}>{c?.name}{x.person && `: ${x.person}`}{x.cash && <Badge size="sm" variant="light" color="gray" tt="none">Kassadan</Badge>}</Row>}
              sub={<>{[dayText(x.day), x.paid_month && `${monthText(x.paid_month.slice(0, 7))} uchun`, places.live.length > 1 && places.of(x.branch_id), x.who].filter(Boolean).join(', ')}{(x.reversal || x.note) && <><br />{[x.reversal && 'Bekor qilindi', x.note].filter(Boolean).join(': ')}</>}</>}
              right={<Row gap={10} wrap="nowrap"><div><Text size="sm" fw={600} td={x.cancelled ? 'line-through' : undefined}>{x.reversal ? '−' : ''}{num(x.amount)}</Text>{x.cancelled && <Text size="xs" c="dimmed">bekor qilingan</Text>}</div>{can('arxiv') && !x.cancelled && !x.reversal && <ActionIcon variant="default" size={34} aria-label={`${som(x.amount)}: bekor qilish`} title="Bekor qilish" onClick={() => setAway(x)}><IconArrowBackUp size={17} /></ActionIcon>}</Row>} /></div>); })}</div><Pages total={d.pages} value={page} onChange={(n) => put({ sahifa: String(n) })} /></> : <Empty>Xarajat topilmadi</Empty>)}</Load>
        </Card>
      </Stack>
      {adding && <ExpenseSheet onClose={() => setAdding(false)} />}
      {away && <CancelSheet x={away} name={away.person ? `Maosh, ${away.person}` : costs.of(away.kind_id)?.name ?? ''} onClose={() => setAway(undefined)} />}
    </>
  );
}
