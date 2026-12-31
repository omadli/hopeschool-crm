import { ActionIcon, Box, Button, Checkbox, Group as Row, Menu, NumberInput, Select, SimpleGrid, Stack, Switch, Tabs, Text, Textarea, TextInput } from '@mantine/core';
import { IconArchive, IconArrowDown, IconArrowUp, IconBook, IconBuilding, IconConfetti, IconEdit, IconArrowsSort, IconList, IconLock, IconMapPin, IconPlus, IconX } from '@tabler/icons-react';
import { useState } from 'react';
import { archiveBranch, archiveCourse, archiveHoliday, archiveItem, type BranchRow, type Center, type CourseRow, createBranch, createCourse, createHoliday, createItem, type ItemRow, List, orderItems, type RoomRow, saveCenter, updateBranch, updateCourse, updateItem, useBranches, useCenter, useCourses, useHolidays, useLists } from '../api.gen';
import { dayText, monthText, nearDay, num, officialDays, today, useSave } from '../lib';
import { Day } from '../study';
import { PALETTES } from '../theme';
import { Card, Empty, Fail, Form, Head, IconBtn, Line, Load, Phone, Sheet, usePhone, useQuery } from '../ui';

function CenterForm({ center }: { center: Center }) {
  const save = useSave(); const [c, setC] = useState(center);
  const text = (k: keyof Center) => ({ value: c[k] ?? '', onChange: (e: { currentTarget: { value: string } }) => setC({ ...c, [k]: e.currentTarget.value }) });
  return (
    <Card title="Markaz haqida" hint="Bot, sayt va xabarlarda shu ma'lumot ko'rinadi">
      <Form save={save} submit={() => save.run(() => saveCenter(c), 'Saqlandi')}>
        <SimpleGrid cols={{ base: 1, sm: 2 }}>
          <TextInput label="Nomi" withAsterisk {...text('name')} />
          <TextInput label="Ish vaqti" placeholder="Dushanba–yakshanba, 09:00–20:00" {...text('hours')} />
          <Phone label="Telefon" value={c.phone ?? ''} onChange={(phone) => setC({ ...c, phone })} />
          <Phone label="Ikkinchi telefon" value={c.phone2 ?? ''} onChange={(phone2) => setC({ ...c, phone2 })} />
          <TextInput label="Telegram kanal" placeholder="https://t.me/kanal" {...text('channel')} />
          <TextInput label="Telegram guruh" placeholder="https://t.me/guruh" {...text('group')} />
          <TextInput label="Sayt" description="Forma havolalari ham shu manzil bilan beriladi" placeholder="https://sayt.uz" {...text('site')} />
          <NumberInput label="Sinov darslari soni" description="Shuncha darsga kelgach, qabul qilish eslatiladi" min={1} max={30} allowDecimal={false} allowNegative={false} value={c.trial_lessons} onChange={(n) => setC({ ...c, trial_lessons: Number(n) })} />
          <div>
            <Text size="sm" fw={500} mb={6}>Asosiy rang</Text>
            <Row gap={8} role="group" aria-label="Asosiy rang">{Object.entries(PALETTES).map(([k, p]) => <button key={k} type="button" className="chip" aria-pressed={c.color === k} onClick={() => setC({ ...c, color: k })}><Box w={14} h={14} bg={p.colors[5]} style={{ borderRadius: 5, boxShadow: '0 0 0 1.5px #fff' }} />{p.name}</button>)}</Row>
          </div>
        </SimpleGrid>
      </Form>
    </Card>
  );
}

