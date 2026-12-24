// To'lovlar va qarzdorlar. Hisobni server qiladi: bu yerda faqat ko'rsatiladi va to'lov yoziladi.
import { Badge, Button, Collapse, Group as Row, NumberInput, Select, SimpleGrid, Stack, Text, TextInput, Textarea } from '@mantine/core';
import { useDebouncedValue } from '@mantine/hooks';
import { IconArrowBackUp, IconCash, IconDownload, IconPhone, IconPlus } from '@tabler/icons-react';
import { keepPreviousData } from '@tanstack/react-query';
import { type ReactNode, useState } from 'react';
import { Link } from 'react-router';
import { cancelReceipt, createReceipt, type Debtor, debtors, type GroupMoney, type ReceiptRow, receipts, saveDueDay, useDebtors, useLists, useOverview, useReceipts, useStudentMoney, useStudents } from '../api.gen';
import { addDays, addMonths, dayText, monthText, num, phoneText, today, useMine, useMyGroups, useSave } from '../lib';
import { Day, GroupTag } from '../study';
import { Card, Empty, Face, Fail, Form, Head, IconBtn, Line, Load, Pages, Search, Sheet, useQuery } from '../ui';

export const som = (n: number) => `${num(n)} so'm`;
const until = (d: string) => `${dayText(d, d.slice(0, 4))}gacha`; // "10-yanvargacha", yilsiz
function useMethods() {
  const all = useLists().data?.filter((x) => x.list === 'methods') ?? [];
  return { live: all.filter((x) => !x.archived), of: (id: number) => all.find((x) => x.id === id)?.name ?? '' };
}
export type Who = { id: number; name: string };

/** Qarz, muddati kelmagan qoldiq yoki ortiqcha pul: bir qarashda holati. */
function State({ m }: { m: GroupMoney }) {
  if (m.debt) return <Badge color="red" variant="light" size="lg" tt="none">Qarz {som(m.debt)}</Badge>;
  if (m.left) return <Badge color="gray" variant="light" size="lg" tt="none">{m.due ? `${until(m.due)} ` : ''}{som(m.left)}</Badge>;
  if (m.credit) return <Badge color="brand" variant="light" size="lg" tt="none">Ortiqcha {som(m.credit)}</Badge>;
  return m.charges.some((c) => c.amount) || m.receipts.length ? <Badge color="green" variant="light" size="lg" tt="none">To'langan</Badge> : null;
}

