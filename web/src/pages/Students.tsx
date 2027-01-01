import { ActionIcon, Alert, Badge, Button, Chip, Collapse, CopyButton, FileButton, Grid, Group as Row, Menu, SegmentedControl, Select, Stack, Switch, Table, Text, Textarea, TextInput } from '@mantine/core';
import { IconArchive, IconArrowBackUp, IconBrandTelegram, IconChecklist, IconChevronDown, IconCopy, IconDots, IconDownload, IconEdit, IconMessage2, IconFileSpreadsheet, IconKey, IconNote, IconPhone, IconPlus, IconUpload, IconUserCheck, IconUserPlus, IconX } from '@tabler/icons-react';
import { keepPreviousData, useQuery as useRequest } from '@tanstack/react-query';
import { useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { acceptTrial, addNote, addRelative, archiveStudent, type Cabinet, createStudent, enrollStudent, type ImportCheck, importStudents, leaveGroup, lookup, openCabinet, removeRelative, Status, students, type StudentFull, type StudentRow, type StudentsParams, updateStudent, useStudentMarks, useStudentOne, useStudents, useTeachers } from '../api.gen';
import type { Row as FileRow } from '../excel';
import { dayText, phoneText, share, today, useMine, useMyGroups, useSave, when } from '../lib';
import { Grade, GroupTag, MarkIcon, STATUS, StatusBadge } from '../study';
import { Ask, Card, Empty, Face, Fail, Form, Head, Line, Load, Pages, Phone, Search, Sheet, usePhone, useQuery } from '../ui';
import { LetterSheet } from './Letters';
import { StudentMoney } from './Money';
import { EnrollMore, Frozen, StudentDiscounts } from './Relief';

const openIn = (s: StudentRow) => s.enrolls.filter((e) => !e.to);
const InBot = () => <IconBrandTelegram size={14} color="var(--mantine-color-brand-5)" role="img" aria-label="Botga ulangan" style={{ verticalAlign: -2, marginLeft: 4 }} />;
const Tel = ({ d, bot }: { d?: string | null; bot: boolean }) => (d ? <Text size="xs" c="dimmed" style={{ whiteSpace: 'nowrap' }}>{phoneText(d)}{bot && <InBot />}</Text> : null);

/** Ro'yxat: kompyuterda jadval, telefonda qatorlar. */
export function StudentTable({ filter }: { filter: StudentsParams }) {
  const q = useQuery(); const go = useNavigate(); const phone = usePhone(); const { of } = useMyGroups();
  const list = useStudents({ ...filter, page: q.page }, { query: { placeholderData: keepPreviousData } });
  return (
    <Load of={list}>{(d) => (!d.rows.length ? <Empty>Bunday o'quvchi topilmadi</Empty> : (
      <>
        {phone ? d.rows.map((s) => <Line key={s.id} to={`/oquvchilar/${s.id}`} left={<Face name={s.name} />} title={s.name} sub={openIn(s).map((e) => of(e.group_id)?.name).filter(Boolean).join(', ') || undefined} right={<StatusBadge s={s} />} />) : (
          <Table className="tbl" highlightOnHover>
            <Table.Thead><Table.Tr><Table.Th>O'quvchi</Table.Th><Table.Th>Guruhlari</Table.Th><Table.Th>Holat</Table.Th><Table.Th>Ota-onasi</Table.Th></Table.Tr></Table.Thead>
            <Table.Tbody>{d.rows.map((s) => (
              <Table.Tr key={s.id} onClick={() => go(`/oquvchilar/${s.id}`)}>
                <Table.Td><Row gap="sm" wrap="nowrap"><Face name={s.name} size={36} /><div><Text component={Link} to={`/oquvchilar/${s.id}`} size="sm" fw={600} onClick={(e) => e.stopPropagation()}>{s.name}</Text><Tel d={s.phone} bot={s.bot} /></div></Row></Table.Td>
                <Table.Td><Stack gap={4}>{openIn(s).map((e) => { const g = of(e.group_id); return g && <GroupTag key={e.id} g={g} />; })}</Stack></Table.Td>
                <Table.Td><StatusBadge s={s} /></Table.Td>
                <Table.Td>{s.parent_name && <Text size="sm">{s.parent_name}</Text>}<Tel d={s.parent_phone} bot={s.parent_bot} />{!s.parent_name && !s.parent_phone && <Text size="sm" c="dimmed">Kiritilmagan</Text>}</Table.Td>
              </Table.Tr>))}</Table.Tbody>
          </Table>
        )}
        <Pages total={d.pages} value={q.page} onChange={(n) => q.put({ sahifa: String(n) })} />
      </>
    ))}</Load>
  );
}