function BranchForm({ b, onClose }: { b?: BranchRow; onClose: () => void }) {
  const save = useSave(); const [v, setV] = useState({ name: b?.name ?? '', address: b?.address ?? '', map_url: b?.map_url ?? '', rooms: b?.rooms ?? [] as RoomRow[] });
  const text = (k: 'name' | 'address' | 'map_url') => ({ value: v[k], onChange: (e: { currentTarget: { value: string } }) => setV({ ...v, [k]: e.currentTarget.value }) });
  const form = { ...v, rooms: v.rooms.filter((r) => r.id || r.name.trim()) };
  const submit = () => (v.name.trim() ? save.run(() => (b ? updateBranch(b.id, form) : createBranch(form)), 'Saqlandi', onClose) : save.setError('Filial nomini yozing'));
  return (
    <Form save={save} submit={submit}>
      <TextInput label="Nomi" placeholder="Romitan markaz" data-autofocus withAsterisk {...text('name')} />
      <TextInput label="Manzili" placeholder="Ko'cha va mo'ljal" {...text('address')} />
      <TextInput label="Xaritadagi joyi" placeholder="https://maps.google.com/…" {...text('map_url')} />
      <div>
        <Text size="sm" fw={500} mb={6}>Xonalar</Text>
        <Stack gap={8}>
          {v.rooms.map((r, i) => <Row key={i} gap={6} wrap="nowrap"><TextInput flex={1} aria-label={`${i + 1}-xona nomi`} placeholder={`${i + 1}-xona`} value={r.name} onChange={(e) => { const name = e.currentTarget.value; setV({ ...v, rooms: v.rooms.map((x, j) => (j === i ? { ...x, name } : x)) }); }} /><IconBtn label={`${r.name || `${i + 1}-xona`}: olib tashlash`} icon={IconX} onClick={() => setV({ ...v, rooms: v.rooms.filter((_, j) => j !== i) })} /></Row>)}
          <Button size="xs" variant="default" style={{ alignSelf: 'flex-start' }} leftSection={<IconPlus size={15} />} onClick={() => setV({ ...v, rooms: [...v.rooms, { id: null, name: '' }] })}>Xona qo'shish</Button>
        </Stack>
      </div>
    </Form>
  );
}
function Branches() {
  const list = useBranches(); const save = useSave(); const [edit, setEdit] = useState<BranchRow | 'new'>();
  return (
    <Card title="Filiallar" hint="Xodim, guruh va pul filialga bog'lanadi" right={<Button size="xs" leftSection={<IconPlus size={16} />} onClick={() => setEdit('new')}>Qo'shish</Button>}>
      <Fail text={save.error} />
      <Load of={list}>{(all) => {
        const live = all.filter((b) => !b.archived);
        return live.length ? <div className="rows">{live.map((b) => <Line key={b.id} left={<IconMapPin size={22} stroke={1.6} />} title={b.name} sub={<>{b.address || 'Manzili yozilmagan'}<br />{b.rooms.length ? b.rooms.map((r) => r.name).join(', ') : "Xona qo'shilmagan"}</>} right={<Row gap={6} wrap="nowrap"><IconBtn label={`${b.name}: tahrirlash`} icon={IconEdit} onClick={() => setEdit(b)} /><IconBtn label={`${b.name}: arxivga solish`} icon={IconArchive} disabled={save.busy} onClick={() => save.run(() => archiveBranch(b.id, { archived: true }), `${b.name} arxivga solindi`)} /></Row>} />)}</div> : <Empty>Hali filial yo'q</Empty>;
      }}</Load>
      {edit && <Sheet opened onClose={() => setEdit(undefined)} title={edit === 'new' ? "Filial qo'shish" : edit.name}><BranchForm b={edit === 'new' ? undefined : edit} onClose={() => setEdit(undefined)} /></Sheet>}
    </Card>
  );
}

const LISTS: Record<List, { label: string; hint: string; colored?: true; long?: true; unit?: [string, string] }> = {
  stages: { label: 'Lid bosqichlari', hint: 'Ariza qaysi bosqichlardan o\'tadi', colored: true, unit: ['Necha kun turishi mumkin', ' kun'] },
  sources: { label: 'Lid manbalari', hint: 'Lid qayerdan kelgan', colored: true },
  tags: { label: 'Teglar', hint: 'Lidga qo\'yiladigan belgilar', colored: true },
  calls: { label: "Qo'ng'iroq natijalari", hint: "Qo'ng'iroqdan keyin tanlanadi", colored: true },
  rejects: { label: 'Rad etish sabablari', hint: 'Nega o\'quvchi bo\'lmadi' },
  methods: { label: "To'lov turlari", hint: 'Pul qanday keldi', colored: true },
  costs: { label: 'Xarajat turlari', hint: 'Pul nimaga ketdi', colored: true },
  discounts: { label: 'Chegirma turlari', hint: 'Kimga va necha foiz', colored: true, unit: ['Chegirma', ' %'] },
  pauses: { label: 'Muzlatish sabablari', hint: 'Nega vaqtincha kelmaydi' },
  replies: { label: 'Lidga tayyor javoblar', hint: '{ism} va {markaz} o\'rniga haqiqiysi qo\'yiladi', long: true },
  messages: { label: 'Tayyor xabarlar', hint: "Ota-ona va o'quvchiga. {ism} o'rniga o'quvchi ismi qo'yiladi", long: true },
};
const COLORS = ['brand', 'cyan', 'teal', 'green', 'yellow', 'orange', 'red', 'pink', 'violet', 'gray'];
const Swatch = ({ color, size = 14 }: { color: string; size?: number }) => <Box w={size} h={size} bg={`${color}.5`} style={{ borderRadius: 5, flex: 'none' }} />;

function ItemForm({ list, item, onClose }: { list: List; item?: ItemRow; onClose: () => void }) {
  const save = useSave(); const about = LISTS[list];
  const [name, setName] = useState(item?.name ?? ''); const [color, setColor] = useState(item?.color ?? (about.colored ? 'brand' : null)); const [value, setValue] = useState<number | string>(item?.value ?? '');
  const form = { list, name, color, value: value === '' ? null : Number(value) };
  const submit = () => (name.trim() ? save.run(() => (item ? updateItem(item.id, form) : createItem(form)), 'Saqlandi', onClose) : save.setError(about.long ? 'Matnini yozing' : 'Nomini yozing'));
  const Input = about.long ? Textarea : TextInput;
  return (
    <Form save={save} submit={submit}>
      <Input label={about.long ? 'Matni' : 'Nomi'} data-autofocus withAsterisk {...(about.long ? { autosize: true, minRows: 3 } : {})} value={name} onChange={(e: { currentTarget: { value: string } }) => setName(e.currentTarget.value)} />
      {about.unit && <NumberInput label={about.unit[0]} suffix={about.unit[1]} allowDecimal={false} min={1} max={list === 'discounts' ? 100 : 365} value={value} onChange={setValue} />}
      {about.colored && <div><Text size="sm" fw={500} mb={6}>Rangi</Text><Row gap={8}>{COLORS.map((c) => <button key={c} type="button" className="pickcolor" aria-label={c} aria-pressed={c === color} onClick={() => setColor(c)}><Swatch color={c} size={24} /></button>)}</Row></div>}
    </Form>
  );
}
function Lists() {
  const all = useLists(); const q = useQuery(); const save = useSave(); const [edit, setEdit] = useState<ItemRow | 'new'>();
  const picked = q.get('qaysi') as List; const key = LISTS[picked] ? picked : 'stages'; const about = LISTS[key];
  return (
    <Card title="Ro'yxatlar" hint={about.hint} right={<Button size="xs" leftSection={<IconPlus size={16} />} onClick={() => setEdit('new')}>Qo'shish</Button>}>
      <Stack gap="sm">
        <Select aria-label="Qaysi ro'yxat" maw={{ sm: 340 }} allowDeselect={false} data={Object.entries(LISTS).map(([value, x]) => ({ value, label: x.label }))} value={key} onChange={(v) => { save.setError(''); q.put({ qaysi: v }); }} />
        <Fail text={save.error} />
        <Load of={all}>{(rows) => {
          const live = rows.filter((x) => x.list === key && !x.archived);
          const move = (i: number, n: number) => { const ids = live.map((x) => x.id); [ids[i], ids[i + n]] = [ids[i + n], ids[i]]; save.run(() => orderItems({ list: key, ids })); };
          if (!live.length) return <Empty>Ro'yxat bo'sh</Empty>;
          return <div>{live.map((x, i) => (
            <Line key={x.id} left={x.color ? <Swatch color={x.color} /> : undefined} title={x.name} sub={x.value && about.unit ? `${about.unit[0]}: ${x.value}${about.unit[1]}` : undefined}
              right={<Row gap={6} wrap="nowrap">
                <IconBtn label={`${x.name}: tahrirlash`} icon={IconEdit} onClick={() => setEdit(x)} />
                {x.key
                  ? <ActionIcon component="span" variant="transparent" color="gray" size={38} role="img" aria-label={`${x.name}: tizimga kerak`} title="Tizimga kerak: nomi va rangi o'zgaradi, lekin arxivlanmaydi"><IconLock size={17} /></ActionIcon>
                  : <IconBtn label={`${x.name}: arxivga solish`} icon={IconArchive} disabled={save.busy} onClick={() => save.run(() => archiveItem(x.id, { archived: true }), 'Arxivga solindi')} />}
                <Menu position="bottom-end"><Menu.Target><ActionIcon variant="default" size={38} aria-label={`${x.name}: joyini almashtirish`} title="Joyini almashtirish" disabled={live.length < 2 || save.busy}><IconArrowsSort size={18} /></ActionIcon></Menu.Target>
                  <Menu.Dropdown><Menu.Item leftSection={<IconArrowUp size={16} />} disabled={!i} onClick={() => move(i, -1)}>Tepaga</Menu.Item><Menu.Item leftSection={<IconArrowDown size={16} />} disabled={i === live.length - 1} onClick={() => move(i, 1)}>Pastga</Menu.Item></Menu.Dropdown></Menu>
              </Row>} />
          ))}</div>;
        }}</Load>
      </Stack>
      {edit && <Sheet opened onClose={() => setEdit(undefined)} title={edit === 'new' ? `${about.label}: yangi` : about.label}><ItemForm list={key} item={edit === 'new' ? undefined : edit} onClose={() => setEdit(undefined)} /></Sheet>}
    </Card>
  );
}

function CourseForm({ c, onClose }: { c?: CourseRow; onClose: () => void }) {
  const save = useSave(); const [v, setV] = useState({ name: c?.name ?? '', note: c?.note ?? '', on_site: c?.on_site ?? true }); const [price, setPrice] = useState<number | string>(c?.price ?? '');
  const form = { ...v, price: price === '' ? null : Number(price) };
  return (
    <Form save={save} submit={() => (v.name.trim() ? save.run(() => (c ? updateCourse(c.id, form) : createCourse(form)), 'Saqlandi', onClose) : save.setError('Kurs nomini yozing'))}>
      <TextInput label="Nomi" placeholder="Ingliz tili" data-autofocus withAsterisk value={v.name} onChange={(e) => setV({ ...v, name: e.currentTarget.value })} />
      <NumberInput label="Oylik narxi" description="Yangi guruh ochilganda shu narx o'zi chiqadi" placeholder="300 000" min={0} step={10_000} allowDecimal={false} thousandSeparator=" " suffix=" so'm" value={price} onChange={setPrice} />
      <Textarea label="Izoh" placeholder="Kimlar uchun, necha oy" autosize minRows={2} maxLength={500} value={v.note} onChange={(e) => setV({ ...v, note: e.currentTarget.value })} />
      <Switch label="hopeschool.uz saytida ko'rinsin" description="Nomi va narxi saytga bir necha daqiqada chiqadi. Izoh chiqmaydi" checked={v.on_site} onChange={(e) => setV({ ...v, on_site: e.currentTarget.checked })} />
    </Form>
  );
}
function Courses() {
  const list = useCourses(); const save = useSave(); const [edit, setEdit] = useState<CourseRow | 'new'>();
  return (
    <Card title="Kurslar" hint="Markazda o'qitiladigan fanlar" right={<Button size="xs" leftSection={<IconPlus size={16} />} onClick={() => setEdit('new')}>Qo'shish</Button>}>
      <Fail text={save.error} />
      <Load of={list}>{(all) => { const live = all.filter((c) => !c.archived); return live.length ? <div className="rows">{live.map((c) => <Line key={c.id} title={c.name} sub={<>{c.price != null ? `${num(c.price)} so'm oyiga` : 'Narxi yozilmagan'}{!c.on_site && ', saytda yo\'q'}{c.note && <><br />{c.note}</>}</>} right={<Row gap={6} wrap="nowrap"><IconBtn label={`${c.name}: tahrirlash`} icon={IconEdit} onClick={() => setEdit(c)} /><IconBtn label={`${c.name}: arxivga solish`} icon={IconArchive} disabled={save.busy} onClick={() => save.run(() => archiveCourse(c.id, { archived: true }), `${c.name} arxivga solindi`)} /></Row>} />)}</div> : <Empty>Hali kurs yo'q</Empty>; }}</Load>
      {edit && <Sheet opened onClose={() => setEdit(undefined)} title={edit === 'new' ? "Kurs qo'shish" : edit.name}><CourseForm c={edit === 'new' ? undefined : edit} onClose={() => setEdit(undefined)} /></Sheet>}
    </Card>
  );
}

function HolidayForm({ onClose }: { onClose: () => void }) {
  const save = useSave(); const [name, setName] = useState(''); const [from, setFrom] = useState(''); const [to, setTo] = useState('');
  const submit = () => (!name.trim() ? save.setError('Bayram nomini yozing') : !from ? save.setError('Kunni tanlang') : save.run(() => createHoliday({ name, from, to: to || from }), 'Saqlandi', onClose));
  return (
    <Form save={save} submit={submit}>
      <TextInput label="Nomi" placeholder="Navro'z" data-autofocus withAsterisk value={name} onChange={(e) => setName(e.currentTarget.value)} />
      <Row grow align="flex-start"><Day label="Qaysi kundan" min={today()} value={from} onChange={setFrom} /><Day label="Qaysi kungacha" min={from || today()} value={to || from} onChange={setTo} /></Row>
    </Form>
  );
}
function OfficialForm({ days, onClose }: { days: ReturnType<typeof officialDays>; onClose: () => void }) {
  const save = useSave(); const [off, setOff] = useState<string[]>([]); const own = days.filter((x) => !off.includes(x.day));
  const submit = () => (own.length ? save.run(async () => { for (const { name, day } of own) await createHoliday({ name, from: day, to: day }); }, `${own.length} ta bayram qo'shildi`, onClose) : save.setError('Kamida bittasini belgilang'));
  return (
    <Form save={save} submit={submit} label="Qo'shish">
      <Stack gap="sm">{days.map((x) => <Checkbox key={x.day} size="md" label={x.name} description={nearDay(x.day)} checked={!off.includes(x.day)} onChange={() => setOff(off.includes(x.day) ? off.filter((d) => d !== x.day) : [...off, x.day])} />)}</Stack>
      <Text size="sm" c="dimmed">Dars bo'ladigan kunni belgidan chiqaring. Ro'za va Qurbon hayiti kuni e'lon qilingach, alohida qo'shiladi.</Text>
    </Form>
  );
}
function Holidays() {
  const list = useHolidays(); const save = useSave(); const [adding, setAdding] = useState<'bitta' | 'rasmiy'>();
  const official = list.data ? officialDays(list.data.filter((h) => !h.archived)) : [];
  return (
    <Card title="Bayram kunlari" hint="Shu kunlari dars bo'lmaydi" right={<Button size="xs" leftSection={<IconPlus size={16} />} onClick={() => setAdding('bitta')}>Qo'shish</Button>}>
      <Fail text={save.error} />
      <Load of={list}>{(all) => { const next = all.filter((h) => !h.archived && h.to >= today()); return next.length ? <div className="rows">{next.map((h) => <Line key={h.id} left={<div className="date"><b>{Number(h.from.slice(8))}</b>{monthText(h.from.slice(0, 7)).slice(0, 3).toLowerCase()}</div>} title={h.name} sub={h.to > h.from ? `${dayText(h.from)} – ${dayText(h.to)}` : nearDay(h.from)} right={<IconBtn label={`${h.name}: arxivga solish`} icon={IconArchive} disabled={save.busy} onClick={() => save.run(() => archiveHoliday(h.id, { archived: true }), `${h.name} arxivga solindi`)} />} />)}</div> : <Empty>Bayram kiritilmagan</Empty>; }}</Load>
      {official.length > 0 && <Button mt="md" variant="default" leftSection={<IconConfetti size={18} />} onClick={() => setAdding('rasmiy')}>Rasmiy bayramlarni qo'shish</Button>}
      {adding === 'bitta' && <Sheet opened onClose={() => setAdding(undefined)} title="Bayram qo'shish"><HolidayForm onClose={() => setAdding(undefined)} /></Sheet>}
      {adding === 'rasmiy' && <Sheet opened onClose={() => setAdding(undefined)} title="Rasmiy bayramlar"><OfficialForm days={official} onClose={() => setAdding(undefined)} /></Sheet>}
    </Card>
  );
}

const TABS = [['markaz', 'Markaz', IconBuilding], ['filial', 'Filiallar', IconMapPin], ['kurs', 'Kurslar', IconBook], ['bayram', 'Bayramlar', IconConfetti], ['royxat', "Ro'yxatlar", IconList]] as const;
export default function Settings() {
  const center = useCenter(); const q = useQuery(); const phone = usePhone(); const tab = TABS.find(([k]) => k === q.get('bolim'))?.[0] ?? 'markaz';
  const go = (v: string | null) => q.put({ bolim: v === 'markaz' ? null : v, qaysi: null });
  return (
    <>
      <Head title="Markaz sozlamalari" hint="Markaz, filiallar, kurslar va ro'yxatlar shu yerda o'zgartiriladi" />
      <Tabs value={tab} onChange={go} keepMounted={false}>
        {phone ? <Select mb="md" size="md" aria-label="Bo'lim" allowDeselect={false} data={TABS.map(([value, label]) => ({ value, label }))} value={tab} onChange={go} />
          : <Tabs.List mb="md">{TABS.map(([k, label, I]) => <Tabs.Tab key={k} value={k} leftSection={<I size={17} />}>{label}</Tabs.Tab>)}</Tabs.List>}
        <Tabs.Panel value="markaz"><Load of={center}>{(c) => <CenterForm center={c} />}</Load></Tabs.Panel>
        <Tabs.Panel value="filial"><Branches /></Tabs.Panel>
        <Tabs.Panel value="kurs"><Courses /></Tabs.Panel>
        <Tabs.Panel value="bayram"><Holidays /></Tabs.Panel>
        <Tabs.Panel value="royxat"><Lists /></Tabs.Panel>
      </Tabs>
    </>
  );
}
export { LISTS };
