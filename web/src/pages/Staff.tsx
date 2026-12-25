// Xodimlar va rollar. Faqat rahbar ochadi: hech kim o'ziga huquq qo'sha olmaydi.
import { Badge, Button, CopyButton, Group as Row, SegmentedControl, Select, SimpleGrid, Stack, Switch, Tabs, Text, TextInput } from '@mantine/core';
import { IconArchive, IconCopy, IconEdit, IconKey, IconLock, IconPlus, IconShieldCheck, IconUsers } from '@tabler/icons-react';
import { useState } from 'react';
import { archiveRole, archiveStaff, createRole, createStaff, type RoleRow, type StaffRow, updateRole, updateStaff, useBranches, usePeople, useRoles } from '../api.gen';
import { AREAS, type Area, areas, newPassword, phoneText, useMine, useSave } from '../lib';
import { Ask, Card, Face, Form, Head, IconBtn, Line, Load, Phone, Sheet, useQuery } from '../ui';

function StaffForm({ s, roles, onClose }: { s?: StaffRow; roles: RoleRow[]; onClose: () => void }) {
  const save = useSave(); const { me } = useMine(); const branches = (useBranches().data ?? []).filter((b) => !b.archived);
  const [v, setV] = useState({ name: s?.name ?? '', phone: s?.phone ?? '', role: s ? String(s.role_id) : null, branch: s?.branch_id ? String(s.branch_id) : null, shares: s?.shares ?? false });
  const [password, setPassword] = useState(s ? '' : newPassword);
  const boss = roles.find((r) => String(r.id) === v.role)?.key === 'owner'; const teacher = roles.find((r) => String(r.id) === v.role)?.key === 'teacher';
  function submit() {
    if (!v.name.trim()) return save.setError('Ismini yozing');
    if (v.phone.length < 9) return save.setError("Raqamni to'liq yozing");
    if (!v.role) return save.setError('Rolini tanlang');
    const form = { name: v.name, phone: v.phone, role_id: Number(v.role), branch_id: boss || !v.branch ? null : Number(v.branch), password: password || null, shares: teacher && v.shares };
    save.run(() => (s ? updateStaff(s.id, form) : createStaff(form)), s ? 'Saqlandi' : `${v.name.trim()} qo'shildi`, onClose);
  }
  return (
    <Form save={save} submit={submit}>
      <TextInput label="Ismi va familiyasi" placeholder="Kamola Nazarova" data-autofocus withAsterisk value={v.name} onChange={(e) => setV({ ...v, name: e.currentTarget.value })} />
      <Phone label="Telefon raqami" withAsterisk value={v.phone} onChange={(phone) => setV({ ...v, phone })} />
      <Select label="Roli" description="Nimani ko'rishi va o'zgartirishi shunga bog'liq" placeholder="Tanlang" withAsterisk allowDeselect={false} data={roles.filter((r) => !r.archived).map((r) => ({ value: String(r.id), label: r.name }))} value={v.role} onChange={(role) => setV({ ...v, role })} />
      {!boss && branches.length > 0 && <Select label="Filiali" description="Tanlansa, boshqa filialni umuman ko'rmaydi" placeholder="Hamma filial" clearable data={branches.map((b) => ({ value: String(b.id), label: b.name }))} value={v.branch} onChange={(branch) => setV({ ...v, branch })} />}
      {teacher && <Switch label="Lavhalarni ota-onalarga o'zi yuboradi" description="O'chiq bo'lsa, faqat saqlaydi. Administrator ko'rib chiqib yuboradi" checked={v.shares} onChange={(e) => setV({ ...v, shares: e.currentTarget.checked })} />}
      {password ? (
        <div className="note">
          <Text size="sm">Vaqtinchalik parol. Xodimga ayting, birinchi kirganda o'zi almashtiradi:</Text>
          <Row justify="space-between" mt={6}>
            <Text fw={700} size="lg" ff="monospace">{password}</Text>
            <CopyButton value={password}>{({ copied, copy }) => <Button size="xs" variant="default" leftSection={<IconCopy size={15} />} onClick={copy}>{copied ? 'Nusxalandi' : 'Nusxa olish'}</Button>}</CopyButton>
          </Row>
          {s && <Text size="xs" mt={6}>Saqlansa, eski paroli ishlamaydi va hamma qurilmasidan chiqadi.</Text>}
        </div>
      ) : s?.id !== me.id && <Button variant="default" leftSection={<IconKey size={17} />} onClick={() => setPassword(newPassword())}>Yangi parol berish</Button>}
    </Form>
  );
}

