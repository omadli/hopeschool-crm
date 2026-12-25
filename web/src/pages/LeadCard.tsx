// Lid kartasi: yo'li, izoh va qo'ng'iroqlar, vazifalar, to'liq tarixi.
import { ActionIcon, Badge, Button, Group as Row, Menu, SegmentedControl, Select, Stack, Text, Textarea } from '@mantine/core';
import { IconArchive, IconArrowBackUp, IconArrowRight, IconBellPlus, IconBrandTelegram, IconDots, IconEdit, IconFileText, IconMessage, IconPhone, IconPin, IconPinnedOff, IconSchool, IconStairs, IconUserCheck } from '@tabler/icons-react';
import { type CSSProperties, useState } from 'react';
import { Link } from 'react-router';
import { archiveLead, editEvent, type EventForm, finishTodo, type LeadCard as Full, type LeadEvent, type LeadForm, type LeadRow, mergeLeads, noteLead, type TodoPerson, updateLead, useBranches, useCenter, useCourses, useLeadOne, useTodos, What } from '../api.gen';
import { addDays, nearDay, phoneText, today, useMine, useMyGroups, useSave, when } from '../lib';
import { GroupTag } from '../study';
import { Ask, Empty, Fail, Load, Sheet, usePhone } from '../ui';
import { type Act, closed, daysIn, Extras, formOf, late, Mark, useItems, useMove } from './Leads';
import { TodoSheet } from './Todos';

const NEXT = [{ value: '', label: "Yo'q" }, { value: '1', label: 'Ertaga' }, { value: '3', label: '3 kundan keyin' }, { value: '7', label: 'Bir haftadan keyin' }];
function Composer({ l }: { l: LeadRow }) {
  const save = useSave(); const items = useItems(); const blank = { text: '', result: 0, next: '' };
  const [mode, setMode] = useState('note'); const call = mode === 'call'; const tg = mode === 'tg'; const center = useCenter().data; const replies = items.live('replies'); const [d, setD] = useState(blank); const put = (p: Partial<typeof d>) => { save.setError(''); setD({ ...d, ...p }); };
  const submit = () => {
    if (call ? !d.result : !d.text.trim()) return save.setError(call ? 'Natijasini tanlang' : 'Izohni yozing');
    const next = call && d.next ? { day: addDays(today(), Number(d.next)), time: '10:00' } : null;
    save.run(() => noteLead(l.id, { text: d.text, result_id: call ? d.result : null, next }), next ? `Yozildi, ${nearDay(next.day).toLowerCase()} ${next.time} da eslatamiz` : 'Yozildi', () => setD(blank));
  };
  const fill = (t: string) => t.replaceAll('{ism}', l.name.split(' ')[0]).replaceAll('{markaz}', center?.name ?? '');
  // Bot begona raqamga yoza olmaydi: xodimning o'z Telegram'i tayyor matn bilan ochiladi.
  const chat = () => { if (!d.text.trim()) return save.setError('Xabarni yozing'); open(`https://t.me/+998${l.phone}?text=${encodeURIComponent(d.text.trim())}`, '_blank', 'noopener'); save.run(() => noteLead(l.id, { text: `Telegram xabari ochildi: ${d.text.trim()}`.slice(0, 1000), result_id: null, next: null }), 'Tarixga yozildi', () => setD(blank)); };
  return (
    <div className="sumbox"><Stack gap="sm">
      <SegmentedControl fullWidth value={mode} onChange={(v) => { save.setError(''); setMode(v); }} data={[{ value: 'note', label: 'Izoh' }, { value: 'call', label: "Qo'ng'iroq" }, ...(l.phone ? [{ value: 'tg', label: 'Telegram' }] : [])]} />
      {tg && replies.length > 0 && <Menu width="target"><Menu.Target><Button variant="default">Tayyor javobni tanlash</Button></Menu.Target><Menu.Dropdown mah={300} style={{ overflowY: 'auto' }}>{replies.map((x) => <Menu.Item key={x.id} style={{ whiteSpace: 'normal' }} onClick={() => put({ text: fill(x.name) })}>{fill(x.name)}</Menu.Item>)}</Menu.Dropdown></Menu>}
      {call && <Row gap={8} role="group" aria-label="Qo'ng'iroq natijasi">{items.live('calls').map((x) => <button key={x.id} type="button" className="chip" aria-pressed={x.id === d.result} onClick={() => put({ result: x.id })}>{x.name}</button>)}</Row>}
      <Textarea aria-label={call ? "Qo'ng'iroq izohi" : tg ? 'Telegram xabari' : 'Izoh'} placeholder={call ? 'Nima dedi? Ixtiyoriy' : tg ? 'Xabar yozing' : 'Izoh yozing'} autosize minRows={2} maxRows={8} maxLength={tg ? 970 : 1000} value={d.text} onChange={(e) => put({ text: e.currentTarget.value })} />
      {call && <Select label="Qayta qo'ng'iroqni eslatish" allowDeselect={false} data={NEXT} value={d.next} onChange={(next) => put({ next: next ?? '' })} />}
      <Fail text={save.error} />
      {tg ? <><Button leftSection={<IconBrandTelegram size={18} />} loading={save.busy} onClick={chat}>Telegram'da ochish</Button><Text size="xs" c="dimmed">Telegramingiz shu matn bilan ochiladi, yuborishni o'zingiz bosasiz</Text></> : <Button loading={save.busy} onClick={submit}>{call ? "Yozib qo'yish" : "Izoh qo'shish"}</Button>}
    </Stack></div>
  );
}

