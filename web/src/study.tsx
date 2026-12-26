// O'quv bo'limlarining umumiy qismlari: kun va vaqt tanlash, guruh belgisi, jadval maydonlari, dars oynalari.
import { Badge, Box, Chip, Group as Row, Select, Text, type MantineSize } from '@mantine/core';
import { DatePickerInput, TimePicker } from '@mantine/dates';
import { IconCalendar, IconCheck, IconClock, IconX } from '@tabler/icons-react';
import type { ReactNode } from 'react';
import { Came, type GroupRow, type MarkRow, type PlanForm, Status, type StudentRow, useBranches } from './api.gen';
import { ball, dayText, DAYS, level } from './lib';

type Field = { value: string; onChange: (v: string) => void; label?: ReactNode; 'aria-label'?: string; error?: ReactNode; description?: ReactNode };
export const Day = ({ value, onChange, min, max, ...p }: Field & { min?: string; max?: string; clearable?: boolean; withAsterisk?: boolean; size?: MantineSize; placeholder?: string }) => <DatePickerInput placeholder="Kunni tanlang" {...p} leftSection={<IconCalendar size={17} />} value={value || null} onChange={(v) => onChange(v ?? '')} minDate={min} maxDate={max} valueFormatter={({ date }) => (typeof date === 'string' ? dayText(date) : '')} />;
const own = { 'data-mantine-stop-propagation': 'true' } as const; // Escape faqat vaqt ro'yxatini yopadi, oynani emas
export const Time = (p: Field) => <TimePicker {...p} format="24h" withDropdown minutesStep={5} hoursInputLabel="Soat" minutesInputLabel="Daqiqa" hoursInputProps={own} minutesInputProps={own} />;

export const useRooms = (branch: number) => (useBranches().data?.find((b) => b.id === branch)?.rooms ?? []).map((r) => ({ value: String(r.id), label: r.name }));

export const GroupTag = ({ g }: { g: { name: string; color: string } }) => <Row gap={7} wrap="nowrap" component="span"><Box w={9} h={9} bg={g.color} component="span" style={{ borderRadius: 3, flex: 'none' }} /><Text size="sm" span style={{ overflowWrap: 'anywhere' }}>{g.name}</Text></Row>;

export const STATUS: Record<string, [string, string]> = { [Status.faol]: ['Faol', 'green'], [Status.sinov]: ['Sinov', 'violet'], [Status.ketgan]: ['Ketgan', 'gray'], [Status.guruhsiz]: ['Guruhsiz', 'orange'] };
export const StatusBadge = ({ s }: { s: Pick<StudentRow, 'status' | 'archived'> }) => { const [label, color] = s.archived ? ['Arxivda', 'gray'] : STATUS[s.status]; return <Badge variant="light" tt="none" color={color}>{label}</Badge>; };

export const blank = (from: string): PlanForm => ({ from, days: [1, 3, 5], start: '09:00', end: '10:30', room_id: 0 });
export const planOf = (g: GroupRow): PlanForm => { const { from, days, start, end, room_id } = g.next ?? g.plan; return { from, days, start, end, room_id }; };
/** Yuborishdan oldingi tekshiruv, bandlikni server aytadi. */
export const planError = (p: PlanForm) => (!p.days.length ? 'Kamida bitta dars kunini tanlang' : !p.start || !p.end ? "Vaqtni to'liq yozing" : p.end <= p.start ? "Tugash vaqti boshlanishidan keyin bo'lsin" : !p.room_id ? 'Xonani tanlang' : '');
export function PlanFields({ value: p, onChange, branch }: { value: PlanForm; onChange: (p: PlanForm) => void; branch: number }) {
  const rooms = useRooms(branch); const put = (x: Partial<PlanForm>) => onChange({ ...p, ...x });
  return (
    <>
      <div>
        <Text size="sm" fw={500} mb={6}>Dars kunlari</Text>
        <Chip.Group multiple value={p.days.map(String)} onChange={(v) => put({ days: v.map(Number).sort() })}><Row gap={6}>{DAYS.map((d, i) => <Chip key={d} size="sm" value={String(i + 1)}>{d}</Chip>)}</Row></Chip.Group>
      </div>
      <Row grow align="flex-start"><Time label="Boshlanishi" value={p.start} onChange={(start) => put({ start })} /><Time label="Tugashi" value={p.end} onChange={(end) => put({ end })} /></Row>
      <Select label="Xona" placeholder="Tanlang" withAsterisk allowDeselect={false} nothingFoundMessage="Xona yo'q" data={rooms} value={p.room_id ? String(p.room_id) : null} onChange={(v) => put({ room_id: Number(v) })} description={rooms.length ? undefined : 'Avval Sozlamalar, Filiallar bo\'limida xona qo\'shing'} />
    </>
  );
}

export const Grade = ({ m }: { m: Pick<MarkRow, 'grade' | 'out_of'> }) => m.grade != null && <span className={`grade g${level(m)}`} role="img" aria-label={`Baho ${ball(m)}`}>{ball(m)}</span>;
export type Mark = Pick<MarkRow, 'came' | 'reason'>;
export function MarkIcon({ m }: { m: Mark }) {
  if (!m.came) return <span className="m none" />;
  const away = m.came === Came.kelmadi;
  return <span className={`m ${!away ? 'in' : m.reason ? 'exc' : 'out'}`}>{away ? <IconX size={18} stroke={2.4} /> : <IconCheck size={18} stroke={2.4} />}{m.came === Came.kechikdi && <span className="late"><IconClock size={11} stroke={2.6} /></span>}</span>;
}
export const Streak = ({ n }: { n: number }) => <Badge variant="light" tt="none" size="lg" color={n > 3 ? 'red' : 'orange'}>{n} ta dars</Badge>;
