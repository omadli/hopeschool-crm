// Kassa: naqd pul sanab yopiladi. Bo'lishi kerak summani server hisoblaydi va yopishda qayta tekshiradi.
import { Alert, Badge, Button, Group as Row, NumberInput, Select, SimpleGrid, Stack, Text, TextInput } from '@mantine/core';
import { IconDownload, IconLock, IconPlus } from '@tabler/icons-react';
import { keepPreviousData, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { closeTill, type CloseRow, type Till as TillRow, tillCloses, useBranches, useExpenses, useTillCloses, useTills } from '../api.gen';
import { dayText, num, today, useMine, useSave, when } from '../lib';
import { Card, Empty, Fail, Form, Head, Line, Load, Pages, Sheet, useQuery } from '../ui';
import { ExpenseSheet, useCosts } from './Finance';
import { som } from './Money';

const signed = (n: number) => `${n > 0 ? '+' : n < 0 ? '−' : ''}${num(Math.abs(n))}`;
const minus = (n: number) => (n < 0 ? `−${som(-n)}` : som(n));
const sumInput = { size: 'md', min: 0, step: 10_000, allowDecimal: false, allowNegative: false, thousandSeparator: ' ', suffix: " so'm" } as const;

function CloseSheet({ t, name, onClose }: { t: TillRow; name: string; onClose: () => void }) {
  const save = useSave(); const all = useQueryClient();
  const [counted, setCounted] = useState<number | string>(''); const [handed, setHanded] = useState<number | string>(''); const [note, setNote] = useState('');
  const typed = counted !== ''; const diff = Number(counted) - t.must; const given = Number(handed) || 0;
  const submit = () => {
    if (!typed) return save.setError('Pulni sanab, summani yozing');
    if (given > Number(counted)) return save.setError("Sanalgan puldan ko'p topshirilmaydi");
    if (diff && !note.trim()) return save.setError('Farq sababini yozing');
    // Rad javobi shu orada to'lov yozilganini bildirishi mumkin: summa yangilanib ko'rinsin.
    save.run(() => closeTill(t.branch_id, { last_id: t.last_id, must: t.must, counted: Number(counted), handed: given, note }).catch(async (e) => { await all.invalidateQueries(); throw e; }), `${name}: kassa yopildi`, onClose);
  };
  return (
    <Sheet opened onClose={onClose} title={`${name}: kassani yopish`}>
      <Form save={save} submit={submit} label="Kassani yopish">
        <div className="note"><Text size="sm">Kassada bo'lishi kerak</Text><Text fw={700} size="xl">{minus(t.must)}</Text></div>
        <NumberInput {...sumInput} label="Sanaganingizda necha pul chiqdi?" placeholder="1 250 000" withAsterisk data-autofocus value={counted} onChange={setCounted} />
        {typed && <Alert py="xs" color={!diff ? 'green' : diff < 0 ? 'red' : 'yellow'}>{!diff ? "To'g'ri chiqdi" : <>{diff < 0 ? 'Kam chiqdi' : 'Ortiqcha chiqdi'}: <b>{som(Math.abs(diff))}</b></>}</Alert>}
        <TextInput label={typed && diff ? 'Farq sababi' : 'Izoh'} withAsterisk={typed && !!diff} placeholder={typed && diff ? 'Qaytimda adashilgan' : 'Ixtiyoriy'} maxLength={300} value={note} onChange={(e) => setNote(e.currentTarget.value)} />
        <NumberInput {...sumInput} label="Rahbarga topshirildi" description={typed && given <= Number(counted) ? `Kassada qoladi: ${som(Number(counted) - given)}` : "Topshirilmasa, bo'sh qoldiring"} placeholder="0" value={handed} onChange={setHanded} />
        <Text size="xs" c="dimmed">Yopilgandan keyin o'zgartirib bo'lmaydi. Xato bo'lsa, keyingi yopishda farq bo'lib chiqadi.</Text>
      </Form>
    </Sheet>
  );
}

/** Kassirning o'zi yozganlari ko'rinsin: "Kirim va chiqim" unga yopiq. */
function Spent() {
  const costs = useCosts(); const [page, setPage] = useState(1); const list = useExpenses({ page }, { query: { placeholderData: keepPreviousData } });
  return (
    <Card title="Kassadan xarajatlar"><Load of={list}>{(d) => (d.rows.length ? <><div className="rows">{d.rows.map((x) => (
      <Line key={x.id} title={costs.of(x.kind_id)?.name} sub={<>{dayText(x.day)}, {x.who}{(x.reversal || x.note) && <><br />{[x.reversal && 'Bekor qilindi', x.note].filter(Boolean).join(': ')}</>}</>}
        right={<Text size="sm" fw={600} td={x.cancelled ? 'line-through' : undefined}>{x.reversal ? '−' : ''}{num(x.amount)}</Text>} />))}</div><Pages total={d.pages} value={page} onChange={setPage} /></> : <Empty>Hali yozilmagan</Empty>)}</Load></Card>
  );
}

export function Till() {
  const { get, put, page } = useQuery(); const { can } = useMine(); const branches = useBranches().data; const list = useTills(); const save = useSave(); const [open, setOpen] = useState<number>(); const [adding, setAdding] = useState(false);
  const nameOf = (id: number) => branches?.find((b) => b.id === id)?.name ?? ''; const now = today(); const many = (list.data?.length ?? 0) > 1; const wrong = get('farq') === 'ha';
  const filter = { branch: Number(get('filial')) || undefined, wrong: wrong || undefined };
  const closes = useTillCloses({ ...filter, page }, { query: { placeholderData: keepPreviousData } });
  const excel = () => save.run(async () => {
    const rows: CloseRow[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await tillCloses({ ...filter, page: i }); rows.push(...d.rows); pages = d.pages; }
    await (await import('../excel')).toExcel('Kassa', ['Sana', 'Filial', 'Boshida', 'Kirim', 'Qaytarilgan', 'Xarajat', 'Sanaldi', 'Farq', 'Topshirildi', 'Qoldi', 'Izoh', 'Kim yopdi'], rows.map((c) => [c.day, nameOf(c.branch_id), c.opening, c.income, c.outgo, c.spent, c.counted, c.diff, c.handed, c.counted - c.handed, c.note, c.who]));
  });
  const row = (label: string, value: string) => <Row justify="space-between" py={4}><Text size="sm">{label}</Text><Text size="sm" fw={600}>{value}</Text></Row>;
  const picked = list.data?.find((t) => t.branch_id === open);
  return (
    <>
      <Head title="Kassa" hint="Faqat naqd pul. Kun oxirida sanab yopiladi">
        {can('excel') && !!closes.data?.total && <Button variant="default" loading={save.busy} leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}
        <Button leftSection={<IconPlus size={18} />} onClick={() => setAdding(true)}>Xarajat yozish</Button>
      </Head>
      <Stack gap="md">
        <Fail text={save.error} />
        <Load of={list}>{(d) => (d.length ? <SimpleGrid cols={{ base: 1, md: many ? 2 : 1 }} spacing="md">{d.map((t) => { const done = t.last_day === now && !t.income && !t.outgo && !t.spent; return (
          <div key={t.branch_id} data-till={t.branch_id}><Card title={nameOf(t.branch_id)} right={done && <Badge variant="light" size="lg" color="green" tt="none">Bugun yopilgan</Badge>}>
            <Text size="sm" c="dimmed">Kassada bo'lishi kerak</Text><Text fw={700} fz={28} mb="sm">{minus(t.must)}</Text>
            {row(t.last_day ? `${dayText(t.last_day)}da qolgan` : 'Boshida', num(t.opening))}{row('Naqd kirim', signed(t.income))}{row('Naqd qaytarilgan', signed(-t.outgo))}{row('Kassadan xarajat', signed(-t.spent))}
            <Button mt="md" size="md" fullWidth variant={done ? 'default' : 'filled'} leftSection={<IconLock size={18} />} onClick={() => setOpen(t.branch_id)}>{done ? 'Qayta sanash' : 'Kassani yopish'}</Button>
          </Card></div>); })}</SimpleGrid> : <Empty>Filial yo'q</Empty>)}</Load>
        {!can('moliya') && <Spent />}
        <Card title="Yopilgan kassalar">
          <Row gap="sm" mb="sm">
            {many && <Select flex="1 1 160px" maw={{ sm: 240 }} aria-label="Filial" placeholder="Filial" clearable data={list.data?.map((t) => ({ value: String(t.branch_id), label: nameOf(t.branch_id) }))} value={get('filial') ?? null} onChange={(v) => put({ filial: v, sahifa: null })} />}
            <button type="button" className="chip" aria-pressed={wrong} onClick={() => put({ farq: wrong ? null : 'ha', sahifa: null })}>Farq chiqqanlari</button>
          </Row>
          <Load of={closes}>{(d) => (d.rows.length ? <><div className="rows">{d.rows.map((c) => (
            <Line key={c.id} title={when(c.at)} sub={<>{many && `${nameOf(c.branch_id)}. `}{c.who}<br />Topshirildi {num(c.handed)}, kassada qoldi {num(c.counted - c.handed)}{c.note && <><br />{c.note}</>}</>}
              right={<Stack gap={5} align="flex-end"><Text size="sm" fw={700}>{som(c.counted)}</Text><Badge variant="light" tt="none" color={!c.diff ? 'green' : c.diff < 0 ? 'red' : 'yellow'}>{c.diff ? `Farq ${signed(c.diff)}` : "To'g'ri"}</Badge></Stack>} />))}</div><Pages total={d.pages} value={page} onChange={(n) => put({ sahifa: String(n) })} /></> : <Empty>{wrong ? "Farq chiqqani yo'q" : 'Hali yopilmagan'}</Empty>)}</Load>
        </Card>
      </Stack>
      {adding && <ExpenseSheet onClose={() => setAdding(false)} />}
      {picked && <CloseSheet t={picked} name={nameOf(picked.branch_id)} onClose={() => setOpen(undefined)} />}
    </>
  );
}
