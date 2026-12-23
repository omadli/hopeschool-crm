import { ActionIcon, Box, Button, Group as Row, Menu, NumberInput, Select, SimpleGrid, Stack, Tabs, Text, Textarea, TextInput } from '@mantine/core';
import { IconArchive, IconArrowDown, IconArrowUp, IconBuilding, IconEdit, IconArrowsSort, IconList, IconLock, IconMapPin, IconPlus } from '@tabler/icons-react';
import { useState } from 'react';
import { archiveBranch, archiveItem, type BranchRow, type Center, createBranch, createItem, type ItemRow, List, orderItems, saveCenter, updateBranch, updateItem, useBranches, useCenter, useLists } from '../api.gen';
import { useSave } from '../lib';
import { PALETTES } from '../theme';
import { Card, Empty, Fail, Form, Head, IconBtn, Line, Load, Phone, Sheet, useQuery } from '../ui';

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
          <TextInput label="Sayt" placeholder="https://sayt.uz" {...text('site')} />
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
  const save = useSave(); const [v, setV] = useState({ name: b?.name ?? '', address: b?.address ?? '', map_url: b?.map_url ?? '' });
  const text = (k: keyof typeof v) => ({ value: v[k], onChange: (e: { currentTarget: { value: string } }) => setV({ ...v, [k]: e.currentTarget.value }) });
  const submit = () => (v.name.trim() ? save.run(() => (b ? updateBranch(b.id, v) : createBranch(v)), 'Saqlandi', onClose) : save.setError('Filial nomini yozing'));
  return (
    <Form save={save} submit={submit}>
      <TextInput label="Nomi" placeholder="Romitan markaz" data-autofocus withAsterisk {...text('name')} />
      <TextInput label="Manzili" placeholder="Ko'cha va mo'ljal" {...text('address')} />
      <TextInput label="Xaritadagi joyi" placeholder="https://maps.google.com/…" {...text('map_url')} />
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
        return live.length ? <div className="rows">{live.map((b) => <Line key={b.id} left={<IconMapPin size={22} stroke={1.6} />} title={b.name} sub={b.address || 'Manzili yozilmagan'} right={<Row gap={6} wrap="nowrap"><IconBtn label={`${b.name}: tahrirlash`} icon={IconEdit} onClick={() => setEdit(b)} /><IconBtn label={`${b.name}: arxivga solish`} icon={IconArchive} disabled={save.busy} onClick={() => save.run(() => archiveBranch(b.id, { archived: true }), `${b.name} arxivga solindi`)} /></Row>} />)}</div> : <Empty>Hali filial yo'q</Empty>;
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

export default function Settings() {
  const center = useCenter(); const q = useQuery(); const tab = ['filial', 'royxat'].find((x) => x === q.get('bolim')) ?? 'markaz';
  return (
    <>
      <Head title="Markaz sozlamalari" hint="Hammasini o'zingiz o'zgartirasiz, dasturchi kerak emas" />
      <Tabs value={tab} onChange={(v) => q.put({ bolim: v === 'markaz' ? null : v, qaysi: null })} keepMounted={false}>
        <Tabs.List mb="md"><Tabs.Tab value="markaz" leftSection={<IconBuilding size={17} />}>Markaz</Tabs.Tab><Tabs.Tab value="filial" leftSection={<IconMapPin size={17} />}>Filiallar</Tabs.Tab><Tabs.Tab value="royxat" leftSection={<IconList size={17} />}>Ro'yxatlar</Tabs.Tab></Tabs.List>
        <Tabs.Panel value="markaz"><Load of={center}>{(c) => <CenterForm center={c} />}</Load></Tabs.Panel>
        <Tabs.Panel value="filial"><Branches /></Tabs.Panel>
        <Tabs.Panel value="royxat"><Lists /></Tabs.Panel>
      </Tabs>
    </>
  );
}
export { LISTS };
