// Eslatmalar: o'ziga yoki boshqa xodimga. Vaqti kelgani tepada turadi, bot ham yozadi.
import { ActionIcon, Badge, Button, Group as Row, Select, Stack, Text, Textarea } from '@mantine/core';
import { IconBell, IconCheck, IconEdit, IconPlus, IconTrash, IconUserShare } from '@tabler/icons-react';
import { useState } from 'react';
import { Link } from 'react-router';
import { createTodo, finishTodo, removeTodo, type Repeat, type TodoPerson, type TodoRow, updateTodo, useTodos } from '../api.gen';
import { nearDay, today, useMine, useSave } from '../lib';
import { Day, Time } from '../study';
import { Card, Empty, Form, Head, IconBtn, Load, Sheet } from '../ui';

const REPEATS: { value: Repeat; label: string }[] = [{ value: 'bir', label: 'Bir marta' }, { value: 'kun', label: 'Har kuni' }, { value: 'hafta', label: 'Har hafta' }, { value: 'oy', label: 'Har oy' }];

export function TodoSheet({ row, lead, start = '', people, onClose }: { row?: TodoRow; lead?: number; start?: string; people: TodoPerson[]; onClose: () => void }) {
  const save = useSave();
  const [f, setF] = useState({ text: row?.text ?? start, day: row && !row.due ? row.day : row ? '' : today(), time: row?.time ?? '', repeat: row?.repeat ?? 'bir' as Repeat, staff_id: row?.who ? row.staff_id : null });
  const put = (x: Partial<typeof f>) => { save.setError(''); setF({ ...f, ...x }); };
  const submit = () => {
    if (!f.text.trim()) return save.setError('Nimani eslatishni yozing');
    if (!f.day) return save.setError('Kunni tanlang');
    if (!f.time) return save.setError('Vaqtni tanlang');
    save.run(() => (row ? updateTodo(row.id, f) : createTodo({ ...f, lead_id: lead })), 'Saqlandi', onClose);
  };
  return (
    <Sheet opened onClose={onClose} title={row ? "Eslatmani o'zgartirish" : 'Yangi eslatma'}>
      <Form save={save} submit={submit}>
        <Textarea label="Nimani eslatish kerak" placeholder="Masalan: xona ijarasini to'lash" withAsterisk autosize minRows={2} maxRows={8} maxLength={500} value={f.text} onChange={(e) => put({ text: e.currentTarget.value })} />
        <Row grow align="flex-start"><Day label="Kuni" min={today()} value={f.day} onChange={(day) => put({ day })} /><Time label="Vaqti" value={f.time} onChange={(time) => put({ time })} /></Row>
        <Select label="Takrorlash" allowDeselect={false} data={REPEATS} value={f.repeat} onChange={(v) => put({ repeat: v as Repeat })} />
        {people.length > 0 && <Select label="Kimga" allowDeselect={false} searchable data={[{ value: '', label: "O'zimga" }, ...people.map((p) => ({ value: String(p.id), label: p.name }))]} value={f.staff_id ? String(f.staff_id) : ''} onChange={(v) => put({ staff_id: v ? Number(v) : null })} />}
      </Form>
    </Sheet>
  );
}

/** Bosh sahifada ham shu qator turadi. */
export function Todo({ x, mine = true, onEdit, onRemove }: { x: TodoRow; mine?: boolean; onEdit?: () => void; onRemove?: () => void }) {
  const save = useSave(); const { can } = useMine(); const repeat = x.repeat !== 'bir' && REPEATS.find((r) => r.value === x.repeat)!.label.toLowerCase();
  const sub = [x.done ? 'Bajarildi' : `${nearDay(x.day)}, ${x.time}`, repeat, x.who && (mine ? `${x.who} topshirgan` : x.who)].filter(Boolean).join(', ');
  return (
    <Row gap="sm" wrap="nowrap" align="flex-start" py={8} data-todo>
      {mine && <ActionIcon size={34} radius="xl" variant={x.done ? 'filled' : 'default'} color="green" loading={save.busy} disabled={x.done || (!x.due && x.repeat !== 'bir')} aria-label={`Bajarildi: ${x.text}`} title="Bajarildi" onClick={() => save.run(() => finishTodo(x.id), 'Bajarildi')}><IconCheck size={18} /></ActionIcon>}
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text size="sm" fw={600} c={x.done ? 'dimmed' : undefined} td={x.done ? 'line-through' : undefined} style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{x.text}</Text>
        <Text size="xs" c={x.due ? 'red.8' : 'dimmed'}>{sub}</Text>
        {x.lead_id && can('lidlar') && <Text component={Link} to={`/lidlar?lid=${x.lead_id}`} size="xs" className="link">Lidni ochish</Text>}
        {save.error && <Text size="xs" c="red.8" role="alert">{save.error}</Text>}
      </div>
      {!x.done && onEdit && <IconBtn label="O'zgartirish" icon={IconEdit} onClick={onEdit} />}
      {onRemove && <IconBtn label="O'chirish" icon={IconTrash} onClick={onRemove} />}
    </Row>
  );
}

function Remove({ x, onClose }: { x: TodoRow; onClose: () => void }) {
  const save = useSave();
  return <Sheet opened onClose={onClose} title="Eslatma o'chirilsinmi?"><Form save={save} label="O'chirish" submit={() => save.run(() => removeTodo(x.id), "O'chirildi", onClose)}><Text size="sm" style={{ overflowWrap: 'anywhere' }}>{x.text}</Text></Form></Sheet>;
}

export default function Todos() {
  const list = useTodos({ query: { refetchInterval: 60_000 } }); const [edit, setEdit] = useState<TodoRow | true>(); const [gone, setGone] = useState<TodoRow>();
  const due = list.data?.mine.filter((x) => x.due).length ?? 0;
  return (
    <>
      <Head title="Eslatmalar" hint="Vaqti kelganda bot ham yozadi"><Button leftSection={<IconPlus size={18} />} onClick={() => setEdit(true)}>Yangi eslatma</Button></Head>
      <Load of={list}>{(d) => (
        <Stack>
          <Card title="O'zimniki" icon={IconBell} right={due > 0 && <Badge size="lg" variant="light" color="red" tt="none">{due} ta kutmoqda</Badge>}>
            {!d.mine.length && <Empty>Eslatma yo'q</Empty>}
            {d.mine.map((x) => <Todo key={x.id} x={x} {...(!x.who && { onEdit: () => setEdit(x), onRemove: () => setGone(x) })} />)}
          </Card>
          {d.given.length > 0 && <Card title="Boshqalarga berganlarim" icon={IconUserShare}>{d.given.map((x) => <Todo key={x.id} x={x} mine={false} onEdit={() => setEdit(x)} onRemove={() => setGone(x)} />)}</Card>}
        </Stack>
      )}</Load>
      {edit && <TodoSheet row={edit === true ? undefined : edit} people={list.data?.people ?? []} onClose={() => setEdit(undefined)} />}
      {gone && <Remove x={gone} onClose={() => setGone(undefined)} />}
    </>
  );
}