const KINDS: Record<What, [string, typeof IconPhone, string]> = { ariza: ['Ariza', IconFileText, 'brand'], bosqich: ['Bosqich', IconStairs, 'violet'], izoh: ['Izoh', IconMessage, 'orange'], qongiroq: ["Qo'ng'iroq", IconPhone, 'green'], tahrir: ["O'zgarish", IconEdit, 'gray'] };
const long = (from: string, to: string) => { const n = Math.floor((Date.parse(to) - Date.parse(from)) / 864e5); return n ? `${n} kun turdi` : '1 kundan kam turdi'; };
function Event({ e, before, edits }: { e: LeadEvent; before?: LeadEvent; edits: boolean }) {
  const items = useItems(); const [name, I, color] = KINDS[e.kind]; const save = useSave(); const [text, setText] = useState<string>(); const [old, setOld] = useState(false);
  const put = (f: EventForm, done: string) => save.run(() => editEvent(e.id, f), done, () => setText(undefined));
  return (
    <div className="ev">
      <span className="ev-dot" style={{ color: `var(--mantine-color-${color}-6)` }} role="img" aria-label={name}><I size={17} /></span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <Row justify="space-between" wrap="nowrap" align="flex-start" gap={6}>
          <Text size="xs" c="dimmed">{e.pinned && <IconPin size={13} style={{ verticalAlign: -2, marginRight: 4 }} aria-label="Qadalgan" />}<Text span inherit fw={600} c="bright">{e.who}</Text>, {when(e.at)}{e.other && `, «${e.other}» lidida`}{e.was.length > 0 && !e.archived && <>, <button type="button" className="link" aria-expanded={old} onClick={() => setOld(!old)}>tahrirlangan</button></>}</Text>
          {edits && e.mine && !e.archived && text === undefined && <Menu position="bottom-end" width={190}><Menu.Target><ActionIcon variant="subtle" color="gray" size={30} aria-label="Yozuv amallari"><IconDots size={16} /></ActionIcon></Menu.Target><Menu.Dropdown>
            <Menu.Item leftSection={e.pinned ? <IconPinnedOff size={16} /> : <IconPin size={16} />} onClick={() => put({ pinned: !e.pinned }, e.pinned ? 'Qadovdan olindi' : 'Tepaga qadaldi')}>{e.pinned ? 'Qadovdan olish' : 'Tepaga qadash'}</Menu.Item>
            <Menu.Item leftSection={<IconEdit size={16} />} onClick={() => setText(e.text)}>Tahrirlash</Menu.Item>
            <Menu.Item leftSection={<IconArchive size={16} />} onClick={() => put({ archived: true }, 'Arxivga solindi')}>Arxivga solish</Menu.Item></Menu.Dropdown></Menu>}
        </Row>
        {e.to_stage && <Row gap={6} my={3}><Mark x={items.of(e.from_stage)} /><IconArrowRight size={14} aria-label="dan" /><Mark x={items.of(e.to_stage)} />{before && <Text size="xs" c="dimmed">oldingisida {long(before.at, e.at)}</Text>}</Row>}
        {e.result_id && <Row my={2}><Mark x={items.of(e.result_id)} /></Row>}
        {e.archived ? <Text size="sm" c="dimmed">Izoh arxivlangan{edits && e.mine && <> <button type="button" className="link" onClick={() => put({ archived: false }, 'Qaytarildi')}>Qaytarish</button></>}</Text>
          : text !== undefined ? <Stack gap={8} mt={4}><Textarea aria-label="Izohni tahrirlash" autosize minRows={2} maxRows={8} maxLength={1000} autoFocus value={text} onChange={(x) => setText(x.currentTarget.value)} /><Row gap={8}><Button size="xs" loading={save.busy} onClick={() => put({ text }, 'Saqlandi')}>Saqlash</Button><Button size="xs" variant="default" onClick={() => { save.setError(''); setText(undefined); }}>Bekor qilish</Button></Row></Stack>
          : e.text && <Text size="sm" style={{ whiteSpace: 'pre-line', overflowWrap: 'anywhere' }}>{e.text}</Text>}
        {old && !e.archived && e.was.map((x, i) => <Text key={i} size="xs" c="dimmed" mt={2} style={{ whiteSpace: 'pre-line', overflowWrap: 'anywhere' }}>Oldin: {x}</Text>)}
        <Fail text={save.error} />
      </div>
    </div>
  );
}
const SHOW: [string, What[]][] = [['Hammasi', []], ['Izoh', [What.izoh]], ["Qo'ng'iroq", [What.qongiroq]], ['Bosqich', [What.ariza, What.bosqich]], ["O'zgarish", [What.tahrir]]];
function Timeline({ events, edits }: { events: LeadEvent[]; edits: boolean }) {
  const [show, setShow] = useState(0); const kinds = SHOW[show][1]; const steps = events.filter((e) => !e.other && (e.kind === What.bosqich || e.kind === What.ariza)); const pins = events.filter((e) => e.pinned);
  const list = events.filter((e) => !kinds.length || kinds.includes(e.kind));
  return (
    <div>
      <div className="pick" style={{ marginBottom: 8 }}>{SHOW.map(([label], i) => <button key={label} type="button" className="chip" aria-pressed={i === show} onClick={() => setShow(i)}>{label}</button>)}</div>
      {!list.length && <Empty>Yozuv yo'q</Empty>}
      {pins.length > 0 && !kinds.length && <div className="sumbox" style={{ marginBottom: 8 }}>{pins.map((e) => <Event key={e.id} e={e} edits={edits} />)}</div>}
      {list.filter((e) => kinds.length || !e.pinned).map((e) => <Event key={e.id} e={e} edits={edits} before={steps.includes(e) ? steps[steps.indexOf(e) + 1] : undefined} />)}
    </div>
  );
}

function Task({ x }: { x: LeadRow['todos'][number] }) {
  const save = useSave();
  return (
    <Row justify="space-between" wrap="nowrap" py={6}>
      <div style={{ minWidth: 0 }}><Text size="sm" fw={600} style={{ overflowWrap: 'anywhere' }}>{x.text}</Text><Text size="xs" c={x.due ? 'red.8' : 'dimmed'}>{nearDay(x.day)}, {x.time}{x.mine ? '' : `, ${x.who}`}</Text><Fail text={save.error} /></div>
      {x.mine && <Button size="xs" variant="default" loading={save.busy} aria-label={`Bajarildi: ${x.text}`} onClick={() => save.run(() => finishTodo(x.id), 'Bajarildi')}>Bajarildi</Button>}
    </Row>
  );
}
function Info({ card, people, onOpen, ask }: { card: Full; people: TodoPerson[]; onOpen: (id: number) => void; ask: (a: Act) => void }) {
  const l = card.lead; const { can } = useMine(); const items = useItems(); const { of } = useMyGroups(); const save = useSave(); const [task, setTask] = useState(false); const todos = useTodos(); const [twin, setTwin] = useState<Full['twins'][number]>(); const joining = useSave();
  const courses = useCourses().data; const branches = useBranches().data; const edits = can('lidlar', 2) && !l.archived; const shut = closed(items.of(l.stage_id));
  const facts = [['Kurs', courses?.find((c) => c.id === l.course_id)?.name], ['Filial', branches?.find((b) => b.id === l.branch_id)?.name], ['Ota-onasi', l.parent_name], ['Izoh', l.note], ['Rad sababi', items.of(l.reject_id)?.name], ['Ariza kelgan', when(l.created_at)]].filter(([, v]) => v);
  const call = (p: string, who: string) => <Button component="a" href={`tel:+998${p}`} variant="default" leftSection={<IconPhone size={17} />}>{who}: {phoneText(p)}</Button>;
  const put = (p: Partial<LeadForm>) => save.run(() => updateLead(l.id, { ...formOf(l), ...p }), 'Saqlandi');
  return (
    <Stack gap="lg">
      {card.twins.length > 0 && <div className="note"><Text size="sm" fw={600}>Shu raqamdan yana {card.twins.length} ta lid bor</Text>{card.twins.map((x) => <Row key={x.id} justify="space-between" gap={8} mt={4}><button type="button" className="link" onClick={() => onOpen(x.id)}>{x.name}, {items.of(x.stage_id)?.name.toLowerCase()}</button>{edits && can('arxiv') && <Button size="xs" variant="default" onClick={() => { joining.setError(''); setTwin(x); }}>Birlashtirish</Button>}</Row>)}</div>}
      {twin && <Sheet opened onClose={() => setTwin(undefined)} title="Bitta lidga birlashtirilsinmi?"><Stack><Text size="sm">«{twin.name}» lidi arxivga ketadi. Tarixi va vazifalari «{l.name}» kartasida qoladi, bo'sh maydonlari undan to'ldiriladi.</Text><Fail text={joining.error} /><Row grow><Button variant="default" onClick={() => setTwin(undefined)}>Yo'q</Button><Button loading={joining.busy} onClick={() => joining.run(() => mergeLeads(l.id, { from: twin.id }), 'Birlashtirildi', () => setTwin(undefined))}>Birlashtirish</Button></Row></Stack></Sheet>}
      {l.phone && <Stack gap={8}>{call(l.phone, "O'zi")}{l.parent_phone && call(l.parent_phone, 'Ota-onasi')}</Stack>}
      <section>
        <Row justify="space-between" mb={4}><Text fw={700}>Vazifalar</Text>{edits && <Button size="xs" variant="default" leftSection={<IconBellPlus size={15} />} onClick={() => setTask(true)}>Qo'shish</Button>}</Row>
        {!l.todos.length && <Text size="sm" c={shut ? 'dimmed' : 'orange.8'}>{shut ? "Ochiq vazifa yo'q" : 'Keyingi qadam belgilanmagan'}</Text>}
        {l.todos.map((x) => <Task key={x.id} x={x} />)}
      </section>
      <div><Extras v={l} lead={l} people={people} put={put} disabled={!edits || save.busy} /><Fail text={save.error} /></div>
      {l.student_id && <section>
        <Row justify="space-between" mb={6}><Text fw={700}>O'qishi</Text>{can('oquvchilar') && <Link className="link" to={`/oquvchilar/${l.student_id}`}>O'quvchi sahifasi</Link>}</Row>
        {!card.groups.length && <Text size="sm" c="dimmed">Hozir guruhda emas</Text>}
        <Stack gap={8}>{card.groups.map((g) => { const x = of(g.group_id); return x && <Row key={g.group_id} justify="space-between"><GroupTag g={x} />{g.trial && <Badge variant="light" tt="none" color="violet">Sinov</Badge>}</Row>; })}</Stack>
      </section>}
      {card.forms.map((f, i) => <section key={i}><Text fw={700}>«{f.title}» javoblari</Text><Text size="xs" c="dimmed" mb={6}>{when(f.at)}{f.ad && `, reklama: ${f.ad}`}</Text>
        <Stack gap={8}>{f.answers.map((a) => <div key={a.id}><Text size="xs" c="dimmed">{a.label}</Text><Text size="sm" fw={500} style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{a.kind === 'phone' ? phoneText(a.text) : a.kind === 'rate' ? `${a.text} / 5` : a.text}</Text></div>)}</Stack></section>)}
      <section><Row justify="space-between" mb={6}><Text fw={700}>Ma'lumoti</Text>{edits && <Button size="xs" variant="default" leftSection={<IconEdit size={15} />} onClick={() => ask({ kind: 'edit', lead: l })}>Tahrirlash</Button>}</Row>
        <Stack gap={8}>{facts.map(([k, v]) => <div key={k}><Text size="xs" c="dimmed">{k}</Text><Text size="sm" fw={500} style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{v}</Text></div>)}</Stack></section>
      {task && <TodoSheet lead={l.id} start={`Qo'ng'iroq qilish: ${l.name}`} people={todos.data?.people ?? []} onClose={() => setTask(false)} />}
    </Stack>
  );
}

export function LeadCard({ id, people, ask, onOpen, onClose }: { id: number; people: TodoPerson[]; ask: (a: Act) => void; onOpen: (id: number) => void; onClose: () => void }) {
  const [born] = useState(Date.now); const shut = () => { if (Date.now() - born > 500) onClose(); }; // ikki marta bosishning ikkinchisi orqa fonga tushadi
  const card = useLeadOne(id); const phone = usePhone(); const { can } = useMine(); const items = useItems(); const { save, move } = useMove(ask); const [tab, setTab] = useState('log'); const [gone, setGone] = useState(false);
  const l = card.data?.lead; const stage = items.of(l?.stage_id); const edits = can('lidlar', 2) && !l?.archived; const alive = edits && !closed(stage) && can('oquvchilar', 2); const path = items.live('stages'); const at = path.findIndex((x) => x.id === l?.stage_id);
  return (
    <Sheet opened onClose={shut} size={1080} fullScreen={phone} title={l?.name ?? 'Lid'}>
      <Load of={card}>{(c) => (
        <Stack gap="md">
          <Row justify="space-between" gap="sm">
            <div><Row gap={6}><Mark x={items.of(c.lead.source_id)} />{c.lead.tags.map((t) => <Mark key={t} x={items.of(t)} />)}</Row>
              <Text size="sm" mt={4} c={late(c.lead, stage) ? 'red.8' : 'dimmed'}>{c.lead.archived ? 'Arxivda' : closed(stage) ? `${stage?.name}: ${when(c.lead.stage_at)}` : `${daysIn(c.lead) ? `Shu bosqichda ${daysIn(c.lead)} kun` : 'Shu bosqichga bugun tushgan'}${late(c.lead, stage) ? ', uzoq turib qoldi' : ''}`}</Text></div>
            <Row gap={8} className="acts">
              {alive && stage?.key !== 'trial' && <Button leftSection={!phone && <IconSchool size={18} />} onClick={() => ask({ kind: 'join', lead: c.lead, trial: true })}>Sinov darsiga</Button>}
              {alive && <Button variant={stage?.key === 'trial' ? 'filled' : 'default'} leftSection={!phone && <IconUserCheck size={18} />} onClick={() => ask({ kind: 'join', lead: c.lead, trial: false })}>Qabul qilish</Button>}
              {c.lead.archived && can('lidlar', 2) && can('arxiv') && <Button leftSection={<IconArrowBackUp size={18} />} loading={save.busy} onClick={() => save.run(() => archiveLead(id, { archived: false }), 'Qaytarildi')}>Arxivdan qaytarish</Button>}
              {edits && can('arxiv') && <Menu position="bottom-end"><Menu.Target><ActionIcon variant="default" size={38} aria-label="Boshqa amallar"><IconDots size={18} /></ActionIcon></Menu.Target><Menu.Dropdown><Menu.Item leftSection={<IconArchive size={16} />} onClick={() => setGone(true)}>Arxivga solish</Menu.Item></Menu.Dropdown></Menu>}
            </Row>
          </Row>
          <div className="path" role="group" aria-label="Bosqich">{path.map((x, i) => <button key={x.id} type="button" aria-pressed={i === at} data-done={(i < at && stage?.key !== 'rejected') || undefined} disabled={!edits || stage?.key === 'student' || save.busy} style={{ '--c': `var(--mantine-color-${x.color ?? 'gray'}-6)` } as CSSProperties} onClick={() => move(c.lead, x)}>{x.name}</button>)}</div>
          <Fail text={save.error} />
          {phone && <SegmentedControl fullWidth value={tab} onChange={setTab} data={[{ value: 'log', label: 'Izoh va tarix' }, { value: 'info', label: "Ma'lumot" }]} />}
          <div className="leadcols">
            {(!phone || tab === 'info') && <Info card={c} people={people} onOpen={onOpen} ask={ask} />}
            {(!phone || tab === 'log') && <Stack gap="md">{edits && <Composer l={c.lead} />}<Timeline events={c.events} edits={edits} /></Stack>}
          </div>
          {gone && <Ask name={c.lead.name} text="Lid ro'yxatdan ketadi, tarixi saqlanadi. Arxiv bo'limidan qaytarsa bo'ladi." run={() => archiveLead(id, { archived: true })} onClose={() => setGone(false)} onDone={onClose} />}
        </Stack>)}</Load>
    </Sheet>
  );
}