/** O'quvchi tanlanmagan bo'lsa, avval uni qidiradi. */
export function PaySheet({ student, group, back = false, onClose }: { student?: Who; group?: number; back?: boolean; onClose: () => void }) {
  const [who, setWho] = useState(student);
  return (
    <Sheet opened onClose={onClose} title={who ? `${who.name}: ${back ? 'pul qaytarish' : "to'lov"}` : "To'lov qabul qilish"}>
      {who ? <PayForm key={who.id} who={who} group={group} back={back} onClose={onClose} /> : <Find onPick={setWho} />}
    </Sheet>
  );
}
export function Find({ label = "Kim to'layapti?", onPick }: { label?: string; onPick: (s: Who) => void }) {
  const [text, setText] = useState(''); const [q] = useDebouncedValue(text.trim(), 300); const { of } = useMyGroups();
  const list = useStudents({ q: q || undefined }, { query: { placeholderData: keepPreviousData } });
  return (
    <Stack gap="xs">
      <TextInput data-autofocus label={label} placeholder="O'quvchi ismi yoki telefoni" value={text} onChange={(e) => setText(e.currentTarget.value)} />
      <Load of={list}>{(d) => (d.rows.length ? <div>{d.rows.slice(0, 8).map((s) => <button key={s.id} type="button" className="line pickline" onClick={() => onPick(s)}><Face name={s.name} size={36} /><span><Text size="sm" fw={600}>{s.name}</Text><Text size="xs" c="dimmed">{s.enrolls.filter((e) => !e.to).map((e) => of(e.group_id)?.name).filter(Boolean).join(', ') || "Guruhi yo'q"}</Text></span></button>)}</div> : <Empty>Topilmadi</Empty>)}</Load>
    </Stack>
  );
}
function PayForm({ who, group, back, onClose }: { who: Who; group?: number; back: boolean; onClose: () => void }) {
  const list = useStudentMoney(who.id);
  return <Load of={list}>{(all) => (all.length ? <PayFields who={who} all={all} group={group} back={back} onClose={onClose} /> : <Empty>O'quvchi hech qaysi guruhda o'qimagan</Empty>)}</Load>;
}
function PayFields({ who, all, group, back, onClose }: { who: Who; all: GroupMoney[]; group?: number; back: boolean; onClose: () => void }) {
  const save = useSave(); const { of } = useMyGroups(); const methods = useMethods();
  const need = (m: GroupMoney) => (back ? m.credit : m.debt + m.left);
  const [gid, setGid] = useState(group ?? [...all].sort((a, b) => b.debt - a.debt || need(b) - need(a))[0].group_id); const m = all.find((x) => x.group_id === gid) ?? all[0];
  const [typed, setTyped] = useState<number | string>(); const amount = typed ?? (need(m) || '');
  const [picked, setPicked] = useState<number>(); const method = picked ?? methods.live[0]?.id;
  const [day, setDay] = useState(today()); const [note, setNote] = useState('');
  const [key] = useState(() => crypto.randomUUID()); // qayta bosilsa ham bitta to'lov
  const submit = () => {
    if (!(Number(amount) > 0)) return save.setError('Summani yozing');
    if (!method) return save.setError("To'lov turini tanlang");
    save.run(() => createReceipt({ student_id: who.id, group_id: m.group_id, amount: Number(amount), method_id: method, day, note, key, back }), `${som(Number(amount))} ${back ? 'qaytarildi' : 'qabul qilindi'}`, onClose);
  };
  return (
    <Form save={save} submit={submit} label={back ? 'Pulni qaytarish' : 'Qabul qilish'}>
      {all.length > 1 && <Select label="Guruh" allowDeselect={false} data={all.map((x) => ({ value: String(x.group_id), label: of(x.group_id)?.name ?? '' }))} value={String(m.group_id)} onChange={(v) => { setGid(Number(v)); setTyped(undefined); }} />}
      <Row justify="space-between">{all.length > 1 ? <span /> : <Text size="sm">{of(m.group_id)?.name}</Text>}<State m={m} /></Row>
      <NumberInput size="md" label="Summa" placeholder="300 000" withAsterisk data-autofocus min={0} step={10_000} allowDecimal={false} allowNegative={false} thousandSeparator=" " suffix=" so'm" value={amount} onChange={setTyped} />
      <div role="group" aria-label="To'lov turi"><Text size="sm" fw={500} mb={6}>To'lov turi</Text><Row gap={8}>{methods.live.map((x) => <button key={x.id} type="button" className="chip" aria-pressed={x.id === method} onClick={() => setPicked(x.id)}>{x.name}</button>)}</Row></div>
      <Day label="Sana" value={day} min={addDays(today(), -31)} max={today()} onChange={setDay} />
      <TextInput label="Izoh" placeholder="Ixtiyoriy" maxLength={300} value={note} onChange={(e) => setNote(e.currentTarget.value)} />
    </Form>
  );
}
function CancelSheet({ r, onClose }: { r: ReceiptRow; onClose: () => void }) {
  const save = useSave(); const [reason, setReason] = useState('');
  return (
    <Sheet opened onClose={onClose} title={`${som(r.amount)}: bekor qilish`}>
      <Form save={save} label="Bekor qilish" submit={() => (reason.trim() ? save.run(() => cancelReceipt(r.id, { reason }), 'Bekor qilindi', onClose) : save.setError('Sababini yozing'))}>
        <Text size="sm">{r.name}, {dayText(r.day)}. Yozuv o'chmaydi: tarixda bekor qilingani va sababi ko'rinib turadi.</Text>
        <Textarea label="Sababi" placeholder="Masalan: summa adashib yozilgan" withAsterisk data-autofocus autosize minRows={2} maxLength={300} value={reason} onChange={(e) => setReason(e.currentTarget.value)} />
      </Form>
    </Sheet>
  );
}

