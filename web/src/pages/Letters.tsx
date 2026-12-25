// Ota-ona va o'quvchilarga botdan xabar: yozish oynasi, yuborilganlar tarixi va kelgan javoblar.
import { Badge, Button, Group as Row, MultiSelect, SegmentedControl, Select, Stack, Text, Textarea } from '@mantine/core';
import { keepPreviousData, useQuery as useFetch } from '@tanstack/react-query';
import { IconMessage2, IconMessageReply, IconSend } from '@tabler/icons-react';
import { useState } from 'react';
import { type LetterRow, letterReach, type Scope, type Side, sendLetter, useLetters, useLists } from '../api.gen';
import { useMine, useMyGroups, useSave, when } from '../lib';
import { Card, Empty, Fail, Form, Head, Load, Pages, Sheet, useQuery } from '../ui';

const SIDES: { value: Side; label: string }[] = [{ value: 'ota', label: 'Ota-onasiga' }, { value: 'oquvchi', label: "O'quvchiga" }, { value: 'ikkalasi', label: 'Ikkalasiga' }];

/** to berilmasa, guruhlar shu oynada tanlanadi. */
export function LetterSheet({ to, onClose }: { to?: { scope: Scope; ids: number[]; name: string }; onClose: () => void }) {
  const save = useSave(); const { me } = useMine(); const { live } = useMyGroups(); const ready = (useLists().data ?? []).filter((x) => x.list === 'messages' && !x.archived);
  const [scope, setScope] = useState<Scope>(to?.scope ?? 'guruhlar'); const [picked, setPicked] = useState<string[]>([]); const [side, setSide] = useState<Side>('ota'); const [text, setText] = useState('');
  const target = { scope, side, ids: to?.ids ?? (scope === 'hamma' ? [] : picked.map(Number)) }; const some = scope === 'hamma' || target.ids.length > 0;
  const reach = useFetch({ queryKey: ['kimga', target], queryFn: () => letterReach(target), enabled: some, placeholderData: keepPreviousData }); const r = some ? reach.data : undefined;
  const submit = () => {
    if (!some) return save.setError('Kimga yuborishni tanlang');
    if (!text.trim()) return save.setError('Xabarni yozing');
    save.run(() => sendLetter({ ...target, text }), 'Xabar yuborilyapti', onClose);
  };
  return (
    <Sheet opened onClose={onClose} title={to ? `Xabar: ${to.name}` : 'Xabar yozish'}>
      <Form save={save} submit={submit} label={r?.people ? `${r.people} kishiga yuborish` : 'Yuborish'}>
        {!to && <SegmentedControl fullWidth aria-label="Kimga" data={[{ value: 'guruhlar', label: 'Tanlangan guruhlarga' }, { value: 'hamma', label: me.teacher ? 'Hamma guruhimga' : 'Hammaga' }]} value={scope} onChange={(v) => setScope(v as Scope)} />}
        {!to && scope === 'guruhlar' && <MultiSelect label="Guruhlar" placeholder={picked.length ? undefined : 'Guruhni tanlang'} searchable data={live.map((g) => ({ value: String(g.id), label: g.name }))} value={picked} onChange={setPicked} />}
        <SegmentedControl fullWidth aria-label="Kimga boradi" data={SIDES} value={side} onChange={(v) => setSide(v as Side)} />
        {ready.length > 0 && <Select label="Tayyor matn" placeholder="Tanlasangiz, pastga yoziladi" data={ready.map((x) => ({ value: String(x.id), label: x.name }))} value={null} onChange={(v) => setText(ready.find((x) => String(x.id) === v)?.name ?? text)} />}
        <Textarea label="Xabar" description="{ism} deb yozsangiz, o'rniga o'quvchining ismi qo'yiladi" autosize minRows={4} maxRows={12} maxLength={1000} withAsterisk value={text} onChange={(e) => setText(e.currentTarget.value)} />
        {some && <Fail text={reach.error?.message} />}
        {r && r.missed.length > 0 && <Text size="sm" className="note">Botga ulanmagani uchun {r.missed.length} o'quvchiga yetmaydi: {r.missed.slice(0, 5).join(', ')}{r.missed.length > 5 && ` va yana ${r.missed.length - 5} ta`}</Text>}
      </Form>
    </Sheet>
  );
}

function Letter({ x }: { x: LetterRow }) {
  const wait = x.total - x.sent - x.failed;
  return (
    <Card title={x.title} icon={IconMessage2} hint={`${x.who}, ${when(x.at)}`} right={<Badge size="lg" variant="light" tt="none" color={wait ? 'yellow' : x.sent ? 'green' : 'gray'}>{wait ? `${x.sent} / ${x.total} yuborildi` : x.sent ? `${x.sent} kishiga yetdi` : 'Hech kimga yetmadi'}</Badge>}>
      <Text size="sm" style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{x.text}</Text>
      {(x.failed > 0 || x.missed > 0) && <Text size="xs" c="dimmed" mt="xs">{[x.failed > 0 && `${x.failed} kishi botni to'xtatgan`, x.missed > 0 && `${x.missed} o'quvchi botga ulanmagan`].filter(Boolean).join(', ')}</Text>}
      {x.replies.length > 0 && <Stack gap="sm" mt="md">{x.replies.map((a, i) => (
        <Row key={i} gap="sm" wrap="nowrap" align="flex-start" className="note"><IconMessageReply size={18} style={{ flex: 'none', marginTop: 2 }} />
          <div style={{ minWidth: 0 }}><Text size="xs" c="dimmed">{a.names}{a.parent && ' (ota-onasi)'}{a.at && `, ${when(a.at)}`}</Text><Text size="sm" style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{a.text}</Text></div>
        </Row>))}</Stack>}
    </Card>
  );
}

export default function Letters() {
  const q = useQuery(); const [open, setOpen] = useState(false);
  // Yuborilayotgani bor paytda son o'zi yangilanib turadi.
  const list = useLetters({ page: q.page }, { query: { placeholderData: keepPreviousData, refetchInterval: (d) => (d.state.data?.rows.some((x) => x.sent + x.failed < x.total) ? 3000 : 60_000) } });
  return (
    <>
      <Head title="Xabarlar" hint="Ota-ona va o'quvchilarga bot orqali boradi"><Button leftSection={<IconSend size={18} />} onClick={() => setOpen(true)}>Xabar yozish</Button></Head>
      <Load of={list}>{(d) => (
        <Stack>
          {!d.rows.length && <Card><Empty>Hali xabar yuborilmagan</Empty></Card>}
          {d.rows.map((x) => <Letter key={x.id} x={x} />)}
          <Pages total={d.pages} value={q.page} onChange={(n) => q.put({ sahifa: String(n) })} />
        </Stack>
      )}</Load>
      {open && <LetterSheet onClose={() => setOpen(false)} />}
    </>
  );
}
