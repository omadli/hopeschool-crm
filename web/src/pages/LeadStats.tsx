// Lidlar tahlili: qayergacha yetgan, nega rad etilgan, kim nima qilgan. Hisobni server qiladi.
import { Button, Grid, Group as Row, Progress, Stack, Table, Text } from '@mantine/core';
import { IconDownload } from '@tabler/icons-react';
import { keepPreviousData } from '@tanstack/react-query';
import { type CameStat, type LeadsParams, useLeadStats } from '../api.gen';
import { toExcel } from '../excel';
import { addDays, today, useMine } from '../lib';
import { Card, Empty, Load } from '../ui';
import { useItems } from './Leads';

export const SPANS = [['shu', 'Shu oy'], ['otgan', "O'tgan oy"], ['uch', '3 oy'], ['hammasi', 'Hammasi']] as const;
/** Lid kelgan kun bo'yicha. */
export function period(span?: string): { from?: string; to?: string } {
  const first = `${today().slice(0, 7)}-01`; const back = (n: number) => { const d = new Date(`${first}T00:00Z`); d.setUTCMonth(d.getUTCMonth() - n); return d.toISOString().slice(0, 10); };
  if (span === 'hammasi') return {};
  return span === 'otgan' ? { from: back(1), to: addDays(first, -1) } : { from: span === 'uch' ? back(2) : first };
}
const long = (hours: number) => (hours < 1 ? '1 soatdan kam' : hours < 24 ? `${hours} soat` : `${Math.round(hours / 24)} kun`);

export const Bar = ({ name, n, of, sub }: { name?: string; n: number; of: number; sub?: string }) => {
  const share = of ? Math.round((n / of) * 100) : 0;
  return <div><Row justify="space-between" wrap="nowrap" mb={5}><Text size="sm" fw={500}>{name}</Text><Text size="sm" fw={600} style={{ whiteSpace: 'nowrap' }}>{n} ta, {share}%</Text></Row><Progress value={share} size="md" radius="xl" aria-label={name} />{sub && <Text size="xs" c="dimmed" mt={4}>{sub}</Text>}</div>;
};

const part = (n: number, of: number) => `${of ? Math.round((n / of) * 100) : 0}%`;
const Came = ({ title, hint, first, rows }: { title: string; hint: string; first: string; rows: (CameStat & { name: string })[] }) => (
  <Card title={title} hint={hint} right={<Button size="xs" variant="default" leftSection={<IconDownload size={15} />} onClick={() => toExcel(title, [first, 'Lidlar', 'Sinov darsiga keldi', "O'quvchi bo'ldi", 'Natija'], rows.map((x) => [x.name, x.leads, x.trial, x.won, part(x.won, x.leads)]))}>Excel</Button>}>
    <Table.ScrollContainer minWidth={290}><Table className="tbl">
      <Table.Thead><Table.Tr><Table.Th>{first}</Table.Th>{['Lid', 'Sinov', "O'quvchi"].map((x) => <Table.Th key={x} ta="right">{x}</Table.Th>)}</Table.Tr></Table.Thead>
      <Table.Tbody>{rows.map((x) => <Table.Tr key={x.name}><Table.Td>{x.name}</Table.Td><Table.Td ta="right">{x.leads}</Table.Td><Table.Td ta="right">{x.trial}</Table.Td><Table.Td ta="right" fw={600}>{x.won} ({part(x.won, x.leads)})</Table.Td></Table.Tr>)}</Table.Tbody>
    </Table></Table.ScrollContainer>
  </Card>
);

export function LeadStats({ filter, span, onSpan, onStaff }: { filter: LeadsParams; span?: string; onSpan: (x: string) => void; onStaff: (id: string) => void }) {
  const items = useItems(); const { can } = useMine(); const stats = useLeadStats(filter, { query: { placeholderData: keepPreviousData } });
  return (
    <>
      <div className="pick" style={{ marginBottom: 14 }} role="group" aria-label="Qachon kelgan lidlar">{SPANS.map(([k, label]) => <button key={k} type="button" className="chip" aria-pressed={(span ?? 'shu') === k} onClick={() => onSpan(k)}>{label}</button>)}</div>
      <Load of={stats}>{(d) => (!d.total ? <Card><Empty>Bu davrda lid kelmagan</Empty></Card> : (
        <Grid gap={{ base: 'sm', sm: 'md' }}>
          <Grid.Col span={{ base: 12, md: 7 }}><Card title="Qayergacha yetdi" hint={`${d.total} ta liddan`}><Stack gap="md">{d.stages.map((x) => <Bar key={x.stage_id} name={items.of(x.stage_id)?.name} n={x.reached} of={d.total} sub={x.hours == null ? undefined : `Bu bosqichda o'rtacha ${long(x.hours)} turgan`} />)}</Stack></Card></Grid.Col>
          <Grid.Col span={{ base: 12, md: 5 }}><Card title="Nega rad etilgan" hint={`${d.rejected} ta lid`}>{d.rejects.length ? <Stack gap="md">{d.rejects.map((x) => <Bar key={x.reject_id} name={items.of(x.reject_id)?.name} n={x.n} of={d.rejected} />)}</Stack> : <Empty>Rad etilgan lid yo'q</Empty>}</Card></Grid.Col>
          <Grid.Col span={{ base: 12, md: d.ads.length ? 6 : 12 }}><Came title="Qayerdan kelgan" hint="Qaysi manba ko'proq o'quvchi beryapti" first="Manba" rows={d.sources.map((x) => ({ ...x, name: items.of(x.source_id)?.name ?? '' }))} /></Grid.Col>
          {d.ads.length > 0 && <Grid.Col span={{ base: 12, md: 6 }}><Came title="Reklamalar" hint="Forma havolasidagi reklama nomi bo'yicha" first="Reklama" rows={d.ads.map((x) => ({ ...x, name: x.ad }))} /></Grid.Col>}
          {can('lidlar', 2) && d.staff.length > 0 && <Grid.Col span={12}><Card title="Xodimlar ishi" hint="Qatorni bossangiz, uning lidlari ochiladi"><Table.ScrollContainer minWidth={680}><Table className="tbl" highlightOnHover>
            <Table.Thead><Table.Tr><Table.Th>Xodim</Table.Th>{['Lidlari', "O'quvchi bo'ldi", 'Turib qolgan', "Qo'ng'iroq", 'Izoh', "Bosqich o'zgartirgan"].map((x) => <Table.Th key={x} ta="right">{x}</Table.Th>)}</Table.Tr></Table.Thead>
            <Table.Tbody>{d.staff.map((x) => <Table.Tr key={x.staff_id} onClick={() => onStaff(String(x.staff_id))}><Table.Td><button type="button" className="lead-name">{x.name}</button></Table.Td>{[x.leads, x.won, x.late, x.calls, x.notes, x.moves].map((n, i) => <Table.Td key={i} ta="right" fw={i === 1 ? 600 : undefined} c={i === 2 && n ? 'red.8' : undefined}>{n}</Table.Td>)}</Table.Tr>)}</Table.Tbody>
          </Table></Table.ScrollContainer></Card></Grid.Col>}
        </Grid>))}</Load>
    </>
  );
}