const LEVELS = [{ value: '0', label: "Yo'q" }, { value: '1', label: "Ko'radi" }, { value: '2', label: "O'zgartiradi" }];
function RoleForm({ r, copy, onClose }: { r?: RoleRow; copy?: RoleRow; onClose: () => void }) {
  const save = useSave(); const teacher = r?.key === 'teacher';
  const [name, setName] = useState(r?.name ?? ''); const [note, setNote] = useState(r?.note ?? ''); const [can, setCan] = useState((r ?? copy)?.can ?? {});
  const list = areas.filter(([, a]) => !teacher || a.teacher);
  function submit() {
    if (!name.trim()) return save.setError('Nomini yozing');
    save.run(() => (r ? updateRole(r.id, { name, note, can }) : createRole({ name, note, can })), 'Saqlandi, darrov kuchga kirdi', onClose);
  }
  const row = ([key, a]: [Area, (typeof AREAS)[Area]]) => (
    <div key={key} className="perm">
      <div style={{ flex: 1, minWidth: 170 }}><Text size="sm" fw={600}>{a.label}</Text><Text size="xs" c="dimmed">{a.hint}{key === 'xabarlar' && !teacher && '. Darsdan lavhalarni ham yuboradi'}</Text></div>
      {a.three
        ? <SegmentedControl size="xs" aria-label={a.label} data={LEVELS} value={String(can[key] ?? 0)} onChange={(v) => setCan({ ...can, [key]: Number(v) })} />
        : <Switch size="md" aria-label={a.label} checked={!!can[key]} onChange={(e) => setCan({ ...can, [key]: e.currentTarget.checked ? 2 : 0 })} />}
    </div>
  );
  return (
    <Form save={save} submit={submit}>
      <SimpleGrid cols={{ base: 1, sm: 2 }}>
        <TextInput label="Rol nomi" placeholder="Masalan: Katta administrator" withAsterisk value={name} onChange={(e) => setName(e.currentTarget.value)} />
        <TextInput label="Izoh" placeholder="Nima ish qiladi" value={note} onChange={(e) => setNote(e.currentTarget.value)} />
      </SimpleGrid>
      <div><Text fw={700}>Bo'limlar</Text>{list.filter(([, a]) => !a.extra).map(row)}</div>
      <div><Text fw={700}>Alohida huquqlar</Text>{list.filter(([, a]) => a.extra).map(row)}</div>
      {teacher && <Text size="sm">O'qituvchi faqat o'z guruhlarini ko'radi. To'lov va qarzni hech qachon ko'rmaydi. Lavhalarni ota-onalarga yuborish har bir o'qituvchining o'ziga alohida yoqiladi: Xodimlar, tahrirlash.</Text>}
    </Form>
  );
}

function Rights({ r }: { r: RoleRow }) {
  if (r.key === 'owner') return <Text size="sm">Hamma bo'lim va huquqlar ochiq. Bu rol o'zgarmaydi, aks holda tizimga kirib bo'lmay qolishi mumkin.</Text>;
  const on = areas.filter(([k]) => r.can[k]);
  if (!on.length) return <Text size="sm">Hech narsaga ruxsat berilmagan</Text>;
  return <Row gap={6}>{on.map(([k, a]) => { const sees = a.three && r.can[k] === 1; return <Badge key={k} variant="light" tt="none" color={sees ? 'gray' : 'green'}>{a.short ?? a.label}{sees && ": ko'radi"}</Badge>; })}</Row>;
}

type Away = { name: string; text: string; run: () => Promise<unknown> };
export default function Staff() {
  const { me } = useMine(); const people = usePeople(); const roles = useRoles(); const branches = useBranches().data ?? []; const q = useQuery();
  const tab = q.get('tab') === 'rol' ? 'rol' : 'xodim';
  const [edit, setEdit] = useState<StaffRow | 'new'>(); const [role, setRole] = useState<{ r?: RoleRow; copy?: RoleRow }>(); const [away, setAway] = useState<Away>();
  const all = people.data && roles.data ? { people: people.data.filter((p) => !p.archived), roles: roles.data } : undefined;
  const both = { data: all, error: people.error ?? roles.error, refetch: () => { people.refetch(); roles.refetch(); } };
  return (
    <>
      <Head title="Xodimlar va rollar" hint="Kim tizimga kiradi va nimani ko'radi">
        <Button leftSection={<IconPlus size={18} />} disabled={!all} onClick={() => (tab === 'rol' ? setRole({}) : setEdit('new'))}>{tab === 'rol' ? "Rol qo'shish" : "Xodim qo'shish"}</Button>
      </Head>
      <Tabs value={tab} onChange={(v) => q.put({ tab: v === 'rol' ? v : null })} keepMounted={false}>
        <Tabs.List mb="md"><Tabs.Tab value="xodim" leftSection={<IconUsers size={17} />}>Xodimlar</Tabs.Tab><Tabs.Tab value="rol" leftSection={<IconShieldCheck size={17} />}>Rollar</Tabs.Tab></Tabs.List>
        <Load of={both}>{(d) => tab === 'xodim' ? (
          <Card><div className="rows">{d.people.map((s) => {
            const r = d.roles.find((x) => x.id === s.role_id); const mine = s.id === me.id;
            return <Line key={s.id} left={<Face name={s.name} />} title={<>{s.name}{mine && <Text span size="xs" c="dimmed"> (siz)</Text>}</>}
              sub={<Stack gap={4} mt={3}><Row gap={6}><Badge variant="light" tt="none" color={r?.key === 'owner' ? 'violet' : 'brand'}>{r?.name}</Badge>{s.must_change && <Badge variant="light" tt="none" color="orange">Hali kirmagan</Badge>}</Row><span>{phoneText(s.phone)}, {branches.find((b) => b.id === s.branch_id)?.name.toLowerCase() ?? 'hamma filial'}</span></Stack>}
              right={<Row gap={6} wrap="nowrap"><IconBtn label={`${s.name}: tahrirlash`} icon={IconEdit} onClick={() => setEdit(s)} />{!mine && <IconBtn label={`${s.name}: arxivga solish`} icon={IconArchive} onClick={() => setAway({ name: s.name, text: 'Darrov tizimdan chiqariladi va qayta kira olmaydi. Qilgan ishlari tarixda qoladi, xohlagan payt arxivdan qaytarasiz.', run: () => archiveStaff(s.id, { archived: true }) })} />}</Row>} />;
          })}</div></Card>
        ) : (
          <SimpleGrid cols={{ base: 1, md: 2 }}>{d.roles.filter((r) => !r.archived).map((r) => (
            <Card key={r.id} title={<Row gap={8}>{r.name}{r.key && <IconLock size={16} aria-label="Asosiy rol" />}</Row>} hint={r.note} right={<Badge variant="light" color="gray" tt="none" flex="none">{d.people.filter((p) => p.role_id === r.id).length} kishi</Badge>}>
              <Rights r={r} />
              {r.key !== 'owner' && <Row gap={8} mt="md">
                <Button size="xs" variant="default" leftSection={<IconEdit size={15} />} onClick={() => setRole({ r })}>Ruxsatlar</Button>
                {!r.key && <Button size="xs" variant="default" leftSection={<IconCopy size={15} />} onClick={() => setRole({ copy: r })}>Nusxa olish</Button>}
                {!r.key && <Button size="xs" variant="default" leftSection={<IconArchive size={15} />} onClick={() => setAway({ name: r.name, text: "Bu rolni endi hech kimga berib bo'lmaydi. Arxivdan qaytarsa bo'ladi.", run: () => archiveRole(r.id, { archived: true }) })}>Arxivga</Button>}
              </Row>}
            </Card>
          ))}</SimpleGrid>
        )}</Load>
      </Tabs>
      {edit && all && <Sheet opened onClose={() => setEdit(undefined)} title={edit === 'new' ? "Xodim qo'shish" : edit.name}><StaffForm s={edit === 'new' ? undefined : edit} roles={all.roles} onClose={() => setEdit(undefined)} /></Sheet>}
      {role && <Sheet opened size="lg" onClose={() => setRole(undefined)} title={role.r?.name ?? (role.copy ? `${role.copy.name} nusxasi` : 'Yangi rol')}><RoleForm {...role} onClose={() => setRole(undefined)} /></Sheet>}
      {away && <Ask {...away} onClose={() => setAway(undefined)} />}
    </>
  );
}