/** Bitta to'lov. person: umumiy ro'yxatda kimniki ekani ham kerak. */
function Receipt({ r, person, onCancel }: { r: ReceiptRow; person?: boolean; onCancel: (r: ReceiptRow) => void }) {
  const { can } = useMine(); const { of } = useMyGroups(); const methods = useMethods(); const about = r.reversal ? 'Bekor qilindi' : r.back ? 'Qaytarildi' : '';
  const facts = [person && of(r.group_id)?.name, methods.of(r.method_id), dayText(r.day), r.who].filter(Boolean).join(', ');
  return (
    <div className="line" data-receipt={r.id}>
      {person && <Face name={r.name} size={38} />}
      <div style={{ flex: 1, minWidth: 0 }}>
        {person && <Text component={Link} to={`/oquvchilar/${r.student_id}`} size="sm" fw={600} style={{ overflowWrap: 'anywhere' }}>{r.name}</Text>}
        <Text size={person ? 'xs' : 'sm'} c={person ? 'dimmed' : undefined}>{facts}</Text>
        {(about || r.note) && <Text size="xs" c="dimmed" style={{ overflowWrap: 'anywhere' }}>{[about, r.note].filter(Boolean).join(': ')}</Text>}
      </div>
      <div style={{ textAlign: 'right', flex: 'none' }}>
        <Text size="sm" fw={600} td={r.cancelled ? 'line-through' : undefined}>{r.back ? '−' : ''}{num(r.amount)}</Text>
        {r.cancelled && <Text size="xs" c="dimmed">bekor qilingan</Text>}
      </div>
      {can('tolovlar', 2) && can('arxiv') && !r.cancelled && !r.reversal && <IconBtn label={`${som(r.amount)}: bekor qilish`} icon={IconArrowBackUp} onClick={() => onCancel(r)} />}
    </div>
  );
}

