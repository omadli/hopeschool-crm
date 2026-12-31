// Formalar: ro'yxat, konstruktor va ulashish. To'ldirilgani Lidlarga tushadi.
import { ActionIcon, Badge, Box, Button, Collapse, CopyButton, Group as Row, Menu, MultiSelect, NumberInput, SegmentedControl, Select, SimpleGrid, Stack, Switch, Text, Textarea, TextInput, UnstyledButton } from '@mantine/core';
import { type Icon, IconAlignLeft, IconArchive, IconArrowDown, IconArrowLeft, IconArrowUp, IconCalendar, IconCheck, IconChevronDown, IconCircleCheck, IconClock, IconCopy, IconDots, IconDownload, IconEdit, IconExternalLink, IconEye, IconForms, IconGripVertical, IconHash, IconInfoCircle, IconLetterCase, IconListCheck, IconMail, IconPhone, IconPlus, IconSelect, IconSeparatorHorizontal, IconShare, IconShieldCheck, IconStar, IconToggleLeft, IconUser, IconX } from '@tabler/icons-react';
import qrcode from 'qrcode-generator';
import { type ReactNode, useEffect, useState } from 'react';
import { Link, Navigate, useNavigate, useParams, useSearchParams } from 'react-router';
import { archiveForm, Ask as Kind, createForm, type FormDef, type FormRow, type Question, Std, type TodoPerson, updateForm, useBranches, useCenter, useCourses, useForms } from '../api.gen';
import { useMine, useSave } from '../lib';
import { Day } from '../study';
import { PALETTES } from '../theme';
import { Ask, Card, Empty, Fail, Head, IconBtn, Load, Sheet, usePhone } from '../ui';
import { FormAnswers } from './FormAnswers';
import { FormView, quiet } from './FormView';
import { useItems } from './Leads';

const KIND: Record<Kind, [string, Icon]> = {
  text: ['Qisqa matn', IconLetterCase], area: ['Uzun matn', IconAlignLeft], number: ['Son', IconHash], phone: ['Telefon', IconPhone], email: ['Email', IconMail], date: ['Sana', IconCalendar], time: ['Vaqt', IconClock],
  radio: ['Bitta tanlov, tugmalar', IconCircleCheck], select: ["Bitta tanlov, ro'yxat", IconSelect], checks: ['Bir nechta tanlov', IconListCheck], yesno: ["Ha yoki yo'q", IconToggleLeft], rate: ['Baho, yulduzcha', IconStar],
  agree: ['Rozilik belgisi', IconShieldCheck], info: ['Tushuntirish matni', IconInfoCircle], step: ['Yangi sahifa', IconSeparatorHorizontal],
};
const PICKS: Kind[] = ['radio', 'select', 'checks', 'yesno', 'rate']; const ASKS: Kind[] = ['text', 'area', 'number', 'phone', 'email', 'date', 'time']; const MORE: Kind[] = ['agree', 'info', 'step'];
const hasOpts = (k: Kind) => k === 'radio' || k === 'select' || k === 'checks'; const picks = (q: Question) => hasOpts(q.kind) || q.kind === 'yesno';
const STD_NAME: Record<Std, string> = { name: 'Ism', phone: 'Telefon', course: 'Kurs', branch: 'Filial', parent_name: 'Ota-ona ismi', parent_phone: 'Ota-ona telefoni', source: 'Qayerdan bilgani', note: 'Izoh' };

