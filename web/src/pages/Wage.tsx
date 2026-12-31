// Maosh: hisobni server qiladi. Bu yerda ko'rsatiladi, stavka qo'yiladi, pul beriladi va oy yopiladi.
import { ActionIcon, Badge, Button, Group as Row, NumberInput, Select, SimpleGrid, Stack, Table, Text, TextInput } from '@mantine/core';
import { IconArrowBackUp, IconDownload, IconLock, IconLockOpen, IconPercentage, IconWallet } from '@tabler/icons-react';
import { keepPreviousData, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { Link, useParams } from 'react-router';
import { closeWage, Pay, payWage, type Payout, reopenWage, saveRate, useWageOne, useWages, type WageMonth, type WagePerson, type WageRow } from '../api.gen';
import { addDays, addMonths, dayText, monthText, num, today, useMine, useSave } from '../lib';
import { Day } from '../study';
import { Card, Empty, Face, Fail, Form, Head, Line, Load, Sheet, useQuery } from '../ui';
import { boxesOf, CancelSheet, Chips, usePlaces } from './Finance';
import { Kpi, som } from './Money';

const minus = (n: number) => (n < 0 ? `−${num(-n)}` : num(n));
const signed = (n: number) => `${minus(n)} so'm`;
const total = (m: WageMonth) => m.amount + m.extra;
const left = (m: WageMonth) => total(m) - m.paid;
const rateText = (kind: Pay | null | undefined, value: number) => (!kind ? 'Stavkasi belgilanmagan' : kind === Pay.fixed ? `Oyiga ${som(value)}` : kind === Pay.lesson ? `Har dars ${som(value)}` : `Guruh pulidan ${value}%`);
const KINDS = [{ id: Pay.fixed, name: "Oyiga qat'iy" }, { id: Pay.lesson, name: 'Har dars uchun' }, { id: Pay.percent, name: 'Guruh pulidan foiz' }];
const sumInput = { size: 'md', step: 10_000, allowDecimal: false, thousandSeparator: ' ', suffix: " so'm" } as const;

function State({ m }: { m: WageMonth }) {
  const n = left(m);
  return n > 0 ? <Badge variant="light" color="gray" tt="none">Qoldi {num(n)}</Badge> : n < 0 ? <Badge variant="light" color="yellow" tt="none">Ortiqcha {num(-n)}</Badge> : m.paid ? <Badge variant="light" color="green" tt="none">Berilgan</Badge> : null;
}
function MonthPick() {
  const { get, put } = useQuery(); const now = today().slice(0, 7);
  return <Select w={{ base: '100%', xs: 200 }} aria-label="Oy" allowDeselect={false} data={Array.from({ length: 12 }, (_, i) => addMonths(now, -i)).map((x) => ({ value: x, label: monthText(x) }))} value={get('oy') ?? now} onChange={(v) => put({ oy: v === now ? null : v })} />;
}

function RateSheet({ w, onClose }: { w: WagePerson; onClose: () => void }) {
  const save = useSave(); const [kind, setKind] = useState<Pay | undefined>(w.kind ?? undefined); const [value, setValue] = useState<number | string>(w.value || ''); const percent = kind === Pay.percent;
  const submit = () => {
    if (!kind) return save.setError('Turini tanlang');
    if (!(Number(value) > 0)) return save.setError(percent ? 'Foizni yozing' : 'Summani yozing');
    save.run(() => saveRate(w.id, { kind, value: Number(value) }), 'Saqlandi', onClose);
  };
  return (
    <Sheet opened onClose={onClose} title={`${w.name}: stavka`}>
      <Form save={save} submit={submit}>
        <Chips label="Maosh turi" list={KINDS} value={kind} onPick={(k) => { setKind(k); setValue(k === w.kind ? w.value : ''); }} />
        {kind && (percent
          ? <NumberInput size="md" label="Foiz" description="Shu oyda guruhlariga tushgan puldan" placeholder="40" withAsterisk min={0} max={100} allowDecimal={false} allowNegative={false} suffix="%" value={value} onChange={setValue} />
          : <NumberInput {...sumInput} min={0} allowNegative={false} label={kind === Pay.lesson ? 'Bitta dars uchun' : 'Bir oy uchun'} description={kind === Pay.lesson ? 'Faqat davomati kiritilgan dars sanaladi' : undefined} placeholder={kind === Pay.lesson ? '50 000' : '3 000 000'} withAsterisk value={value} onChange={setValue} />)}
        <Text size="sm" c="dimmed">Yopilmagan oylar ham shu stavkada hisoblanadi. Eski oylar o'zgarmasin desangiz, avval ularni yoping.</Text>
        {w.kind && <Button variant="default" disabled={save.busy} onClick={() => save.run(() => saveRate(w.id, { kind: null, value: 0 }), 'Stavka olib tashlandi', onClose)}>Maosh hisoblanmasin</Button>}
      </Form>
    </Sheet>
  );
}
function PaySheet({ w, m, onClose }: { w: WagePerson; m: WageMonth; onClose: () => void }) {
  const save = useSave(); const places = usePlaces(); const [amount, setAmount] = useState<number | string>(left(m) > 0 ? left(m) : ''); const [from, setFrom] = useState<string>(); const [day, setDay] = useState(today()); const [note, setNote] = useState('');
  const [key] = useState(() => crypto.randomUUID()); // qayta bosilsa ham bitta yozuv
  const cash = from !== 'karta'; const over = Number(amount) > left(m);
  const submit = () => {
    if (!(Number(amount) > 0)) return save.setError('Summani yozing');
    if (!from) return save.setError('Pul qayerdan olinganini tanlang');
    save.run(() => payWage(w.id, { month: m.month, amount: Number(amount), cash, branch_id: cash ? Number(from) : null, day, note, key }), `${som(Number(amount))} berildi`, onClose);
  };
  return (
    <Sheet opened onClose={onClose} title={`${w.name}: maosh berish`}>
      <Form save={save} submit={submit}>
        <div className="note"><Text size="sm">{monthText(m.month.slice(0, 7))} uchun qoldi</Text><Text fw={700} size="xl">{signed(left(m))}</Text></div>
        <NumberInput {...sumInput} min={0} allowNegative={false} label="Summa" placeholder="1 000 000" withAsterisk data-autofocus value={amount} onChange={setAmount} description={over && Number(amount) > 0 ? "Hisoblanganidan ko'p, avans bo'lib yoziladi" : undefined} />
        <Chips label="Pul qayerdan olindi" list={boxesOf(places.live)} value={from} onPick={setFrom} />
        <Day label="Sana" value={day} min={addDays(today(), -31)} max={today()} onChange={setDay} />
        <TextInput label="Izoh" placeholder="Avans" maxLength={300} value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      </Form>
    </Sheet>
  );
}
function CloseSheet({ w, m, onClose }: { w: WagePerson; m: WageMonth; onClose: () => void }) {
  const save = useSave(); const all = useQueryClient(); const [way, setWay] = useState<'yoq' | 'plus' | 'minus'>('yoq'); const [sum, setSum] = useState<number | string>(''); const [note, setNote] = useState('');
  const extra = way === 'yoq' ? 0 : (Number(sum) || 0) * (way === 'plus' ? 1 : -1);
  const submit = () => {
    if (way !== 'yoq' && !extra) return save.setError('Summani yozing');
    if (extra && !note.trim()) return save.setError('Sababini yozing');
    // Shu orada davomat yoki to'lov kiritilgan bo'lsa, server rad etadi: yangi summa ko'rinsin.
    save.run(() => closeWage(w.id, { month: m.month, amount: m.amount, extra, note: extra ? note : '' }).catch(async (e) => { await all.invalidateQueries(); throw e; }), 'Oy yopildi', onClose);
  };
  return (
    <Sheet opened onClose={onClose} title={`${w.name}: ${monthText(m.month.slice(0, 7))} oyini yopish`}>
      <Form save={save} submit={submit} label="Oyni yopish">
        <div className="note"><Text size="sm">{extra ? `Hisoblandi ${signed(m.amount)}, jami` : 'Hisoblandi'}</Text><Text fw={700} size="xl">{signed(m.amount + extra)}</Text></div>
        <Chips label="Qo'shimcha" list={[{ id: 'yoq', name: "Yo'q" }, { id: 'plus', name: "Qo'shish" }, { id: 'minus', name: 'Ushlab qolish' }]} value={way} onPick={setWay} />
        {way !== 'yoq' && <><NumberInput {...sumInput} min={0} allowNegative={false} label="Summa" placeholder="200 000" withAsterisk value={sum} onChange={setSum} /><TextInput label="Sababi" placeholder={way === 'plus' ? 'Mukofot' : 'Darsga kelmagani uchun'} withAsterisk maxLength={300} value={note} onChange={(e) => setNote(e.currentTarget.value)} /></>}
        <Text size="sm" c="dimmed">Yopilgan oyga keyingi o'zgarishlar ta'sir qilmaydi: stavka, davomat, to'lov.</Text>
      </Form>
    </Sheet>
  );
}
function AgainSheet({ w, m, onClose }: { w: WagePerson; m: WageMonth; onClose: () => void }) {
  const save = useSave();
  return (
    <Sheet opened onClose={onClose} title={`${monthText(m.month.slice(0, 7))} oyini qayta ochish`}>
      <Form save={save} label="Qayta ochish" submit={() => save.run(() => reopenWage(w.id, { month: m.month }), 'Oy qayta ochildi', onClose)}>
        <Text size="sm">Maosh hozirgi stavka, davomat va to'lovlar bilan qayta hisoblanadi. Qo'shimcha yoki ushlanma olib tashlanadi, eski summasi tarixda qoladi. Berilgan pul o'zgarmaydi.</Text>
      </Form>
    </Sheet>
  );
}

function Person({ w }: { w: WagePerson }) {
  const { me, can } = useMine(); const { get } = useQuery(); const now = today().slice(0, 7); const oy = get('oy') ?? now; const m = w.months[0]; const mine = w.id === me.id;
  const [open, setOpen] = useState<'rate' | 'pay' | 'close' | 'again'>(); const [away, setAway] = useState<Payout>(); const close = () => setOpen(undefined);
  const pays = can('moliya', 2) && !me.teacher && (!mine || me.owner);
  const base = m.kind === Pay.lesson ? `${m.lessons} ta dars` : m.kind === Pay.percent ? `${signed(m.money)} dan ${m.value}%` : undefined;
  return (
    <>
      <Head title={mine && me.teacher ? 'Maoshim' : w.name} hint={rateText(w.kind, w.value)}>
        {me.owner && <Button variant="default" leftSection={<IconPercentage size={18} />} onClick={() => setOpen('rate')}>Stavka</Button>}
        {pays && <Button leftSection={<IconWallet size={18} />} onClick={() => setOpen('pay')}>Maosh berish</Button>}
      </Head>
      <Stack gap="md">
        <MonthPick />
        <SimpleGrid cols={{ base: 1, xs: 3 }} spacing="sm">
          <Kpi label="Hisoblandi" value={signed(total(m))} hint={base ?? rateText(m.kind, m.value)} />
          <Kpi label="Berildi" value={signed(m.paid)} hint={monthText(oy)} />
          <Kpi label={left(m) < 0 ? 'Ortiqcha berilgan' : 'Qoldi'} value={som(Math.abs(left(m)))} hint={m.closed ? 'Oy yopilgan' : oy === now ? 'Oy hali tugamagan' : 'Oy yopilmagan'} />
        </SimpleGrid>
        {!!m.extra && <Text size="sm">{m.extra > 0 ? "Qo'shildi" : 'Ushlab qolindi'}: <b>{som(Math.abs(m.extra))}</b>, {m.note}</Text>}
        {!!m.late && pays && <div className="note"><Text size="sm">Oy yopilgandan keyin davomat yoki to'lov o'zgargan. Hozir hisoblansa, farqi <b>{signed(m.late)}</b>. Kerak bo'lsa, oyni qayta oching.</Text></div>}
        {pays && m.kind && oy !== now && (m.closed
          ? can('arxiv') && <Row><Button variant="default" leftSection={<IconLockOpen size={18} />} onClick={() => setOpen('again')}>Oyni qayta ochish</Button></Row>
          : <Row><Button variant="default" leftSection={<IconLock size={18} />} onClick={() => setOpen('close')}>Oyni yopish</Button></Row>)}
        <SimpleGrid cols={{ base: 1, md: 2 }} spacing="md">
          <Card title="Guruhlar bo'yicha">{w.groups.length ? <div>{w.groups.map((g, i) => <Line key={i} title={g.name} sub={`${g.lessons} ta dars`} right={m.kind === Pay.percent && <Text size="sm" fw={600}>{minus(g.money)}</Text>} />)}</div> : <Empty>Bu oyda o'tilgan dars yo'q</Empty>}</Card>
          <Card title="Oxirgi 6 oy"><Table horizontalSpacing={4}><Table.Thead><Table.Tr><Table.Th>Oy</Table.Th><Table.Th ta="right">Hisoblandi</Table.Th><Table.Th ta="right">Berildi</Table.Th></Table.Tr></Table.Thead><Table.Tbody>{w.months.map((x) => <Table.Tr key={x.month}><Table.Td><Row gap={6} wrap="nowrap">{monthText(x.month.slice(0, 7)).split(' ')[0]}{x.closed && <IconLock size={14} aria-label="Yopilgan" />}</Row></Table.Td><Table.Td ta="right" style={{ whiteSpace: 'nowrap' }}>{minus(total(x))}</Table.Td><Table.Td ta="right" style={{ whiteSpace: 'nowrap' }}>{minus(x.paid)}</Table.Td></Table.Tr>)}</Table.Tbody></Table></Card>
        </SimpleGrid>
        <Card title="Berilgan pul" hint={monthText(oy)}>{w.payouts.length ? <div>{w.payouts.map((p) => (
          <Line key={p.id} title={dayText(p.day)} sub={<>{p.cash ? 'Kassadan naqd' : 'Karta yoki hisobdan'}, {p.who}{p.note && <><br />{p.note}</>}</>}
            right={<Row gap={10} wrap="nowrap"><div><Text size="sm" fw={600} td={p.cancelled ? 'line-through' : undefined}>{num(p.amount)}</Text>{p.cancelled && <Text size="xs" c="dimmed">bekor qilingan</Text>}</div>{pays && can('arxiv') && !p.cancelled && <ActionIcon variant="default" size={34} aria-label={`${som(p.amount)}: bekor qilish`} title="Bekor qilish" onClick={() => setAway(p)}><IconArrowBackUp size={17} /></ActionIcon>}</Row>} />))}</div> : <Empty>Hali berilmagan</Empty>}</Card>
      </Stack>
      {open === 'rate' && <RateSheet w={w} onClose={close} />}
      {open === 'pay' && <PaySheet w={w} m={m} onClose={close} />}
      {open === 'close' && <CloseSheet w={w} m={m} onClose={close} />}
      {open === 'again' && <AgainSheet w={w} m={m} onClose={close} />}
      {away && <CancelSheet x={away} name={`Maosh, ${w.name}`} onClose={() => setAway(undefined)} />}
    </>
  );
}
export function WagePage() {
  const { me } = useMine(); const { get } = useQuery(); const id = Number(useParams().id) || me.id!;
  const one = useWageOne(id, { month: `${get('oy') ?? today().slice(0, 7)}-01` }, { query: { placeholderData: keepPreviousData } });
  return <Load of={one}>{(w) => <Person w={w} />}</Load>;
}

/** Har kim alohida yopiladi: bittasi o'tmasa, oldingilari yopilganicha qoladi, qayta bosilsa davom etadi. */
function CloseAllSheet({ list, oy, onClose }: { list: WageRow[]; oy: string; onClose: () => void }) {
  const save = useSave(); const all = useQueryClient();
  const submit = () => save.run(async () => {
    try { for (const { id, now: m } of list) await closeWage(id, { month: m.month, amount: m.amount, extra: 0, note: '' }); } catch (e) { await all.invalidateQueries(); throw e; }
  }, `${monthText(oy)} yopildi`, onClose);
  return (
    <Sheet opened onClose={onClose} title={`${monthText(oy)}: hammaning oyini yopish`}>
      <Form save={save} submit={submit} label="Hammasini yopish">
        <div>{list.map(({ id, name, now: m }) => <Line key={id} title={name} right={<Text size="sm" fw={600}>{signed(m.amount)}</Text>} />)}</div>
        <Text size="sm" c="dimmed">Mukofot yoki ushlanma bo'lsa, avval o'sha xodimni o'z sahifasida yoping. Yopilgan oyga keyingi o'zgarishlar ta'sir qilmaydi.</Text>
      </Form>
    </Sheet>
  );
}

export function Wages() {
  const { get } = useQuery(); const { me, can } = useMine(); const [closing, setClosing] = useState(false); const places = usePlaces(); const save = useSave(); const oy = get('oy') ?? today().slice(0, 7);
  const list = useWages({ month: `${oy}-01` }, { query: { placeholderData: keepPreviousData } });
  const open = oy < today().slice(0, 7) && can('moliya', 2) && !me.teacher ? list.data?.filter((w) => w.now.kind && !w.now.closed && (w.id !== me.id || me.owner)) ?? [] : [];
  const excel = () => save.run(async () => (await import('../excel')).toExcel(`Maosh ${oy}`, ['Xodim', 'Filial', 'Stavkasi', 'Darslar', "Guruh puli, so'm", "Hisoblandi, so'm", "Qo'shimcha, so'm", "Berildi, so'm", "Qoldi, so'm", 'Oy yopilgan'], list.data!.map(({ name, branch_id, now: m }) => [name, branch_id ? places.of(branch_id) : 'Hamma filial', rateText(m.kind, m.value), m.lessons, m.money, m.amount, m.extra, m.paid, left(m), m.closed ? 'Ha' : "Yo'q"])));
  return (
    <>
      <Head title="Maosh" hint={monthText(oy)}>{can('excel') && !!list.data?.length && <Button variant="default" loading={save.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}{open.length > 0 && <Button variant="default" leftSection={<IconLock size={18} />} onClick={() => setClosing(true)}>Oyni yopish</Button>}</Head>
      <Stack gap="md">
        <MonthPick />
        <Fail text={save.error} />
        <Load of={list}>{(d) => { const add = (f: (m: WageMonth) => number) => d.reduce((a, r) => a + f(r.now), 0); return <>
          <SimpleGrid cols={{ base: 1, xs: 3 }} spacing="sm">
            <Kpi label="Hisoblandi" value={signed(add(total))} hint={`${d.length} xodim`} />
            <Kpi label="Berildi" value={signed(add((m) => m.paid))} hint="Shu oy uchun" />
            <Kpi label="Qoldi" value={som(add((m) => Math.max(left(m), 0)))} hint="Hali berilmagani" />
          </SimpleGrid>
          <Card title="Xodimlar">{d.length ? <div className="rows">{d.map(({ id, name, now: m }) => (
            <Link key={id} to={`/maosh/${id}${get('oy') ? `?oy=${oy}` : ''}`} className="line" data-wage={id}><Face name={name} /><div style={{ flex: 1, minWidth: 0 }}><Text size="sm" fw={600}>{name}</Text><Text size="xs" c="dimmed">{rateText(m.kind, m.value)}{m.kind === Pay.lesson && `, ${m.lessons} ta dars`}</Text></div>
              <Stack gap={4} align="flex-end"><Row gap={5} wrap="nowrap">{m.closed && <IconLock size={14} aria-label="Oy yopilgan" />}<Text size="sm" fw={700}>{minus(total(m))}</Text></Row><State m={m} /></Stack></Link>))}</div> : <Empty>Xodim yo'q</Empty>}</Card>
        </>; }}</Load>
      </Stack>
      {closing && <CloseAllSheet list={open} oy={oy} onClose={() => setClosing(false)} />}
    </>
  );
}