/** O'quvchi sahifasidagi pul: har guruhga holati, oylari va to'lovlari. */
export function StudentMoney({ who }: { who: Who }) {
  const list = useStudentMoney(who.id); const { of } = useMyGroups(); const { can } = useMine();
  const [pay, setPay] = useState<{ group: number; back?: boolean }>(); const [away, setAway] = useState<ReceiptRow>(); const [open, setOpen] = useState<number>();
  return (
    <Card icon={IconCash} title="To'lovlar">
      <Load of={list}>{(all) => {
        const shown = all.filter((m) => m.opening || m.charges.length || m.receipts.length);
        if (!shown.length) return <Text size="sm" c="dimmed">Hali hisoblangan pul yo'q</Text>;
        return <Stack gap="lg">{shown.map((m) => { const g = of(m.group_id); const more = open === m.group_id; return (
          <div key={m.group_id} data-money={m.group_id}>
            <Row justify="space-between">{g && <Text component="span" fw={600}><GroupTag g={g} /></Text>}<State m={m} /></Row>
            <Row gap="sm" mt="sm">
              {can('tolovlar', 2) && <Button size="sm" leftSection={<IconPlus size={16} />} onClick={() => setPay({ group: m.group_id })}>To'lov</Button>}
              {can('tolovlar', 2) && can('arxiv') && m.credit > 0 && <Button size="sm" variant="default" onClick={() => setPay({ group: m.group_id, back: true })}>Pulni qaytarish</Button>}
              <Button size="sm" variant="default" aria-expanded={more} onClick={() => setOpen(more ? undefined : m.group_id)}>{more ? 'Yopish' : 'Oylar va tarix'}</Button>
            </Row>
            <Collapse expanded={more}>
              <SimpleGrid cols={{ base: 1, sm: 2 }} mt="md">
                <div><Text size="sm" fw={600}>Hisoblangan</Text>
                  {m.charges.map((c) => <Line key={c.month} title={monthText(c.month.slice(0, 7))} sub={<>{!c.amount ? "To'lov yo'q" : c.lessons === c.of_lessons ? `${until(c.due)} to'lanadi` : `${c.of_lessons} darsdan ${c.lessons} tasi uchun, ${until(c.due)}`}{c.discount > 0 && <><br />Chegirma −{som(c.discount)}</>}</>} right={<Text size="sm" fw={600}>{num(c.amount)}</Text>} />)}
                  {m.opening > 0 && <Line title="Daftardagi eski qarz" right={<Text size="sm" fw={600}>{num(m.opening)}</Text>} />}
                </div>
                <div><Text size="sm" fw={600}>To'langan</Text>{m.receipts.length ? m.receipts.map((r) => <Receipt key={r.id} r={r} onCancel={setAway} />) : <Text size="sm" c="dimmed" py={11}>Hali to'lov yo'q</Text>}</div>
              </SimpleGrid>
            </Collapse>
          </div>); })}</Stack>;
      }}</Load>
      {pay && <PaySheet student={who} {...pay} onClose={() => setPay(undefined)} />}
      {away && <CancelSheet r={away} onClose={() => setAway(undefined)} />}
    </Card>
  );
}

export const Kpi = ({ label, value, hint, to, red }: { label: string; value: ReactNode; hint?: string; to?: string; red?: boolean }) => {
  const body = <><Text size="sm" c="dimmed">{label}</Text><Text fz={24} fw={700} lh={1.25} c={red ? 'red' : undefined} style={{ whiteSpace: 'nowrap' }}>{value}</Text>{hint && <Text size="xs" c="dimmed">{hint}</Text>}</>;
  return to ? <Link to={to} className="card kpi">{body}</Link> : <div className="card kpi">{body}</div>;
};
/** Shu oy: qancha hisoblandi, qancha tushdi, qancha qarz. Bosh sahifada ham turadi. */
export function MoneyNow() {
  const d = useOverview().data; const month = today().slice(0, 7);
  if (!d) return null;
  const share = d.charged ? `${Math.round((d.income / d.charged) * 100)}%, hisoblangani ${num(d.charged)}` : "Hali hisoblangan pul yo'q";
  return (
    <SimpleGrid cols={{ base: 1, xs: 2 }} spacing="sm">
      <Kpi to={`/tolovlar?oy=${month}`} label={`${monthText(month).split(' ')[0]}da tushdi`} value={som(d.income)} hint={share} />
      <Kpi to="/qarzdorlar" label="Qarz" value={som(d.debt)} hint={d.debtors ? `${d.debtors} o'quvchi` : "Qarzdor yo'q"} red={d.debt > 0} />
    </SimpleGrid>
  );
}

export function GroupFilter() {
  const { live } = useMyGroups(); const { get, put } = useQuery();
  return live.length > 1 && <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="Guruh" placeholder="Guruh" clearable searchable data={live.map((g) => ({ value: String(g.id), label: g.name }))} value={get('guruh') ?? null} onChange={(v) => put({ guruh: v, sahifa: null })} />;
}

export function Payments() {
  const { get, put, page } = useQuery(); const { can } = useMine(); const { of } = useMyGroups(); const methods = useMethods(); const save = useSave();
  const [pay, setPay] = useState(false); const [away, setAway] = useState<ReceiptRow>(); const now = today().slice(0, 7);
  const oy = get('oy'); const filter = { month: oy ? `${oy}-01` : undefined, method: Number(get('usul')) || undefined, group: Number(get('guruh')) || undefined, q: get('q') };
  const list = useReceipts({ ...filter, page }, { query: { placeholderData: keepPreviousData } });
  const excel = () => save.run(async () => {
    const rows: ReceiptRow[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await receipts({ ...filter, page: i }); rows.push(...d.rows); pages = d.pages; }
    await (await import('../excel')).toExcel("To'lovlar", ['Sana', "O'quvchi", 'Guruh', "To'lov turi", "Summa, so'm", 'Izoh', 'Kim yozdi'], rows.map((r) => [r.day, r.name, of(r.group_id)?.name, methods.of(r.method_id), r.back ? -r.amount : r.amount, r.note, r.who]));
  });
  return (
    <>
      <Head title="To'lovlar" hint={list.data && `${list.data.total} ta, jami ${som(list.data.sum)}`}>
        {can('excel') && !!list.data?.total && <Button variant="default" loading={save.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}
        {can('tolovlar', 2) && can('oquvchilar') && <Button leftSection={<IconPlus size={18} />} onClick={() => setPay(true)}>To'lov qabul qilish</Button>}
      </Head>
      <Stack gap="md">
        <MoneyNow />
        <Row gap="sm">
          <Search placeholder="O'quvchi ismi" />
          <Select flex="1 1 130px" maw={{ sm: 200 }} aria-label="Oy" placeholder="Oy" clearable data={Array.from({ length: 12 }, (_, i) => addMonths(now, -i)).map((x) => ({ value: x, label: monthText(x) }))} value={oy ?? null} onChange={(v) => put({ oy: v, sahifa: null })} />
          <Select flex="1 1 130px" maw={{ sm: 180 }} aria-label="To'lov turi" placeholder="To'lov turi" clearable data={methods.live.map((x) => ({ value: String(x.id), label: x.name }))} value={get('usul') ?? null} onChange={(v) => put({ usul: v, sahifa: null })} />
          <GroupFilter />
        </Row>
        <Fail text={save.error} />
        <Card><Load of={list}>{(d) => (d.rows.length ? <><div>{d.rows.map((r) => <Receipt key={r.id} r={r} person onCancel={setAway} />)}</div><Pages total={d.pages} value={page} onChange={(n) => put({ sahifa: String(n) })} /></> : <Empty>To'lov topilmadi</Empty>)}</Load></Card>
      </Stack>
      {pay && <PaySheet onClose={() => setPay(false)} />}
      {away && <CancelSheet r={away} onClose={() => setAway(undefined)} />}
    </>
  );
}

export function Debtors() {
  const { get, put, page } = useQuery(); const { can, settings } = useMine(); const { of } = useMyGroups(); const save = useSave(); const [pay, setPay] = useState<Debtor>(); const due = useOverview().data?.due_day;
  const filter = { group: Number(get('guruh')) || undefined, q: get('q') };
  const list = useDebtors({ ...filter, page }, { query: { placeholderData: keepPreviousData } });
  const excel = () => save.run(async () => {
    const rows: Debtor[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await debtors({ ...filter, page: i }); rows.push(...d.rows); pages = d.pages; }
    await (await import('../excel')).toExcel('Qarzdorlar', ["O'quvchi", 'Guruh', "Qarzi, so'm", 'Ota-onasi', 'Ota-ona telefoni', "O'quvchi telefoni"], rows.map((r) => [r.name, of(r.group_id)?.name, r.debt, r.parent_name, r.parent_phone && phoneText(r.parent_phone), r.phone && phoneText(r.phone)]));
  });
  return (
    <>
      <Head title="Qarzdorlar" hint={list.data && (list.data.people ? `${list.data.people} o'quvchi, jami ${som(list.data.sum)}` : "Muddati o'tgan qarz yo'q")}>
        {can('excel') && !!list.data?.people && <Button variant="default" loading={save.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}
      </Head>
      <Stack gap="md">
        <Row gap="sm">
          <Search placeholder="O'quvchi ismi" />
          <GroupFilter />
          {settings && can('tolovlar', 2) && due && <Select flex="1 1 200px" maw={{ sm: 260 }} aria-label="To'lov kuni" allowDeselect={false} disabled={save.busy} data={Array.from({ length: 28 }, (_, i) => ({ value: String(i + 1), label: `Har oyning ${i + 1}-kunigacha` }))} value={String(due)} onChange={(v) => save.run(() => saveDueDay({ due_day: Number(v) }), 'Keyingi hisoblardan ishlaydi')} />}
        </Row>
        <Fail text={save.error} />
        <Card><Load of={list}>{(d) => (d.rows.length ? <><div className="rows">{d.rows.map((x) => { const g = of(x.group_id); const tel = x.parent_phone ?? x.phone; return (
          <div key={`${x.student_id}-${x.group_id}`} className="risk">
            <Line to={can('oquvchilar') ? `/oquvchilar/${x.student_id}` : undefined} left={<Face name={x.name} size={42} />} title={x.name} right={<Text fw={700} c="red">{som(x.debt)}</Text>} sub={<Row gap={8} mt={2}>{g && <GroupTag g={g} />}{x.archived && <span>arxivda</span>}</Row>} />
            <Row gap={8}>
              {tel && <Button component="a" href={`tel:+998${tel}`} variant="default" size="sm" leftSection={<IconPhone size={16} />} title={phoneText(tel)}>{x.parent_phone ? 'Ota-onasi' : "O'quvchi"}</Button>}
              {can('tolovlar', 2) && <Button size="sm" onClick={() => setPay(x)}>To'lov</Button>}
            </Row>
          </div>); })}</div><Pages total={d.pages} value={page} onChange={(n) => put({ sahifa: String(n) })} /></> : <Empty>{filter.q || filter.group ? 'Topilmadi' : "Muddati o'tgan qarz yo'q"}</Empty>)}</Load></Card>
      </Stack>
      {pay && <PaySheet student={{ id: pay.student_id, name: pay.name }} group={pay.group_id} onClose={() => setPay(undefined)} />}
    </>
  );
}