let n = 0; const fresh = () => `q${Date.now().toString(36)}${n++}`; // qayta ishlatilmaydi: olingan savolning javobi yangisiga qo'shilib qolmaydi
const mk = (p: Partial<Question> & { kind: Kind; label: string }): Question => ({ id: fresh(), std: null, hint: '', place: '', req: false, opts: [], other: false, min: null, max: null, only: [], when: null, ...p });
const optsOf = (...names: string[]) => names.map((name) => ({ id: fresh(), name }));
const std = (k: Std): Question => mk({ std: k, ...({ name: { kind: 'text', label: 'Ism-familiya', place: 'Ismingiz', req: true }, phone: { kind: 'phone', label: 'Telefon raqamingiz', req: true }, course: { kind: 'select', label: 'Qaysi kurs' }, branch: { kind: 'radio', label: 'Qaysi filial' }, parent_name: { kind: 'text', label: 'Ota-onangiz ismi' }, parent_phone: { kind: 'phone', label: 'Ota-onangiz telefoni' }, source: { kind: 'select', label: 'Bizni qayerdan bildingiz' }, note: { kind: 'area', label: 'Izoh', place: "Savolingiz bo'lsa, yozing" } } as const)[k] });
const blank = (p: Partial<FormDef> = {}): FormDef => ({
  title: '', text: '', slug: '', button: 'Yuborish', color: '', logo: true, on: true, course_id: null, branch_id: null, qs: [std('name'), std('phone')], done: { title: 'Arizangiz qabul qilindi', text: "Tez orada qo'ng'iroq qilamiz.", url: '', channel: true },
  rule: { stage_id: null, staff_id: null, mins: 30, merge: true, from: null, till: null, limit: null, closed: 'Qabul yakunlandi. Yangi guruhlar haqida kanalimizda yozamiz.' }, ...p,
});
const TEMPLATES: { key: string; name: string; text: string; make: () => FormDef }[] = [
  { key: 'sinov', name: 'Sinov darsi', text: 'Kurs, filial, qulay vaqt', make: () => blank({ title: 'Bepul sinov darsi', text: "Raqamingizni qoldiring, o'zimiz qo'ng'iroq qilamiz.", button: 'Yozilish', qs: [std('name'), std('phone'), std('course'), std('branch'), mk({ kind: 'radio', label: 'Qaysi vaqt qulay', opts: optsOf('Ertalab', 'Tushdan keyin', 'Kechqurun') })] }) },
  { key: 'qabul', name: 'Kursga qabul', text: 'Darajasi va ota-onasining raqami', make: () => blank({ title: 'Kursga qabul', button: 'Ariza yuborish', qs: [std('name'), std('phone'), std('course'), mk({ kind: 'radio', label: 'Bilim darajangiz', opts: optsOf('Noldan boshlayman', "O'rtacha", 'Yaxshi') }), mk({ kind: 'step', label: "Qo'shimcha ma'lumot" }), std('parent_name'), std('parent_phone'), std('source')] }) },
  { key: 'tadbir', name: 'Olimpiada yoki tadbir', text: '100 ta joy, fan tanlovi', make: () => { const f = blank({ title: "Olimpiadaga ro'yxatdan o'tish", button: "Ro'yxatdan o'tish", qs: [std('name'), std('phone'), mk({ kind: 'checks', label: 'Qaysi fanlar', opts: optsOf('Ingliz tili', 'Matematika', 'Kimyo', 'Biologiya'), req: true }), mk({ kind: 'agree', label: 'Qoidalar bilan tanishdim', req: true })] }); return { ...f, rule: { ...f.rule, limit: 100 } }; } },
  { key: 'fikr', name: "So'rovnoma", text: 'Baho va fikr', make: () => { const like = mk({ kind: 'yesno', label: "Do'stlaringizga tavsiya qilasizmi", opts: [{ id: 'ha', name: 'Ha' }, { id: 'yoq', name: "Yo'q" }] }); const f = blank({ title: 'Fikringiz biz uchun muhim' }); return { ...f, qs: [...f.qs, mk({ kind: 'rate', label: 'Darslarga necha baho berasiz', req: true }), like, mk({ kind: 'area', label: 'Nimani yaxshilashimiz kerak', when: { id: like.id, any: ['yoq'] } })], done: { ...f.done, title: 'Rahmat', text: 'Fikringizni albatta hisobga olamiz.' } }; } },
  { key: 'bosh', name: "Bo'sh forma", text: 'Faqat ism va telefon', make: () => blank() },
];
const asks = (f: FormDef) => f.qs.filter((q) => !quiet(q)).length;

