// Davomat, uyga vazifa va baho. Belgi bosilgan zahoti ko'rinadi, orqada navbat bilan saqlanadi.
import { ActionIcon, Badge, Box, Button, Group as Row, NumberInput, Popover, SegmentedControl, Select, Text, Textarea, TextInput, Tooltip, UnstyledButton } from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { IconAdjustments, IconCheck, IconChecks, IconChevronLeft, IconChevronRight, IconClock, IconDownload, IconSnowflake, IconX } from '@tabler/icons-react';
import { useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { Link } from 'react-router';
import { addPhoto, Came, getJournalQueryKey, type GroupRow, type Journal, type JournalDay, type MarkRow, type Pupil, removePhoto, saveGrade, saveHomework, saveMarks, saveScale, saveTaught, useJournal, useSchedule, useTeachers } from '../api.gen';
import { addDays, addMonths, DAYS, dayText, monthText, ok, share, time, today, useMine, useMyGroups, useSave, weekday } from '../lib';
import { PhotoButtons, Photos, shrink } from '../photo';
import { Grade, GroupTag, type Mark, MarkIcon } from '../study';
import { Card, Empty, Face, Form, Head, Load, Sheet, usePhone, useQuery } from '../ui';
import { Shots } from './Shots';

const NONE = { came: null, reason: '', grade: null, out_of: 5, remark: '' };
const frozen = (e: Pupil, d: string) => e.pauses.some((p) => p.from <= d && d <= p.to);
const inGroup = (e: Pupil, d: string) => e.from <= d && (!e.to || d <= e.to) && !frozen(e, d);
const markOf = (j: Journal, e: Pupil, d: string): MarkRow => j.marks.find((m) => m.enroll_id === e.enroll_id && m.day === d) ?? { ...NONE, enroll_id: e.enroll_id, day: d };
const describe = (m: Mark) => (!m.came ? 'Belgilanmagan' : m.came === Came.keldi ? 'Keldi' : m.came === Came.kechikdi ? 'Kechikib keldi' : m.reason ? `Sababli: ${m.reason}` : 'Sababsiz kelmadi');

/** Jurnal va uni o'zgartirish. Yozuvlar navbat bilan ketadi, oxirgisi tugagach ro'yxatlar yangilanadi. */
function useBook(id: number, from: string, to: string) {
  const all = useQueryClient(); const range = { from, to }; const q = useJournal(id, range);
  const [busy, setBusy] = useState(false); const line = useRef(Promise.resolve()); const left = useRef(0);
  const send = (edit: (j: Journal) => Journal, work: () => Promise<unknown>, done?: string) => {
    const queryKey = getJournalQueryKey(id, range); left.current++;
    void all.cancelQueries({ queryKey }); all.setQueryData<Journal>(queryKey, (j) => j && edit(j));
    line.current = line.current.then(work).then(() => { if (done) ok(done); }, (e: Error) => { notifications.show({ color: 'red', title: 'Saqlanmadi', message: e.message }); }).then(() => { if (!--left.current) void all.invalidateQueries(); });
  };
  const put = (day: string, rows: { enroll_id: number; set: Partial<MarkRow> }[]) => (j: Journal): Journal => ({
    ...j, marks: [...j.marks.filter((m) => m.day !== day || !rows.some((r) => r.enroll_id === m.enroll_id)), ...rows.map((r) => ({ ...NONE, ...j.marks.find((m) => m.day === day && m.enroll_id === r.enroll_id), day, ...r.set, enroll_id: r.enroll_id }))],
  });
  return {
    q,
    mark: (day: string, items: ({ enroll_id: number } & Mark)[]) => send(put(day, items.map((i) => ({ enroll_id: i.enroll_id, set: { came: i.came, reason: i.reason } }))), () => saveMarks(id, { day, items })),
    // Faqat o'zgargani beriladi, ikkinchisi xotiradagi eng yangisidan: ekran yangilanishga ulgurmasa ham baho yo'qolmaydi.
    grade: (day: string, e: Pupil, edit: GradeEdit, done?: string) => {
      const { grade, out_of, remark } = markOf(all.getQueryData<Journal>(getJournalQueryKey(id, range))!, e, day); const set = { grade, out_of, remark, ...edit };
      send(put(day, [{ enroll_id: e.enroll_id, set }]), () => saveGrade(id, { day, enroll_id: e.enroll_id, ...set }), done);
    },
    homework: (day: string, text: string) => send((j) => ({ ...j, days: j.days.map((d) => (d.day === day ? { ...d, homework: text } : d)) }), () => saveHomework(id, { day, text }), text ? 'Vazifa saqlandi' : 'Vazifa olib tashlandi'),
    addPhotos: (day: string, files: File[]) => {
      setBusy(true);
      // Bittasi o'tmasa ham, oldingilari saqlangan bo'ladi.
      send((j) => j, async () => { try { for (const f of files) await addPhoto(id, await shrink(f), { day }); } finally { setBusy(false); } }, files.length > 1 ? "Rasmlar qo'shildi" : "Rasm qo'shildi");
    },
    dropPhoto: (day: string, photo: number) => send((j) => ({ ...j, days: j.days.map((d) => (d.day === day ? { ...d, photos: d.photos.filter((x) => x !== photo) } : d)) }), () => removePhoto(photo), 'Rasm olib tashlandi'),
    busy,
  };
}
type GradeEdit = Partial<Pick<MarkRow, 'grade' | 'out_of' | 'remark'>>;
type Book = ReturnType<typeof useBook>;

const CHOICES = [[Came.keldi, 'in', 'Keldi', IconCheck], [Came.kechikdi, 'late', 'Kechikdi', IconClock], [Came.kelmadi, 'out', 'Kelmadi', IconX]] as const;
/** Uchta tugma. Tanlangani yana bosilsa, belgi olinadi. */
const Choices = ({ who, m, off, small, onPick }: { who: string; m: Mark; off: boolean; small?: boolean; onPick: (m: Mark) => void }) => (
  <div className={`choices ${small ? 'small' : 'wide'}`}>
    {CHOICES.map(([came, cls, label, I]) => <button key={came} type="button" disabled={off} className={`choice ${cls}`} aria-pressed={m.came === came} aria-label={`${who}: ${label}`} onClick={() => onPick({ came: m.came === came ? null : came, reason: '' })}><I size={small ? 18 : 21} stroke={2.2} /><span>{label}</span></button>)}
  </div>
);
/** Yozib bo'lgach saqlanadi: Enter yoki boshqa joyga bosish. */
const Reason = ({ m, off, onSave, onDone }: { m: Mark; off: boolean; onSave: (m: Mark) => void; onDone?: () => void }) => (
  <TextInput key={m.reason} aria-label="Sabab" placeholder="Sababi (yozilmasa sababsiz)" maxLength={200} readOnly={off} defaultValue={m.reason} onBlur={(e) => { const reason = e.currentTarget.value.trim(); if (reason !== m.reason) onSave({ came: Came.kelmadi, reason }); }} onKeyDown={(e) => { if (e.key === 'Enter') { e.currentTarget.blur(); onDone?.(); } }} />
);

/** Darsni kim o'tgan. O'rinbosar tanlansa, dars puli unga yoziladi. */
function TaughtSheet({ g, d, onClose }: { g: GroupRow; d: JournalDay; onClose: () => void }) {
  const save = useSave(); const [who, setWho] = useState(String(d.taught_by)); const list = (useTeachers().data ?? []).filter((t) => !t.branch_id || t.branch_id === g.branch_id);
  return (
    <Sheet opened onClose={onClose} title={`${g.name}, ${dayText(d.day)}`}>
      <Form save={save} submit={() => save.run(() => saveTaught(g.id, { day: d.day, teacher_id: Number(who) }), 'Saqlandi', onClose)}>
        <Select label="Darsni kim o'tdi?" description="Har darsga haq olsa, shu dars puli unga yoziladi" allowDeselect={false} searchable nothingFoundMessage="Topilmadi" data={list.map((t) => ({ value: String(t.id), label: t.name }))} value={who} onChange={(v) => setWho(v ?? who)} />
      </Form>
    </Sheet>
  );
}
/** Faqat guruhlarni o'zgartira oladigan xodimga. */
const useTaught = (g: GroupRow) => { const { can } = useMine(); const [d, setD] = useState<JournalDay>(); return { may: can('guruhlar', 2) && can('davomat', 2), open: setD, sheet: d && <TaughtSheet g={g} d={d} onClose={() => setD(undefined)} /> }; };

const toEnd = (el: HTMLElement | null) => { if (el && !el.dataset.done) { el.scrollLeft = el.scrollWidth; el.dataset.done = '1'; } };
/** Oxirgi darslar, barmoq bilan suriladi. */
const Strip = ({ days, value, now, onPick }: { days: string[]; value: string; now: string; onPick: (d: string) => void }) => (
  <div className="days" ref={toEnd}>{days.map((d) => <button key={d} type="button" className="day" aria-pressed={d === value} aria-label={dayText(d)} onClick={() => onPick(d)}><span>{d === now ? 'Bugun' : DAYS[weekday(d) - 1]}</span><b>{Number(d.slice(8))}</b></button>)}</div>
);
/** Oy jadvali oxirgi o'tgan darsni ko'rsatib ochiladi. */
const toNow = (el: HTMLElement | null) => { const last = el && !el.dataset.done && el.querySelector<HTMLElement>('th[data-last]'); if (last) { el.scrollLeft = last.offsetLeft + last.offsetWidth - el.clientWidth; el.dataset.done = '1'; } };
const past = (j: Journal) => j.days.map((d) => d.day).filter((d) => d <= j.today).slice(-12);

function useRest(book: Book) {
  return (list: Pupil[], day: string) => {
    const set = (came: Came | null) => book.mark(day, list.map((e) => ({ enroll_id: e.enroll_id, came, reason: '' }))); set(Came.keldi);
    const id = notifications.show({ color: 'green', message: <Row justify="space-between"><span>{list.length} o'quvchi keldi deb belgilandi</span><Button size="compact-sm" variant="default" onClick={() => { set(null); notifications.hide(id); }}>Bekor qilish</Button></Row> });
  };
}

function DayMarks({ g }: { g: GroupRow }) {
  const now = today(); const book = useBook(g.id, addDays(now, -60), now); const [day, setDay] = useState<string>(); const rest = useRest(book); const off = !useMine().can('davomat', 2); const taught = useTaught(g);
  return (<>
    <Load of={book.q}>{(j) => {
      const days = past(j); const cur = day && days.includes(day) ? day : days.at(-1); if (!cur) return <Empty>Hali dars bo'lmagan</Empty>;
      const list = j.pupils.filter((e) => inGroup(e, cur)); const wait = list.filter((e) => !markOf(j, e, cur).came);
      return (
        <>
          <Strip days={days} value={cur} now={j.today} onPick={setDay} />
          {!list.length ? <Empty>Bu kuni guruhda o'quvchi yo'q</Empty> : !wait.length ? <Text ta="center" size="sm" fw={600} my="sm">{list.filter((e) => markOf(j, e, cur).came !== Came.kelmadi).length} / {list.length} keldi, davomat kiritilgan</Text>
            : off ? <Text ta="center" size="sm" fw={600} my="sm">{wait.length} o'quvchi belgilanmagan</Text>
              : <Button fullWidth size="md" my="sm" leftSection={<IconChecks size={20} />} onClick={() => rest(wait, cur)}>{wait.length === list.length ? 'Hammasi keldi' : `Qolgan ${wait.length} tasi keldi`}</Button>}
          {(() => { const d = j.days.find((x) => x.day === cur)!; return d.taught_by && (taught.may || d.taught_by !== g.teacher_id) && <Row justify="space-between" mb="sm"><Text size="sm">Darsni o'tdi: <b>{d.teacher}</b></Text>{taught.may && <Button size="xs" variant="default" onClick={() => taught.open(d)}>Almashtirish</Button>}</Row>; })()}
          {list.map((e) => { const m = markOf(j, e, cur); const save = (x: Mark) => book.mark(cur, [{ enroll_id: e.enroll_id, ...x }]); return (
            <div key={`${e.enroll_id}${cur}`} className="mark-row">
              <Row wrap="nowrap" gap="sm"><Text size="sm" fw={600} flex={1} miw={0} lh={1.25} style={{ overflowWrap: 'anywhere' }}>{e.name}</Text><Choices who={e.name} m={m} off={off} small onPick={save} /></Row>
              {m.came === Came.kelmadi && <Box mt="xs"><Reason m={m} off={off} onSave={save} /></Box>}
            </div>); })}
        </>
      );
    }}</Load>
    {taught.sheet}
  </>);
}

function MonthMarks({ g }: { g: GroupRow }) {
  const now = today(); const [month, setMonth] = useState(now.slice(0, 7)); const book = useBook(g.id, `${month}-01`, addDays(`${addMonths(month, 1)}-01`, -1)); const rest = useRest(book);
  const [open, setOpen] = useState<string>(); const { can } = useMine(); const off = !can('davomat', 2); const taught = useTaught(g);
  const excel = async (j: Journal) => { const { toExcel } = await import('../excel'); const days = j.days.filter((d) => d.day <= j.today); await toExcel(`${g.name} davomat ${month}`, ["O'quvchi", ...days.map((d) => dayText(d.day)), 'Davomat, %'], j.pupils.map((e) => [e.name, ...days.map((d) => { const m = markOf(j, e, d.day); return m.came && describe(m); }), share(j.marks.filter((m) => m.enroll_id === e.enroll_id))])); };
  return (
    <>
      <Row justify="space-between" mb="md">
        <Row gap={6}>
          <ActionIcon variant="default" size={38} aria-label="Oldingi oy" onClick={() => setMonth(addMonths(month, -1))}><IconChevronLeft size={18} /></ActionIcon>
          <Text fw={600} w={140} ta="center">{monthText(month)}</Text>
          <ActionIcon variant="default" size={38} aria-label="Keyingi oy" disabled={month >= now.slice(0, 7)} onClick={() => setMonth(addMonths(month, 1))}><IconChevronRight size={18} /></ActionIcon>
        </Row>
        {book.q.data && (() => { const j = book.q.data; const day = j.days.filter((d) => d.day <= j.today).at(-1)?.day; const list = day ? j.pupils.filter((e) => inGroup(e, day)) : []; const wait = list.filter((e) => !markOf(j, e, day!).came); return (
          <Row gap="sm">
            {can('excel') && j.pupils.length > 0 && <Button variant="default" leftSection={<IconDownload size={18} />} onClick={() => excel(j)}>Excel</Button>}
            {!off && wait.length > 0 && <Button leftSection={<IconChecks size={18} />} onClick={() => rest(wait, day!)}>{day === j.today ? 'Bugun' : dayText(day!)}: {wait.length === list.length ? 'hammasi keldi' : `qolgan ${wait.length} tasi keldi`}</Button>}
          </Row>); })()}
      </Row>
      <Load of={book.q}>{(j) => (!j.days.length ? <Empty>Bu oyda dars yo'q</Empty> : !j.pupils.length ? <Empty>Bu oyda guruhda o'quvchi yo'q</Empty> : (
        <>
          <Box key={month} ref={toNow} style={{ overflow: 'auto', maxHeight: '64vh', position: 'relative' }}>
            <table className="att">
              <thead><tr>
                <th className="who">O'quvchi</th>
                {j.days.map((d) => <th key={d.day} data-last={d.day === past(j).at(-1) || undefined} className={d.day === j.today ? 'now' : ''}><Text size="xs" c="dimmed">{DAYS[weekday(d.day) - 1]}</Text>{taught.may && d.taught_by ? <button type="button" className="link" title={`Darsni ${d.teacher} o'tdi`} aria-label={`${dayText(d.day)}: darsni kim o'tdi`} onClick={() => taught.open(d)}><b>{Number(d.day.slice(8))}</b></button> : <b>{Number(d.day.slice(8))}</b>}{d.taught_by && d.taught_by !== g.teacher_id && <Text size="xs" fw={600} c="orange" title={`Darsni ${d.teacher} o'tdi`}>o'rniga</Text>}{d.moved_from && <Text size="xs" fw={600} c="violet" title={`${dayText(d.moved_from)}dan ko'chirilgan`}>ko'chgan</Text>}</th>)}
                <th className="pct">Davomat</th>
              </tr></thead>
              <tbody>{j.pupils.map((e) => { const pct = share(j.marks.filter((m) => m.enroll_id === e.enroll_id)); return (
                <tr key={e.enroll_id}>
                  <td className="who"><Row gap="sm" wrap="nowrap"><Face name={e.name} size={30} />{can('oquvchilar') ? <Text component={Link} to={`/oquvchilar/${e.student_id}`} size="sm" fw={500} truncate>{e.name}</Text> : <Text size="sm" fw={500} truncate>{e.name}</Text>}</Row></td>
                  {j.days.map(({ day: d }) => {
                    const cls = d === j.today ? 'now' : ''; if (frozen(e, d)) return <td key={d} className={cls}><Text ta="center" c="cyan" title="Muzlatilgan"><IconSnowflake size={16} role="img" aria-label="Muzlatilgan" style={{ verticalAlign: -3 }} /></Text></td>; if (!inGroup(e, d)) return <td key={d} className={cls}><Text ta="center" c="dimmed" title="Guruhda emas">–</Text></td>; if (d > j.today) return <td key={d} className={cls} />;
                    const key = `${e.enroll_id} ${d}`; const m = markOf(j, e, d); const text = `${dayText(d)}: ${describe(m)}`; const save = (x: Mark) => book.mark(d, [{ enroll_id: e.enroll_id, ...x }]);
                    return (
                      <td key={d} className={cls}>
                        <Popover opened={open === key} onChange={(o) => !o && setOpen(undefined)} width={276} position="bottom" withArrow shadow="md" trapFocus returnFocus>
                          <Popover.Target><Tooltip label={text} disabled={open === key}><UnstyledButton className="cell" disabled={off} data-open={open === key || undefined} aria-label={`${e.name}, ${text}`} onClick={() => setOpen(open === key ? undefined : key)}><MarkIcon m={m} /></UnstyledButton></Tooltip></Popover.Target>
                          <Popover.Dropdown><Text size="sm" fw={600} mb="xs">{e.name}, {dayText(d)}</Text><Choices who={e.name} m={m} off={off} onPick={(x) => { save(x); if (x.came !== Came.kelmadi) setOpen(undefined); }} />{m.came === Came.kelmadi && <Box mt="xs"><Reason m={m} off={off} onSave={save} onDone={() => setOpen(undefined)} /></Box>}</Popover.Dropdown>
                        </Popover>
                      </td>
                    );
                  })}
                  <td className="pct">{pct == null ? '–' : `${pct}%`}</td>
                </tr>); })}</tbody>
            </table>
          </Box>
          <Row gap="lg" mt="md">{([['Keldi', Came.keldi, ''], ['Kechikdi', Came.kechikdi, ''], ['Sababsiz', Came.kelmadi, ''], ['Sababli', Came.kelmadi, '-']] as const).map(([t, came, reason]) => <Row key={t} gap={8}><MarkIcon m={{ came, reason }} /><Text size="sm">{t}</Text></Row>)}</Row>
        </>
      ))}</Load>
      {taught.sheet}
    </>
  );
}

/** 5 ballikda to'rtta tugma, boshqasida ball yoziladi. Boshqa tizimda qo'yilgan eski baho yonida ko'rinadi. */
function GradePick({ e, m, scale, off, away, onSave }: { e: Pupil; m: MarkRow; scale: number; off: boolean; away: boolean; onSave: (set: GradeEdit) => void }) {
  const old = m.grade != null && m.out_of !== scale; const now = old ? null : m.grade ?? null;
  const save = (grade: number | null) => { if (grade !== now) onSave({ grade, out_of: scale }); };
  return (
    <Row gap={8} wrap="nowrap">
      {old && <Row gap={2} wrap="nowrap"><Grade m={m} />{!off && <ActionIcon variant="subtle" color="gray" size={34} aria-label={`${e.name}: eski bahoni olib tashlash`} title="Eski bahoni olib tashlash" onClick={() => onSave({ grade: null, out_of: scale })}><IconX size={16} /></ActionIcon>}</Row>}
      {scale === 5 ? <div className="choices">{[5, 4, 3, 2].map((n) => <button key={n} type="button" disabled={off || (away && now !== n)} className={`choice g${n}`} aria-pressed={now === n} aria-label={`${e.name}: ${n} baho`} onClick={() => save(now === n ? null : n)}><b>{n}</b></button>)}</div>
        : <NumberInput key={now} w={104} hideControls readOnly={off} aria-label={`${e.name}: baho, ${scale} balldan`} min={0} max={scale} clampBehavior="strict" allowDecimal={false} allowNegative={false} rightSection={<Text size="sm" c="dimmed">/ {scale}</Text>} rightSectionWidth={50} rightSectionPointerEvents="none" defaultValue={now ?? ''}
          onKeyDown={(x) => { if (x.key === 'Enter') x.currentTarget.blur(); }} onBlur={(x) => save(x.currentTarget.value === '' ? null : Number(x.currentTarget.value))} />}
    </Row>
  );
}
function ScaleSheet({ g, onClose }: { g: GroupRow; onClose: () => void }) {
  const save = useSave(); const ready = ['5', '10', '100']; const [pick, setPick] = useState(ready.includes(String(g.scale)) ? String(g.scale) : 'boshqa'); const [own, setOwn] = useState<number | string>(g.scale);
  const submit = () => { const scale = Number(pick === 'boshqa' ? own : pick); return scale >= 3 && scale <= 100 ? save.run(() => saveScale(g.id, { scale }), `${g.name}: ${scale} ballik`, onClose) : save.setError("Eng yuqori ball 3 dan 100 gacha bo'ladi"); };
  return (
    <Sheet opened onClose={onClose} title={`Baho tizimi: ${g.name}`}>
      <Form save={save} submit={submit}>
        <SegmentedControl fullWidth aria-label="Necha ballik" value={pick} onChange={setPick} data={[...ready.map((x) => ({ value: x, label: `${x} ballik` })), { value: 'boshqa', label: 'Boshqa' }]} />
        {pick === 'boshqa' && <NumberInput label="Eng yuqori ball" placeholder="30" withAsterisk min={3} max={100} allowDecimal={false} allowNegative={false} value={own} onChange={setOwn} />}
        <Text size="sm" c="dimmed">Faqat shu guruhga. Oldin qo'yilgan baholar o'zgarmaydi.</Text>
      </Form>
    </Sheet>
  );
}
function GradeRow({ e, m, scale, off, onSave }: { e: Pupil; m: MarkRow; scale: number; off: boolean; onSave: (set: GradeEdit, done?: string) => void }) {
  const [open, setOpen] = useState(false); const away = m.came === Came.kelmadi; const shut = !open && !m.remark;
  return (
    <div className="mark-row grade-row">
      <Row wrap="nowrap" gap="sm" miw={0}><Box visibleFrom="sm"><Face name={e.name} size={34} /></Box><div style={{ minWidth: 0 }}><Text size="sm" fw={600} lh={1.25} style={{ overflowWrap: 'anywhere' }}>{e.name}</Text>{!off && shut && !away && <button type="button" className="link grade-add" aria-label={`${e.name}: izoh yozish`} onClick={() => setOpen(true)}>Izoh yozish</button>}</div></Row>
      {away && m.grade == null ? <Badge variant="light" color="gray" tt="none">Kelmagan</Badge> : <GradePick e={e} m={m} scale={scale} off={off} away={away} onSave={onSave} />}
      {(!away || m.remark) && <TextInput key={`${open}${m.remark}`} className={`grade-note${shut ? ' shut' : ''}`} aria-label={`${e.name}: ota-onasiga izoh`} placeholder={off ? "Izoh yo'q" : 'Ota-onasiga izoh (ixtiyoriy)'} maxLength={300} readOnly={off} autoFocus={open && !m.remark} defaultValue={m.remark}
        onKeyDown={(x) => { if (x.key === 'Enter') x.currentTarget.blur(); }} onBlur={(x) => { const remark = x.currentTarget.value.trim(); if (remark !== m.remark) onSave({ remark }, remark ? 'Izoh saqlandi' : 'Izoh olib tashlandi'); }} />}
    </div>
  );
}
function Grades({ g }: { g: GroupRow }) {
  const now = today(); const book = useBook(g.id, addDays(now, -60), now); const [day, setDay] = useState<string>(); const [scaling, setScaling] = useState(false); const off = !useMine().can('davomat', 2);
  return (
    <Load of={book.q}>{(j) => {
      const days = past(j); const cur = day && days.includes(day) ? day : days.at(-1); if (!cur) return <Empty>Hali dars bo'lmagan</Empty>;
      const list = j.pupils.filter((e) => inGroup(e, cur)); const { homework: task, photos } = j.days.find((d) => d.day === cur)!;
      return (
        <>
          <Strip days={days} value={cur} now={j.today} onPick={setDay} />
          <div className="journal">
            <section>
              <Textarea key={cur} label={`Uyga vazifa, ${dayText(cur)}`} placeholder="Masalan: Unit 7, 3–5-mashqlar" autosize minRows={3} maxLength={2000} readOnly={off} defaultValue={task} onBlur={(e) => { const v = e.currentTarget.value.trim(); if (v !== task) book.homework(cur, v); }} />
              {!off && <Text size="sm" c="dimmed" mt={8} mb="sm">Yozib bo'lgach o'zi saqlanadi</Text>}
              {!off && photos.length < 5 && <PhotoButtons busy={book.busy} onFiles={(f) => book.addPhotos(cur, f)} />}
              <Photos list={photos} onRemove={off ? undefined : (x) => book.dropPhoto(cur, x)} />
            </section>
            <section>
              <Row justify="space-between"><Text fw={600} size="sm">Baho va izoh</Text>{off ? <Text size="sm" c="dimmed">{g.scale} ballik</Text> : <Button size="xs" variant="default" leftSection={<IconAdjustments size={16} />} aria-label={`Baho tizimi: ${g.scale} ballik`} onClick={() => setScaling(true)}>{g.scale} ballik</Button>}</Row>
              {scaling && <ScaleSheet g={g} onClose={() => setScaling(false)} />}
              {!list.length && <Empty>Bu kuni guruhda o'quvchi yo'q</Empty>}
              {list.map((e) => <GradeRow key={`${e.enroll_id}${cur}`} e={e} m={markOf(j, e, cur)} scale={g.scale} off={off} onSave={(set, done) => book.grade(cur, e, set, done)} />)}
            </section>
          </div>
        </>
      );
    }}</Load>
  );
}

function Moments({ g }: { g: GroupRow }) {
  // Botdagi havola eski kunni ochishi ham mumkin.
  const now = today(); const { get, put } = useQuery(); const day = get('kun') ?? ''; const old = /^\d{4}-\d\d-\d\d$/.test(day) && day < addDays(now, -60);
  const q = useJournal(g.id, old ? { from: day, to: addDays(day, 60) } : { from: addDays(now, -60), to: now });
  return (
    <Load of={q}>{(j) => {
      const near = past(j); const days = j.days.some((d) => d.day === day && day <= j.today) && !near.includes(day) ? [day, ...near] : near; const cur = days.includes(day) ? day : days.at(-1); if (!cur) return <Empty>Hali dars bo'lmagan</Empty>;
      return <><Strip days={days} value={cur} now={j.today} onPick={(kun) => put({ kun })} /><Box mt="sm"><Shots key={cur} g={g} day={cur} /></Box></>;
    }}</Load>
  );
}

const show = (el: HTMLElement | null) => { if (el && !el.dataset.done) { el.scrollIntoView({ block: 'nearest', inline: 'center' }); el.dataset.done = '1'; } };
export default function JournalPage() {
  const now = today(); const { q: list, live } = useMyGroups(); const day = useSchedule({ from: now, to: now }); const { get, put } = useQuery(); const { me, can } = useMine(); const phone = usePhone();
  const first = useRef<number>(undefined); // birinchi belgidan keyin ro'yxat yangilansa ham, tanlangan guruh almashib ketmaydi
  return (
    <>
      <Head title="Davomat" hint={can('davomat', 2) ? undefined : "Faqat ko'rish"} />
      <Load of={{ data: list.data && day.data, error: list.error ?? day.error, refetch: () => { list.refetch(); day.refetch(); } }}>{({ lessons }) => {
        const row = (id: number) => lessons.find((l) => l.group_id === id); const at = (g: GroupRow) => row(g.id)?.start ?? '99';
        const all = [...live].sort((a, b) => at(a).localeCompare(at(b)) || a.name.localeCompare(b.name)); if (!all.length) return <Card><Empty>Guruh yo'q</Empty></Card>;
        first.current ??= (all.find((g) => row(g.id) && !row(g.id)!.marked && at(g) <= time()) ?? all[0]).id;
        const g = all.find((x) => x.id === Number(get('guruh') ?? first.current)) ?? all[0]; const parts = [{ value: 'davomat', label: 'Davomat' }, { value: 'baho', label: 'Vazifa va baho' }, ...(me.teacher || me.shares ? [{ value: 'lavha', label: 'Lavhalar' }] : [])]; const part = parts.find((p) => p.value === get('qism'))?.value ?? 'davomat'; const l = row(g.id);
        return (
          <>
            <div className="pick" style={{ marginBottom: 12 }}>{all.map((x) => { const t = row(x.id); return (
              <UnstyledButton key={x.id} className="card gpick" aria-pressed={x === g} ref={x === g ? show : undefined} onClick={() => put({ guruh: String(x.id), kun: null })}>
                <GroupTag g={x} />
                <Row gap={8} mt={4}><Text size="xs" c="dimmed">{t?.start ?? x.plan.start}</Text>{t && <Badge size="sm" variant="light" tt="none" color={t.marked ? 'green' : 'yellow'}>{t.marked ? 'Kiritilgan' : 'Bugun'}</Badge>}</Row>
              </UnstyledButton>); })}</div>
            <Card title={g.name} hint={[!me.teacher && g.teacher, l ? `Bugun ${l.start}–${l.end}, ${l.room}` : "Bugun dars yo'q"].filter(Boolean).join('. ')}>
              <SegmentedControl mb="md" w={{ base: '100%', sm: 'auto' }} aria-label="Bo'lim" value={part} onChange={(v) => put({ qism: v === 'davomat' ? null : v, kun: null })} data={parts} />
              {part === 'lavha' ? <Moments key={g.id} g={g} /> : part === 'baho' ? <Grades key={g.id} g={g} /> : phone ? <DayMarks key={g.id} g={g} /> : <MonthMarks key={g.id} g={g} />}
            </Card>
          </>
        );
      }}</Load>
    </>
  );
}