/** Avval raqam: tizimda bor bola ikkinchi marta yozilmaydi. */
export function StudentAdd({ groupId, onClose }: { groupId?: number; onClose: () => void }) {
  const { me } = useMine(); const { live, of } = useMyGroups(); const go = useNavigate(); const save = useSave();
  const [phone, setPhone] = useState(''); const [whose, setWhose] = useState('self'); const [fresh, setFresh] = useState(false); const [more, setMore] = useState(false);
  const [v, setV] = useState({ name: '', parent_name: '', other: '' }); const [group, setGroup] = useState(groupId ? String(groupId) : null); const [trial, setTrial] = useState(true);
  const full = phone.length === 9;
  const same = useRequest({ queryKey: ['lookup', phone], queryFn: () => lookup({ phone }), enabled: full, staleTime: 0 });
  const found = same.data ?? []; const creating = full && !!same.data && (!found.length || fresh); const gid = Number(group);
  const join = (id: number, name: string) => (group ? save.run(() => enrollStudent(id, { group_id: gid, trial, phone }), `${name} «${of(gid)?.name}» guruhiga qo'shildi`, onClose) : save.setError('Guruhni tanlang'));
  function submit() {
    if (!full) return save.setError("Raqamni to'liq yozing");
    if (!creating) return;
    if (!v.name.trim()) return save.setError('Ism-familiyani yozing');
    if (me.teacher && !group) return save.setError('Guruhni tanlang');
    if (v.other && v.other.length < 9) { setMore(true); return save.setError("Ikkinchi raqam to'liq emas"); }
    const [own, parent] = whose === 'self' ? [phone, v.other] : [v.other, phone]; let id = 0;
    save.run(async () => { id = await createStudent({ name: v.name, phone: own, parent_name: v.parent_name, parent_phone: parent, group_id: group ? gid : null, trial }); }, `${v.name.trim()} qo'shildi`, () => { onClose(); if (!groupId) go(`/oquvchilar/${id}`); });
  }
  const where = <>
    {!groupId && <Select label="Guruh" placeholder="Guruhni tanlang" searchable clearable={!me.teacher} withAsterisk={me.teacher} data={live.map((g) => ({ value: String(g.id), label: g.name }))} value={group} onChange={setGroup} />}
    {group && <Switch label="Sinov darsidan boshlaydi" checked={trial} onChange={(e) => setTrial(e.currentTarget.checked)} />}
  </>;
  return (
    <Sheet opened onClose={onClose} title="O'quvchi qo'shish">
      <Form save={save} submit={submit} label="Qo'shish" hide={!creating}>
        <Phone label="Telefon raqami" autoFocus value={phone} onChange={(p) => { setPhone(p); setFresh(false); save.setError(''); }} />
        {!full && <Text size="sm" c="dimmed">Raqam tizimda bo'lsa, o'quvchining ismi o'zi chiqadi.</Text>}
        <Fail text={same.error?.message} />
        {found.length > 0 && !fresh && <>
          <Alert color="green" title={found.length > 1 ? "Bu raqamda bir nechta o'quvchi bor" : "Bu o'quvchi tizimda bor"}>
            <Stack gap="sm" mt="xs">{found.map((s) => (
              <Row key={s.id} justify="space-between">
                <Row gap="sm" wrap="nowrap"><Face name={s.name} size={36} /><Text fw={600} size="sm">{s.name}</Text></Row>
                {s.archived ? <Text size="sm">Arxivda, avval arxivdan qaytaring</Text> : s.groups.includes(gid) ? <Text size="sm">Shu guruhda</Text> : <Button size="sm" leftSection={<IconUserCheck size={17} />} loading={save.busy} onClick={() => join(s.id, s.name)}>Guruhga qo'shish</Button>}
              </Row>))}</Stack>
          </Alert>
          {where}
          <Button variant="default" onClick={() => setFresh(true)}>Boshqa o'quvchi, yangi qo'shaman</Button>
        </>}
        {creating && <>
          <div><Text size="sm" fw={500} mb={6}>Bu kimning raqami</Text><SegmentedControl fullWidth aria-label="Bu kimning raqami" value={whose} onChange={setWhose} data={[{ value: 'self', label: "O'quvchining o'zi" }, { value: 'parent', label: 'Ota-onasi' }]} />{whose === 'self' && <Text size="xs" c="dimmed" mt={6}>Bolaning o'z telefoni bo'lmasa, «Ota-onasi»ni tanlang. Shunda davomat xabarlari ham keladi</Text>}</div>
          <TextInput label="Ism-familiya" placeholder="Masalan: Madina Karimova" withAsterisk value={v.name} onChange={(e) => setV({ ...v, name: e.currentTarget.value })} />
          {where}
          <Button variant="subtle" color="gray" px={0} justify="flex-start" rightSection={<IconChevronDown size={16} />} aria-expanded={more} onClick={() => setMore(!more)}>Qo'shimcha ma'lumot (ixtiyoriy)</Button>
          <Collapse expanded={more}><Stack>
            <TextInput label="Ota-onasining ismi" placeholder="Ism-familiya" value={v.parent_name} onChange={(e) => setV({ ...v, parent_name: e.currentTarget.value })} />
            <Phone label={whose === 'self' ? 'Ota-ona telefoni' : "O'quvchining o'z raqami"} value={v.other} onChange={(other) => setV({ ...v, other })} />
          </Stack></Collapse>
        </>}
      </Form>
    </Sheet>
  );
}

function StudentEdit({ s, onClose }: { s: StudentRow; onClose: () => void }) {
  const save = useSave(); const { can } = useMine(); const [v, setV] = useState({ name: s.name, phone: s.phone ?? '', parent_name: s.parent_name, parent_phone: s.parent_phone ?? '' });
  return (
    <Sheet opened onClose={onClose} title="O'quvchini tahrirlash">
      <Form save={save} submit={() => save.run(() => updateStudent(s.id, v), 'Saqlandi', onClose)}>
        <TextInput label="Ism-familiya" data-autofocus withAsterisk value={v.name} onChange={(e) => setV({ ...v, name: e.currentTarget.value })} />
        {can('telefon') && <Phone label="Telefon raqami" value={v.phone} onChange={(phone) => setV({ ...v, phone })} />}
        <TextInput label="Ota-onasining ismi" value={v.parent_name} onChange={(e) => setV({ ...v, parent_name: e.currentTarget.value })} />
        {can('telefon') && <Phone label="Ota-ona telefoni" value={v.parent_phone} onChange={(parent_phone) => setV({ ...v, parent_phone })} />}
      </Form>
    </Sheet>
  );
}
function Join({ s, onClose }: { s: StudentRow; onClose: () => void }) {
  const save = useSave(); const { live } = useMyGroups(); const [group, setGroup] = useState<string | null>(null); const [trial, setTrial] = useState(true); const mine = openIn(s).map((e) => e.group_id);
  return (
    <Sheet opened onClose={onClose} title={`${s.name}: guruhga qo'shish`}>
      <Form save={save} label="Qo'shish" submit={() => (group ? save.run(() => enrollStudent(s.id, { group_id: Number(group), trial }), "Guruhga qo'shildi", onClose) : save.setError('Guruhni tanlang'))}>
        <Select label="Guruh" placeholder="Guruhni tanlang" searchable withAsterisk data={live.filter((g) => !mine.includes(g.id)).map((g) => ({ value: String(g.id), label: g.name }))} value={group} onChange={setGroup} />
        <Switch label="Sinov darsidan boshlaydi" checked={trial} onChange={(e) => setTrial(e.currentTarget.checked)} />
      </Form>
    </Sheet>
  );
}

const RESULT: Record<ImportCheck['state'], string> = { new: 'yangi', join: "guruhga qo'shiladi", skip: 'tizimda bor', error: 'xato' };
/** Daftardan ko'chirish: avval tekshiradi, keyin hammasini birdan saqlaydi. */
function Import({ onClose }: { onClose: () => void }) {
  const save = useSave(); const [file, setFile] = useState<{ name: string; rows: FileRow[]; checks: ImportCheck[] }>();
  const send = (rows: FileRow[], dry: boolean) => importStudents({ rows: rows.map(({ line: _, ...r }) => r), dry });
  const pick = (f: File | null) => f && save.run(async () => { setFile(undefined); const rows = await (await import('../excel')).readFile(f); if (typeof rows === 'string') throw new Error(rows); setFile({ name: f.name, rows, checks: await send(rows, true) }); });
  const n = (k: ImportCheck['state']) => file?.checks.filter((c) => c.state === k).length ?? 0; const bad = n('error'); const fresh = n('new') + n('join');
  return (
    <Sheet opened onClose={onClose} title="Excel'dan ko'chirish">
      <Stack>
        <Text size="sm">1. Shablonni yuklab oling va daftardagi o'quvchilarni yozing. Har qator bitta o'quvchi. Guruh nomi tizimdagidek bo'lsin, avval guruhlarni oching.</Text>
        <Button variant="default" leftSection={<IconDownload size={18} />} onClick={() => save.run(async () => (await import('../excel')).template())}>Shablonni yuklab olish</Button>
        <Text size="sm">2. To'ldirilgan faylni tanlang. Avval tekshirib ko'rsatamiz, darrov saqlanmaydi.</Text>
        <FileButton accept=".xlsx" onChange={pick}>{(p) => <Button {...p} variant={file ? 'default' : 'filled'} loading={save.busy} leftSection={<IconUpload size={18} />}>{file ? 'Boshqa fayl' : 'Faylni tanlash'}</Button>}</FileButton>
        <Fail text={save.error} />
        {file && <>
          <div className="note"><Text size="sm" fw={600} style={{ overflowWrap: 'anywhere' }}>{file.name}</Text><Text size="sm">{(['new', 'join', 'skip', 'error'] as const).filter(n).map((k) => `${n(k)} ta ${RESULT[k]}`).join(', ')}</Text></div>
          {bad > 0 && <div>{file.checks.flatMap((c, i) => (c.error ? [{ c, r: file.rows[i] }] : [])).slice(0, 50).map(({ c, r }) => <Line key={r.line} title={`${r.line}-qator: ${r.name || 'ismsiz'}`} sub={c.error} />)}</div>}
          {bad > 0 ? <Text size="sm">Shu qatorlarni faylda to'g'rilab, qayta tanlang.</Text> : <Button size="md" disabled={!fresh} loading={save.busy} onClick={() => save.run(() => send(file.rows, false), `${fresh} ta o'quvchi ko'chirildi`, onClose)}>{fresh ? `${fresh} ta o'quvchini saqlash` : 'Hammasi tizimda bor'}</Button>}
        </>}
      </Stack>
    </Sheet>
  );
}

export default function Students() {
  const { me, can } = useMine(); const q = useQuery(); const { live, of } = useMyGroups(); const save = useSave(); const phone = usePhone();
  const [open, setOpen] = useState<'add' | 'import'>(); const teachers = useTeachers({ query: { enabled: !me.teacher } }).data ?? [];
  const status = Object.values(Status).find((x) => x === q.get('holat')); const id = (k: string) => Number(q.get(k)) || undefined;
  const filter: StudentsParams = { q: q.get('q'), status, group: id('guruh'), teacher: id('oqituvchi') };
  const page = useStudents({ ...filter, page: q.page }, { query: { placeholderData: keepPreviousData } }).data;
  const edits = can('oquvchilar', 2); const imports = edits && !me.teacher;
  const excel = () => save.run(async () => {
    const rows: StudentRow[] = []; for (let i = 1, pages = 1; i <= pages; i++) { const d = await students({ ...filter, page: i }); rows.push(...d.rows); pages = d.pages; }
    await (await import('../excel')).toExcel("O'quvchilar", ['Ism-familiya', 'Telefon', 'Guruhlari', 'Holat', 'Ota-onasi', 'Ota-ona telefoni'], rows.map((s) => [s.name, s.phone && phoneText(s.phone), openIn(s).map((e) => of(e.group_id)?.name).filter(Boolean).join(', '), STATUS[s.status][0], s.parent_name, s.parent_phone && phoneText(s.parent_phone)]));
  });
  const files = [...(can('excel') ? [{ label: "Ro'yxatni yuklab olish", icon: IconDownload, run: excel }] : []), ...(imports ? [{ label: "Excel'dan ko'chirish", icon: IconUpload, run: () => setOpen('import') }] : [])];
  return (
    <>
      <Head title={me.teacher ? "O'quvchilarim" : "O'quvchilar"} hint={page && `${page.total} ta`}>
        {files.length > 0 && <Menu position="bottom-end"><Menu.Target>{phone ? <ActionIcon variant="default" size={42} aria-label="Excel" loading={save.busy}><IconFileSpreadsheet size={20} /></ActionIcon> : <Button variant="default" loading={save.busy} leftSection={<IconFileSpreadsheet size={18} />}>Excel</Button>}</Menu.Target>
          <Menu.Dropdown>{files.map((f) => <Menu.Item key={f.label} leftSection={<f.icon size={17} />} onClick={f.run}>{f.label}</Menu.Item>)}</Menu.Dropdown></Menu>}
        {edits && <Button leftSection={<IconUserPlus size={18} />} onClick={() => setOpen('add')}>Qo'shish</Button>}
      </Head>
      <Card>
        <Stack gap="sm" mb="sm">
          <Row gap="sm">
            <Search placeholder={can('telefon') ? 'Ism yoki telefon' : 'Ism'} />
            <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="Guruh" placeholder="Guruh" clearable searchable data={live.map((g) => ({ value: String(g.id), label: g.name }))} value={q.get('guruh') ?? null} onChange={(guruh) => q.put({ guruh, sahifa: null })} />
            {!me.teacher && <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="O'qituvchi" placeholder="O'qituvchi" clearable searchable data={teachers.filter((t) => t.teacher || live.some((g) => g.teacher_id === t.id)).map((t) => ({ value: String(t.id), label: t.name }))} value={q.get('oqituvchi') ?? null} onChange={(oqituvchi) => q.put({ oqituvchi, sahifa: null })} />}
          </Row>
          <div className="pick">{([[undefined, 'Hammasi', page?.counts.all], ...(['faol', 'sinov', 'ketgan', 'guruhsiz'] as const).filter((k) => k !== 'guruhsiz' || !me.teacher).map((k) => [k, STATUS[k][0], page?.counts[k]])] as [Status | undefined, string, number?][]).map(([k, label, n]) => <button key={label} type="button" className="chip" aria-pressed={status === k} onClick={() => q.put({ holat: k, sahifa: null })}>{label}<span>{n}</span></button>)}</div>
          <Fail text={save.error} />
        </Stack>
        <StudentTable filter={filter} />
      </Card>
      {open === 'add' && <StudentAdd onClose={() => setOpen(undefined)} />}
      {open === 'import' && <Import onClose={() => setOpen(undefined)} />}
    </>
  );
}

function Marks({ id }: { id: number }) {
  const list = useStudentMarks(id); const { of } = useMyGroups(); const pct = share(list.data ?? []);
  return (
    <Card icon={IconChecklist} title="Davomat va baholar" hint="Oxirgi 3 oy" right={pct != null && <Badge size="lg" variant="light" tt="none" color={pct < 70 ? 'red' : pct < 85 ? 'yellow' : 'green'}>{pct}% kelgan</Badge>}>
      <Load of={list}>{(all) => { const rows = all.filter((m) => m.came || m.grade != null || m.remark).slice(0, 12); return rows.length ? rows.map((m) => <Line key={`${m.enroll_id}${m.day}`} left={<MarkIcon m={m} />} title={dayText(m.day)} sub={<>{of(m.group_id)?.name}{m.reason && `, sababi: ${m.reason}`}{m.remark && <><br />Izoh: {m.remark}</>}</>} right={<Grade m={m} />} />) : <Empty>Hali belgi yo'q</Empty>; }}</Load>
    </Card>
  );
}

/** Yana bir yaqini. Ota-ona bilan bir xil xabar oladi. */
const KIN = ['Otasi', 'Onasi', 'Bobosi', 'Buvisi', 'Akasi', 'Opasi'];
function RelativeSheet({ s, onClose }: { s: StudentRow; onClose: () => void }) {
  const save = useSave(); const [name, setName] = useState(''); const [phone, setPhone] = useState('');
  return (
    <Sheet opened onClose={onClose} title="Yaqinini qo'shish">
      <Form save={save} label="Qo'shish" submit={() => (!name.trim() ? save.setError('Kimi ekanini yozing') : phone.length < 9 ? save.setError("Telefon raqamini to'liq yozing") : save.run(() => addRelative(s.id, { name, phone }), `${name} qo'shildi`, onClose))}>
        <div>
          <Text size="sm" fw={500} mb={6}>O'quvchining kimi</Text>
          <Chip.Group value={name} onChange={(v) => setName(v as string)}><Row gap={6} mb="xs">{KIN.map((k) => <Chip key={k} value={k} size="sm">{k}</Chip>)}</Row></Chip.Group>
          <TextInput aria-label="Kimi" placeholder="Masalan: Buvisi Nodira" maxLength={60} value={name} onChange={(e) => setName(e.currentTarget.value)} />
        </div>
        <Phone label="Telefon raqami" value={phone} onChange={setPhone} />
        <Text size="sm" c="dimmed">Ota-onaga boradigan hamma xabar unga ham boradi, kabinetda to'lovni ham ko'radi. Buning uchun botda raqamini yuborsin.</Text>
      </Form>
    </Sheet>
  );
}
/** Ota-onaga, yaqiniga yoki o'quvchining o'ziga kabinet paroli. */
function CabinetSheet({ s, onClose }: { s: StudentFull; onClose: () => void }) {
  const save = useSave(); const [who, setWho] = useState(s.parent_phone ? 'parent' : 'self'); const [got, setGot] = useState<Cabinet>(); const kin = s.relatives.find((r) => String(r.id) === who); const tel = kin ? kin.phone : who === 'parent' ? s.parent_phone : s.phone;
  const text = got && `${location.origin}\nTelefon: ${phoneText(got.phone)}\nParol: ${got.password}`;
  return (
    <Sheet opened onClose={onClose} title="Kabinetga kirish">
      {got ? (
        <Stack>
          <div className="note"><Text size="sm">{location.host}</Text><Text size="sm">Telefon: <b>{phoneText(got.phone)}</b></Text><Text size="sm">Parol: <Text span fw={700} size="lg" ff="monospace">{got.password}</Text></Text></div>
          <Text size="sm">Parol faqat hozir ko'rinadi. Birinchi kirganda o'zi yangisini qo'yadi.</Text>
          <CopyButton value={text!}>{({ copied, copy }) => <Button leftSection={<IconCopy size={17} />} onClick={copy}>{copied ? 'Nusxalandi' : 'Nusxa olish'}</Button>}</CopyButton>
        </Stack>
      ) : (
        <Form save={save} label="Parol berish" hide={!tel} submit={() => save.run(async () => setGot(await openCabinet(s.id, { parent: who === 'parent', relative: kin?.id })))}>
          {s.relatives.length ? <Select label="Kimga" allowDeselect={false} data={[{ value: 'parent', label: s.parent_name || 'Ota-onasi' }, ...s.relatives.map((r) => ({ value: String(r.id), label: r.name })), { value: 'self', label: "O'quvchining o'zi" }]} value={who} onChange={(v) => setWho(v!)} />
            : <SegmentedControl fullWidth aria-label="Kimga" data={[{ value: 'parent', label: 'Ota-onasiga' }, { value: 'self', label: "O'quvchining o'ziga" }]} value={who} onChange={setWho} />}
          {tel ? <Text size="sm">{phoneText(tel)} raqami bilan kiradi: davomat, baho, uyga vazifa va jadvalni ko'radi. Oldin parol berilgan bo'lsa, eskisi ishlamay qoladi.</Text> : <Text size="sm">Avval telefon raqamini kiriting: o'quvchini tahrirlash oynasida.</Text>}
        </Form>
      )}
    </Sheet>
  );
}

export function StudentPage() {
  const id = Number(useParams().id); const one = useStudentOne(id); const { me, can } = useMine(); const { of } = useMyGroups(); const save = useSave(); const go = useNavigate();
  const [open, setOpen] = useState<'edit' | 'join' | 'away' | 'cabinet' | 'letter' | 'kin'>(); const [note, setNote] = useState(''); const close = () => setOpen(undefined); const phones = can('telefon');
  const contact = (who: string, tel: string | null | undefined, bot: boolean, drop?: () => void) => <Row justify="space-between" wrap="nowrap"><div style={{ minWidth: 0 }}><Text size="xs" c="dimmed">{who}</Text>{tel ? <Text component="a" href={`tel:+998${tel}`} fw={600} style={{ whiteSpace: 'nowrap' }}>{phoneText(tel)}</Text> : <Text size="sm">Kiritilmagan</Text>}{tel && <Text size="xs" c={bot ? undefined : 'dimmed'}>{bot ? <>Botga ulangan<InBot /></> : 'Botga ulanmagan'}</Text>}</div><Row gap={6} wrap="nowrap">{drop && <ActionIcon variant="default" size={38} aria-label={`${who}: olib tashlash`} disabled={save.busy} onClick={drop}><IconX size={18} /></ActionIcon>}{tel && <ActionIcon component="a" href={`tel:+998${tel}`} variant="default" size={38} aria-label={`${who}: qo'ng'iroq`}><IconPhone size={18} /></ActionIcon>}</Row></Row>;
  return (
    <Load of={one}>{(s) => {
      const edits = can('oquvchilar', 2) && !s.archived; const files = can('oquvchilar', 2) && can('arxiv');
      return (
        <>
          <Head title={<Row gap="md" component="span" wrap="nowrap"><Face name={s.name} size={48} /><span style={{ overflowWrap: 'anywhere' }}>{s.name}</span></Row>}>
            <StatusBadge s={s} />
            {(edits || (files && !s.archived)) && <Menu position="bottom-end" width={220}>
              <Menu.Target><ActionIcon variant="default" size={38} aria-label="Amallar"><IconDots size={18} /></ActionIcon></Menu.Target>
              <Menu.Dropdown>
                {edits && <Menu.Item leftSection={<IconEdit size={17} />} onClick={() => setOpen('edit')}>Tahrirlash</Menu.Item>}
                {files && <Menu.Item leftSection={<IconArchive size={17} />} onClick={() => setOpen('away')}>Arxivga solish</Menu.Item>}
              </Menu.Dropdown>
            </Menu>}
            {files && s.archived && <Button variant="default" leftSection={<IconArrowBackUp size={18} />} loading={save.busy} onClick={() => save.run(() => archiveStudent(s.id, { archived: false }), `${s.name} qaytarildi`)}>Arxivdan qaytarish</Button>}
            {edits && <Button leftSection={<IconPlus size={18} />} onClick={() => setOpen('join')}>Guruhga qo'shish</Button>}
          </Head>
          <Fail text={save.error} />
          <Grid gap="md">
            <Grid.Col span={{ base: 12, md: 7, lg: 8 }}><Stack>
              {!s.enrolls.length && <Card><Empty>Hali guruhga qo'shilmagan</Empty></Card>}
              {s.enrolls.map((e) => { const g = of(e.group_id); if (!g) return null; return (
                <Card key={e.id}>
                  <Row justify="space-between">
                    <Row gap={8}><Text component={Link} to={`/guruhlar/${g.id}`} fw={600}><GroupTag g={g} /></Text>{e.to ? <Badge variant="light" color="gray" tt="none">{dayText(e.to)} ketgan</Badge> : e.trial && <Badge variant="light" color="violet" tt="none">Sinov</Badge>}<Frozen p={e.pause} /></Row>
                    <Row gap="sm">
                    {edits && <>
                      {!e.to && e.trial && <Button size="xs" disabled={save.busy} onClick={() => save.run(() => acceptTrial(e.id), `${s.name} o'qishga qabul qilindi`)}>O'qishga qabul qilish</Button>}
                      {!me.teacher && !e.to && <Button size="xs" variant="default" disabled={save.busy} onClick={() => save.run(() => leaveGroup(e.id, { left: true }), `${g.name} guruhidan chiqarildi`)}>Guruhdan chiqarish</Button>}
                      {!me.teacher && e.to === today() && !g.archived && !openIn(s).some((x) => x.group_id === g.id) && <Button size="xs" variant="default" disabled={save.busy} onClick={() => save.run(() => leaveGroup(e.id, { left: false }), `${g.name} guruhiga qaytdi`)}>Qaytarish</Button>}
                    </>}
                    <EnrollMore s={s} e={e} g={g} /></Row>
                  </Row>
                  <Text size="sm" c="dimmed" mt={6}>{g.teacher}. {dayText(e.from)}dan{e.to ? ` ${dayText(e.to)}gacha` : ''}</Text>
                  {can('tolovlar') && !e.to && <StudentDiscounts s={s} group={g.id} trial={e.trial} />}
                </Card>); })}
              {can('tolovlar') && s.enrolls.length > 0 && <StudentMoney who={s} />}
              {can('davomat') && s.enrolls.length > 0 && <Marks id={s.id} />}
            </Stack></Grid.Col>
            <Grid.Col span={{ base: 12, md: 5, lg: 4 }}><Stack>
              <Card icon={IconPhone} title="Aloqa"><Stack gap="md">
                {phones ? <>{contact("O'quvchi", s.phone, s.bot)}{contact(s.parent_name || 'Ota-onasi', s.parent_phone, s.parent_bot)}{s.relatives.map((r) => <div key={r.id}>{contact(r.name, r.phone, r.bot, edits ? () => save.run(() => removeRelative(r.id), `${r.name} olib tashlandi`) : undefined)}</div>)}</> : <><Text size="sm">{s.parent_name ? `Ota-onasi: ${s.parent_name}` : 'Ota-onasi kiritilmagan'}</Text><Text size="sm" c="dimmed">Raqamlarni ko'rishga ruxsat yo'q</Text></>}
                {edits && phones && <Button variant="default" leftSection={<IconUserPlus size={17} />} onClick={() => setOpen('kin')}>Yaqinini qo'shish</Button>}
                {can('xabarlar') && !s.archived && (s.bot || s.parent_bot || s.relatives.some((r) => r.bot)) && <Button variant="default" leftSection={<IconMessage2 size={17} />} onClick={() => setOpen('letter')}>Xabar yuborish</Button>}
                {edits && phones && !me.teacher && <Button variant="default" leftSection={<IconKey size={17} />} onClick={() => setOpen('cabinet')}>Kabinetga kirish</Button>}
              </Stack></Card>
              <Card icon={IconNote} title="Izohlar"><Stack gap="sm">
                {!s.notes.length && <Text size="sm" c="dimmed">Izoh yo'q</Text>}
                {s.notes.map((n) => <div key={n.id}><Text size="sm" style={{ overflowWrap: 'anywhere', whiteSpace: 'pre-line' }}>{n.text}</Text><Text size="xs" c="dimmed">{n.who}, {when(n.at)}</Text></div>)}
                {edits && <><Textarea placeholder="Izoh yozing" aria-label="Izoh" autosize minRows={2} maxLength={1000} value={note} onChange={(e) => setNote(e.currentTarget.value)} /><Button variant="default" disabled={!note.trim()} loading={save.busy} onClick={() => save.run(() => addNote(s.id, { text: note }), undefined, () => setNote(''))}>Izoh qo'shish</Button></>}
              </Stack></Card>
            </Stack></Grid.Col>
          </Grid>
          {open === 'edit' && <StudentEdit s={s} onClose={close} />}
          {open === 'letter' && <LetterSheet to={{ scope: 'oquvchilar', ids: [s.id], name: s.name }} onClose={close} />}
          {open === 'join' && <Join s={s} onClose={close} />}
          {open === 'kin' && <RelativeSheet s={s} onClose={close} />}
          {open === 'cabinet' && <CabinetSheet s={s} onClose={close} />}
          {open === 'away' && <Ask name={s.name} text="Guruhlaridan bugundan chiqadi, tarixi saqlanadi. Xohlagan payt arxivdan qaytarasiz." run={() => archiveStudent(s.id, { archived: true })} onClose={close} onDone={() => go('/oquvchilar')} />}
        </>
      );
    }}</Load>
  );
}