const Copy = ({ value, label }: { value: string; label: string }) => <CopyButton value={value}>{({ copied, copy }) => <Button size="md" leftSection={copied ? <IconCheck size={18} /> : <IconCopy size={18} />} onClick={copy}>{copied ? 'Nusxalandi' : label}</Button>}</CopyButton>;
function Share({ f, onClose }: { f: FormRow; onClose: () => void }) {
  // Sayt formani o'z manzilida ochadi. Sayt yozilmagan bo'lsa, havola shu yerniki.
  const home = useCenter().data?.site || location.origin;
  const items = useItems(); const sources = items.live('sources'); const [src, setSrc] = useState<string | null>(null); const [ad, setAd] = useState(''); const [tab, setTab] = useState('link');
  const p = new URLSearchParams(); if (src) p.set('manba', src); if (ad.trim()) p.set('reklama', ad.trim()); const url = `${home.replace(/\/+$/, '')}/f/${f.def.slug}${p.size ? `?${p}` : ''}`;
  const qr = qrcode(0, 'M'); qr.addData(url); qr.make(); const img = `data:image/svg+xml,${encodeURIComponent(qr.createSvgTag({ scalable: true, margin: 16 }))}`;
  return (
    <Sheet opened onClose={onClose} title={f.def.title}><Stack>
      {f.shut && <Text size="sm" className="note">Hozir ariza qabul qilmaydi: {f.shut.toLowerCase()}</Text>}
      <Select label="Qayerga qo'yasiz" description="Tanlasangiz, ariza qayerdan kelgani o'zi yoziladi" placeholder="Hamma joyga bitta havola" clearable data={sources.map((o) => ({ value: String(o.id), label: o.name }))} value={src} onChange={setSrc} />
      {src && <TextInput label="Reklama nomi (ixtiyoriy)" placeholder="Masalan: qish aksiyasi" maxLength={60} value={ad} onChange={(e) => setAd(e.currentTarget.value)} />}
      <SegmentedControl fullWidth value={tab} onChange={setTab} data={[{ value: 'link', label: 'Havola' }, { value: 'qr', label: 'QR kod' }]} />
      {tab === 'link' ? <><TextInput aria-label="Havola" readOnly value={url} onFocus={(e) => e.currentTarget.select()} /><Copy value={url} label="Havolani nusxalash" /><Button component="a" href={url} target="_blank" rel="noreferrer" variant="default" leftSection={<IconExternalLink size={17} />}>Ochib ko'rish</Button></>
        : <Stack align="center"><img src={img} alt="Forma QR kodi" width={220} height={220} style={{ background: '#fff', borderRadius: 12 }} /><Text size="sm" c="dimmed">Bannerga yoki devorga chiqarib qo'yasiz</Text><Button component="a" href={img} download={`${f.def.slug}.svg`} size="md" leftSection={<IconDownload size={18} />}>Yuklab olish</Button></Stack>}
    </Stack></Sheet>
  );
}

export default function Forms() {
  const page = useForms(); const go = useNavigate(); const { can } = useMine(); const save = useSave(); const [q, setQ] = useSearchParams(); const [making, setMaking] = useState(false); const [link, setLink] = useState<number>(); const [away, setAway] = useState<FormRow>(); const [told, setTold] = useState<FormRow>(); const [old, setOld] = useState(false);
  const share = link ?? (Number(q.get('ulash')) || undefined);
  return (
    <>
      <Head title="Formalar" hint="To'ldirilgan ariza darrov Lidlarga tushadi"><Button leftSection={<IconPlus size={18} />} onClick={() => setMaking(true)}>Forma yaratish</Button></Head>
      <Fail text={save.error} />
      <Load of={page}>{({ forms }) => { const live = forms.filter((f) => !f.archived); const gone = forms.filter((f) => f.archived); const shared = live.find((f) => f.id === share); return <>
        {!live.length && <Card><Empty>Hali forma yo'q. «Forma yaratish» ni bosing, tayyor shabloni bor</Empty></Card>}
        <SimpleGrid cols={{ base: 1, md: 2 }} spacing={{ base: 'sm', sm: 'md' }}>{live.map((f) => (
          <Card key={f.id} title={f.def.title} hint={f.shut ?? `${asks(f.def)} ta savol`} right={<Switch size="md" aria-label={`${f.def.title}: yoqilgan`} checked={f.def.on} disabled={save.busy} onChange={() => save.run(() => updateForm(f.id, { ...f.def, on: !f.def.on }), f.def.on ? "Forma o'chirildi" : 'Forma yoqildi')} />}>
            <SimpleGrid cols={3} spacing={8} mb="md"><div className="fact"><b>{f.views}</b>ochilgan</div>{can('lidlar') ? <Link className="fact" to={`/lidlar?korinish=jadval&forma=${f.id}`}><b>{f.sent}</b>ariza</Link> : <div className="fact"><b>{f.sent}</b>ariza</div>}<div className="fact"><b>{f.views ? Math.min(100, Math.round((f.sent / f.views) * 100)) : 0}%</b>natija</div></SimpleGrid>
            <Row gap={8} wrap="nowrap"><Button flex={1} leftSection={<IconShare size={17} />} onClick={() => setLink(f.id)}>Ulashish</Button><IconBtn label={`${f.def.title}: tahrirlash`} icon={IconEdit} onClick={() => go(`/formalar/${f.id}`)} />
              <Menu position="bottom-end"><Menu.Target><ActionIcon variant="default" size={38} aria-label={`${f.def.title}: boshqa amallar`}><IconDots size={18} /></ActionIcon></Menu.Target><Menu.Dropdown>{can('lidlar') && <Menu.Item leftSection={<IconListCheck size={16} />} onClick={() => setTold(f)}>Javoblar</Menu.Item>}<Menu.Item leftSection={<IconCopy size={16} />} onClick={() => go(`/formalar/yangi?nusxa=${f.id}`)}>Nusxa olish</Menu.Item>{can('arxiv') && <Menu.Item leftSection={<IconArchive size={16} />} onClick={() => setAway(f)}>Arxivga solish</Menu.Item>}</Menu.Dropdown></Menu></Row>
          </Card>))}</SimpleGrid>
        {gone.length > 0 && <><Button variant="subtle" color="gray" mt="md" px={0} rightSection={<IconChevronDown size={16} />} aria-expanded={old} onClick={() => setOld(!old)}>Arxivda {gone.length} ta</Button><Collapse expanded={old}><Card>{gone.map((f) => <div key={f.id} className="line"><Text size="sm" fw={600} flex={1}>{f.def.title}</Text>{can('arxiv') && <Button size="xs" variant="default" loading={save.busy} onClick={() => save.run(() => archiveForm(f.id, { archived: false }), 'Qaytarildi')}>Qaytarish</Button>}</div>)}</Card></Collapse></>}
        {shared && <Share f={shared} onClose={() => { setLink(undefined); if (q.has('ulash')) setQ({}, { replace: true }); }} />}
      </>; }}</Load>
      {making && <Sheet opened onClose={() => setMaking(false)} title="Nimadan boshlaymiz"><Stack gap="sm">{TEMPLATES.map((x) => <UnstyledButton key={x.key} className="pickbox" onClick={() => go(`/formalar/yangi?shablon=${x.key}`)}><IconForms size={22} color="var(--mantine-primary-color-filled)" /><div><Text size="sm" fw={600}>{x.name}</Text><Text size="xs" c="dimmed">{x.text}</Text></div></UnstyledButton>)}</Stack></Sheet>}
      {told && <FormAnswers f={told} onClose={() => setTold(undefined)} />}
      {away && <Ask name={away.def.title} text="Havolasi ochilmay qoladi. Kelgan arizalar Lidlarda turadi, formani keyin qaytarsa bo'ladi." run={() => archiveForm(away.id, { archived: true })} onClose={() => setAway(undefined)} />}
    </>
  );
}

function Add({ f, onAdd, onClose }: { f: FormDef; onAdd: (q: Question) => void; onClose: () => void }) {
  const tile = (key: string, name: string, I: Icon, q: () => Question) => <UnstyledButton key={key} className="pickbox" onClick={() => { onAdd(q()); onClose(); }}><I size={20} color="var(--mantine-primary-color-filled)" /><Text size="sm" fw={500}>{name}</Text></UnstyledButton>;
  const kind = (k: Kind) => tile(k, KIND[k][0], KIND[k][1], () => mk({ kind: k, label: k === 'agree' ? "Ma'lumotlarimdan foydalanishga roziman" : '', req: k === 'agree', opts: hasOpts(k) ? optsOf('', '') : k === 'yesno' ? [{ id: 'ha', name: 'Ha' }, { id: 'yoq', name: "Yo'q" }] : [] }));
  const part = (title: string, hint: string, list: ReactNode[]) => list.length > 0 && <div><Text fw={700}>{title}</Text><Text size="xs" c="dimmed" mb={8}>{hint}</Text><SimpleGrid cols={2} spacing={8}>{list}</SimpleGrid></div>;
  return <Sheet opened onClose={onClose} size="lg" title="Nima qo'shamiz"><Stack gap="lg">
    {part('Tayyor savollar', "Javobi lid kartasidagi o'z joyiga tushadi", (Object.keys(STD_NAME) as Std[]).filter((k) => !f.qs.some((q) => q.std === k)).map((k) => tile(k, STD_NAME[k], IconUser, () => std(k))))}
    {part('Tanlov', "Variantlarini o'zingiz yozasiz", PICKS.map(kind))}{part('Yozib javob beradi', "O'z savolingiz", ASKS.map(kind))}{part('Boshqa', 'Savol emas, formaning qismi', MORE.map(kind))}
  </Stack></Sheet>;
}

type Named = { id: number; name: string }[];
function Editor({ q, f, put, names }: { q: Question; f: FormDef; put: (p: Partial<Question>) => void; names: (q: Question) => { id: string; name: string }[] }) {
  const own = !q.std; const main = q.std === 'name' || q.std === 'phone'; const [more, setMore] = useState(!!(q.when || q.hint || q.min != null || q.max != null || q.only.length)); const before = f.qs.slice(0, f.qs.indexOf(q)).filter(picks); const parent = before.find((x) => x.id === q.when?.id);
  const limit = ({ number: ['Eng kichik son', 'Eng katta son'], checks: ['Kamida nechta', "Ko'pi bilan nechta"], text: ['Kamida nechta belgi', "Ko'pi bilan nechta"], area: ['Kamida nechta belgi', "Ko'pi bilan nechta"] } as Partial<Record<Kind, string[]>>)[q.kind];
  return (
    <Stack gap="sm" mt="sm">
      {q.kind === 'info' ? <Textarea label="Matn" autosize minRows={2} maxLength={1000} placeholder="Masalan: Darslar 5-yanvardan boshlanadi" value={q.label} onChange={(e) => put({ label: e.currentTarget.value })} /> : <TextInput label={q.kind === 'step' ? 'Sahifa sarlavhasi' : 'Savol'} maxLength={200} placeholder={q.kind === 'step' ? 'Masalan: Ota-onangiz haqida' : 'Masalan: Qaysi vaqt qulay'} value={q.label} onChange={(e) => put({ label: e.currentTarget.value })} />}
      {own && hasOpts(q.kind) && <div><Text size="sm" fw={500} mb={6}>Variantlar</Text><Stack gap={6}>{q.opts.map((o, i) => <Row key={o.id} gap={6} wrap="nowrap"><TextInput flex={1} aria-label={`${i + 1}-variant`} placeholder={`${i + 1}-variant`} maxLength={100} value={o.name} onChange={(e) => { const name = e.currentTarget.value; put({ opts: q.opts.map((x) => (x.id === o.id ? { ...x, name } : x)) }); }} />{q.opts.length > 2 && <ActionIcon variant="subtle" color="gray" size={36} aria-label={`${i + 1}-variantni olish`} onClick={() => put({ opts: q.opts.filter((x) => x.id !== o.id) })}><IconX size={17} /></ActionIcon>}</Row>)}</Stack>
        <Row mt={8} justify="space-between"><Button size="xs" variant="default" leftSection={<IconPlus size={15} />} onClick={() => put({ opts: [...q.opts, ...optsOf('')] })}>Variant qo'shish</Button><Switch label="«Boshqa» ham bo'lsin" checked={q.other} onChange={(e) => put({ other: e.currentTarget.checked })} /></Row></div>}
      {!quiet(q) && !main && <Switch label="To'ldirish shart" checked={q.req} onChange={(e) => put({ req: e.currentTarget.checked })} />}
      {q.kind !== 'step' && !main && <><Button variant="subtle" color="gray" px={0} justify="flex-start" rightSection={<IconChevronDown size={16} />} aria-expanded={more} onClick={() => setMore(!more)}>Qo'shimcha sozlash</Button>
        <Collapse expanded={more}><Stack gap="sm">
          {!quiet(q) && <TextInput label="Yordamchi yozuv" placeholder="Savol tagida kichik yozuv" maxLength={200} value={q.hint} onChange={(e) => put({ hint: e.currentTarget.value })} />}
          {['text', 'area', 'number', 'email'].includes(q.kind) && <TextInput label="Namuna javob" placeholder="Bo'sh maydonda ko'rinib turadi" maxLength={100} value={q.place} onChange={(e) => put({ place: e.currentTarget.value })} />}
          {(q.std === 'course' || q.std === 'branch') && <MultiSelect label={q.std === 'course' ? 'Faqat shu kurslar' : 'Faqat shu filiallar'} placeholder={q.only.length ? undefined : 'Hammasi'} clearable data={names({ ...q, only: [] }).map((o) => ({ value: o.id, label: o.name }))} value={q.only.map(String)} onChange={(v) => put({ only: v.map(Number) })} />}
          {own && limit && <Row grow align="flex-start">{(['min', 'max'] as const).map((k, i) => <NumberInput key={k} label={limit[i]} placeholder="Cheklov yo'q" allowDecimal={false} min={q.kind === 'number' ? undefined : 0} value={q[k] ?? ''} onChange={(v) => put({ [k]: v === '' ? null : Number(v) })} />)}</Row>}
          {before.length > 0 && <Switch label="Faqat shart bajarilsa ko'rinsin" checked={!!q.when} onChange={(e) => put({ when: e.currentTarget.checked ? { id: before.at(-1)!.id, any: [] } : null })} />}
          {q.when && <div className="sumbox"><Stack gap="sm"><Select label="Qaysi savolga" allowDeselect={false} data={before.map((x) => ({ value: x.id, label: x.label || 'Nomsiz savol' }))} value={q.when.id} onChange={(id) => put({ when: { id: id!, any: [] } })} /><MultiSelect label="Shu javob berilsa" placeholder={q.when.any.length ? undefined : 'Javobni tanlang'} data={(parent ? names(parent) : []).filter((o) => o.name.trim()).map((o) => ({ value: o.id, label: o.name }))} value={q.when.any} onChange={(any) => put({ when: { ...q.when!, any } })} /></Stack></div>}
        </Stack></Collapse></>}
    </Stack>
  );
}

export function FormPage() {
  const { id } = useParams(); const [q] = useSearchParams(); const page = useForms();
  return <Load of={page}>{({ forms, people }) => {
    const old = forms.find((f) => String(f.id) === id && !f.archived); if (id !== 'yangi' && !old) return <Navigate to="/formalar" replace />;
    return <Builder key={`${id}?${q}`} old={old} copy={forms.find((f) => String(f.id) === q.get('nusxa'))} people={people} />;
  }}</Load>;
}
function Builder({ old, copy, people }: { old?: FormRow; copy?: FormRow; people: TodoPerson[] }) {
  const [query] = useSearchParams(); const go = useNavigate(); const phone = usePhone(); const save = useSave(); const { me } = useMine(); const items = useItems(); const courses: Named = (useCourses().data ?? []).filter((c) => !c.archived); const branches: Named = (useBranches().data ?? []).filter((b) => !b.archived); const center = useCenter().data;
  const [first] = useState<FormDef>(() => old?.def ?? (copy ? { ...copy.def, slug: '', title: `${copy.def.title} (nusxa)`.slice(0, 120) } : (TEMPLATES.find((t) => t.key === query.get('shablon')) ?? TEMPLATES.at(-1)!).make()));
  const [f, setF] = useState(first); const dirty = f !== first; const [tab, setTab] = useState('ask'); const [open, setOpen] = useState<string>(); const [adding, setAdding] = useState(false); const [note, setNote] = useState('');
  const [leave, setLeave] = useState<string>();
  // ponytail: brauzerning «orqaga» tugmasi ushlanmaydi, buning uchun data router kerak
  useEffect(() => {
    if (!dirty) return; const stop = (e: BeforeUnloadEvent) => e.preventDefault();
    const link = (e: MouseEvent) => { const to = (e.target as Element).closest?.('a[href^="/"]:not([target])')?.getAttribute('href'); if (to && !e.ctrlKey && !e.metaKey) { e.preventDefault(); e.stopPropagation(); setLeave(to); } };
    addEventListener('beforeunload', stop); document.addEventListener('click', link, true); return () => { removeEventListener('beforeunload', stop); document.removeEventListener('click', link, true); };
  }, [dirty]);
  const put = (p: Partial<FormDef>) => { save.setError(''); setNote(''); setF({ ...f, ...p }); }; const rule = (p: Partial<FormDef['rule']>) => put({ rule: { ...f.rule, ...p } }); const done = (p: Partial<FormDef['done']>) => put({ done: { ...f.done, ...p } });
  const names = (q: Question) => { const list = q.std === 'course' ? courses : q.std === 'branch' ? branches : q.std === 'source' ? items.live('sources') : undefined; if (!list) return q.opts; const some = list.filter((x) => q.only.includes(x.id)); return (some.length ? some : list).map((x) => ({ id: String(x.id), name: x.name })); };
  // Savol olinsa yoki joyi almashsa, unga bog'liq shart ham ketadi
  const tidy = (qs: Question[]) => qs.map((q, i) => (q.when && !qs.slice(0, i).some((x) => x.id === q.when!.id) ? { ...q, when: null } : q));
  const edit = (q: Question, p: Partial<Question>) => put({ qs: f.qs.map((x) => (x.id === q.id ? { ...x, ...p } : p.opts && x.when?.id === q.id ? { ...x, when: { ...x.when, any: x.when.any.filter((y) => p.opts!.some((o) => o.id === y)) } } : x)) });
  const move = (from: number, to: number) => { if (to < 0 || to >= f.qs.length || from < 0) return; const a = [...f.qs]; a.splice(to, 0, ...a.splice(from, 1)); if (a.some((q, i) => q.when && a.findIndex((x) => x.id === q.when!.id) > i)) return setNote("Shartli savol o'zi bog'langan savoldan keyin turadi"); put({ qs: a }); };
  const add = (q: Question) => { put({ qs: [...f.qs, q] }); setOpen(q.id); setTimeout(() => document.getElementById(q.id)?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 250); };
  const store = () => { let id = old?.id; save.run(async () => { if (old) await updateForm(old.id, f); else id = await createForm(f); }, 'Forma saqlandi', () => go(old ? '/formalar' : `/formalar?ulash=${id}`)); };
  // Serverdagi `resolve` bilan bir xil: kurs yoki filial belgilab qo'yilgan bo'lsa so'ralmaydi
  const seen = f.qs.filter((q) => !(q.std === 'course' && f.course_id) && !(q.std === 'branch' && f.branch_id)).map((q) => ({ ...q, opts: names(q).filter((o) => o.name.trim()) })); const view = <FormView form={{ ...f, closed: null, qs: seen.map((q) => (q.when && !seen.some((x) => x.id === q.when!.id) ? { ...q, when: null } : q)) }} />;
  const pick = (list: Named) => list.map((x) => ({ value: String(x.id), label: x.name })); const num = (v: string | null) => (v ? Number(v) : null);
  const about = (q: Question) => { const p = q.when && f.qs.find((x) => x.id === q.when!.id); return [q.std ? STD_NAME[q.std] : KIND[q.kind][0], hasOpts(q.kind) ? `${names(q).filter((x) => x.name.trim()).length} ta variant` : '', p ? `«${p.label}» javobiga qarab` : ''].filter(Boolean).join(', '); };
  return (
    <>
      <Head title={old ? 'Formani tahrirlash' : 'Yangi forma'} hint={old ? `/f/${old.def.slug}` : undefined}><Button component={Link} to="/formalar" variant="default" leftSection={<IconArrowLeft size={17} />}>Formalar</Button><Button loading={save.busy} onClick={store}>Saqlash</Button></Head>
      <Box mb={save.error || note ? 'md' : 0}><Fail text={save.error || note} /></Box>
      <div className="builder">
        <div style={{ minWidth: 0 }}>
          <SegmentedControl fullWidth mb="md" value={tab} onChange={setTab} data={[{ value: 'ask', label: 'Savollar' }, { value: 'look', label: "Ko'rinish" }, { value: 'rule', label: 'Qoidalar' }, ...(phone ? [{ value: 'view', label: 'Namuna' }] : [])]} />
          {tab === 'view' && view}
          {tab === 'ask' && <Stack gap="sm">
            <Card><Stack gap="sm"><TextInput label="Sarlavha" withAsterisk maxLength={120} placeholder="Masalan: Yozgi kursga qabul" value={f.title} onChange={(e) => put({ title: e.currentTarget.value })} /><Textarea label="Qisqa matn (ixtiyoriy)" placeholder="Nima taklif qilasiz" autosize minRows={2} maxLength={1000} value={f.text} onChange={(e) => put({ text: e.currentTarget.value })} /></Stack></Card>
            {f.qs.map((q, i) => { const I = KIND[q.kind][1]; const main = q.std === 'name' || q.std === 'phone'; const fixed = (q.std === 'course' && f.course_id) || (q.std === 'branch' && f.branch_id); return (
              <div key={q.id} id={q.id} className="qcard" data-open={open === q.id || undefined} onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); move(f.qs.findIndex((x) => x.id === e.dataTransfer.getData('text/plain')), i); }}>
                <Row gap={8} wrap="nowrap">
                  <Box visibleFrom="sm" className="grip" draggable title="Ushlab suring" onDragStart={(e) => e.dataTransfer.setData('text/plain', q.id)}><IconGripVertical size={18} /></Box><I size={20} style={{ flex: 'none' }} color="var(--mantine-primary-color-filled)" />
                  <button type="button" className="qname" aria-expanded={open === q.id} onClick={() => setOpen(open === q.id ? undefined : q.id)}><Text size="sm" fw={600} component="span" display="block">{q.label || 'Savolni yozing'}{q.req && <Text span c="red.7"> *</Text>}</Text><Text size="xs" c="dimmed" component="span" display="block">{fixed ? `So'ralmaydi: ${q.std === 'course' ? 'kurs' : 'filial'} belgilab qo'yilgan` : about(q)}</Text></button>
                  <Menu position="bottom-end" width={190}><Menu.Target><ActionIcon variant="subtle" color="gray" size={38} aria-label={`${q.label || 'Savol'}: amallar`}><IconDots size={18} /></ActionIcon></Menu.Target><Menu.Dropdown>
                    <Menu.Item disabled={!i} leftSection={<IconArrowUp size={16} />} onClick={() => move(i, i - 1)}>Yuqoriga</Menu.Item><Menu.Item disabled={i === f.qs.length - 1} leftSection={<IconArrowDown size={16} />} onClick={() => move(i, i + 1)}>Pastga</Menu.Item>
                    {main ? <Menu.Label>Ism va telefon doim so'raladi</Menu.Label> : <Menu.Item leftSection={<IconX size={16} />} onClick={() => put({ qs: tidy(f.qs.filter((x) => x.id !== q.id)) })}>Formadan olish</Menu.Item>}
                  </Menu.Dropdown></Menu>
                </Row>
                {open === q.id && <Editor q={q} f={f} put={(p) => edit(q, p)} names={names} />}
              </div>); })}
            <Button variant="default" size="md" leftSection={<IconPlus size={18} />} onClick={() => setAdding(true)}>Savol qo'shish</Button>
          </Stack>}
          {tab === 'look' && <Stack gap="sm">
            <Card title="Ko'rinishi"><Stack gap="sm">
              <Select label="Rangi" allowDeselect={false} data={[{ value: 'markaz', label: 'Markaz rangi' }, ...Object.entries(PALETTES).map(([value, p]) => ({ value, label: p.name }))]} value={f.color || 'markaz'} onChange={(v) => put({ color: v === 'markaz' ? '' : v! })} />
              <Switch label="Markaz logosi ko'rinsin" checked={f.logo} onChange={(e) => put({ logo: e.currentTarget.checked })} /><TextInput label="Tugma yozuvi" placeholder="Yuborish" maxLength={40} value={f.button} onChange={(e) => put({ button: e.currentTarget.value })} />
              <TextInput label="Manzil" description={old ? "O'zgartirsangiz, tarqatilgan eski havolalar ishlamay qoladi" : "Bo'sh qoldirsangiz, sarlavhadan olinadi"} leftSectionWidth={34} leftSection={<Text size="sm" c="dimmed">/f/</Text>} placeholder="yozgi-kurs" maxLength={60} value={f.slug} onChange={(e) => put({ slug: e.currentTarget.value.toLowerCase().trim() })} />
            </Stack></Card>
            <Card title="Yuborilgandan keyin"><Stack gap="sm"><TextInput label="Sarlavha" placeholder="Arizangiz qabul qilindi" maxLength={120} value={f.done.title} onChange={(e) => done({ title: e.currentTarget.value })} /><Textarea label="Matn" autosize maxLength={1000} placeholder="Tez orada qo'ng'iroq qilamiz" value={f.done.text} onChange={(e) => done({ text: e.currentTarget.value })} />
              {center?.channel && <Switch label="Telegram kanal tugmasi" checked={f.done.channel} onChange={(e) => done({ channel: e.currentTarget.checked })} />}<TextInput label="Boshqa havola (ixtiyoriy)" placeholder="https://" value={f.done.url} onChange={(e) => done({ url: e.currentTarget.value.trim() })} /></Stack></Card>
          </Stack>}
          {tab === 'rule' && <Stack gap="sm">
            <Card title="Ariza kelganda"><Stack gap="sm">
              <Select label="Kim qo'ng'iroq qiladi" description="Lidga mas'ul bo'ladi, unga eslatma tushadi" placeholder="Hech kimga eslatilmaydi" clearable data={[...pick(people), ...(f.rule.staff_id && !people.some((p) => p.id === f.rule.staff_id) ? [{ value: String(f.rule.staff_id), label: 'Ketgan xodim, rahbarga boradi' }] : [])]} value={f.rule.staff_id ? String(f.rule.staff_id) : null} onChange={(v) => rule({ staff_id: num(v) })} />
              {f.rule.staff_id && <NumberInput label="Necha daqiqadan keyin eslatilsin" description="Tunda kelgani ertalab 9 da eslatiladi" min={1} max={600} clampBehavior="strict" allowDecimal={false} value={f.rule.mins} onChange={(v) => rule({ mins: Number(v) || 30 })} />}
              <Select label="Qaysi bosqichga tushadi" placeholder="Yangi" clearable data={pick(items.live('stages').filter((x) => !x.key))} value={f.rule.stage_id ? String(f.rule.stage_id) : null} onChange={(v) => rule({ stage_id: num(v) })} />
              <Switch label="Bir raqamdan yana ariza kelsa, bitta lid bo'lib qolsin" checked={f.rule.merge} onChange={(e) => rule({ merge: e.currentTarget.checked })} />
              <Select label="Kurs" description="Belgilasangiz, formada so'ralmaydi" placeholder="O'zi tanlaydi" clearable data={pick(courses)} value={f.course_id ? String(f.course_id) : null} onChange={(v) => put({ course_id: num(v) })} />{!me.branch_id && <Select label="Filial" description="Belgilasangiz, formada so'ralmaydi" placeholder="O'zi tanlaydi" clearable data={pick(branches)} value={f.branch_id ? String(f.branch_id) : null} onChange={(v) => put({ branch_id: num(v) })} />}
            </Stack></Card>
            <Card title="Qachon yopiladi" hint="Bo'sh qoldirsangiz, doim ochiq"><Stack gap="sm"><Row grow align="flex-start"><Day clearable label="Ochiladi" value={f.rule.from ?? ''} onChange={(x) => rule({ from: x || null })} /><Day clearable label="Oxirgi kuni" value={f.rule.till ?? ''} onChange={(x) => rule({ till: x || null })} /></Row>
              <NumberInput label="Nechta arizagacha" placeholder="Cheklov yo'q" min={1} allowDecimal={false} value={f.rule.limit ?? ''} onChange={(v) => rule({ limit: Number(v) || null })} /><Textarea label="Yopilganda chiqadigan yozuv" autosize maxLength={300} placeholder="Qabul yakunlandi" value={f.rule.closed} onChange={(e) => rule({ closed: e.currentTarget.value })} /></Stack></Card>
          </Stack>}
        </div>
        {!phone && <div className="look"><Row justify="space-between" mb={8}><Row gap={6}><IconEye size={17} /><Text size="sm" fw={600}>Jonli namuna</Text></Row><Badge variant="light" tt="none">to'ldirib ko'ring</Badge></Row>{view}</div>}
      </div>
      {leave && <Sheet opened onClose={() => setLeave(undefined)} title="Forma saqlanmagan"><Stack><Text size="sm">Chiqsangiz, o'zgarishlar yo'qoladi.</Text><Row grow><Button variant="default" onClick={() => go(leave)}>Saqlamay chiqish</Button><Button onClick={() => setLeave(undefined)}>Qolish</Button></Row></Stack></Sheet>}
      {adding && <Add f={f} onAdd={add} onClose={() => setAdding(false)} />}
    </>
  );
}
