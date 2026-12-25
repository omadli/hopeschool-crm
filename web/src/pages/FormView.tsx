// Ariza formasi: begona odam ko'radigan sahifa. Konstruktordagi jonli namuna ham shu.
import { Button, Center as Middle, Checkbox, Group as Row, Loader, NumberInput, Progress, Radio, Rating, Select, Stack, Text, Textarea, TextInput } from '@mantine/core';
import { IconBrandTelegram, IconCircleCheck } from '@tabler/icons-react';
import { type CSSProperties, type ReactNode, useEffect, useRef, useState } from 'react';
import { useLocation, useParams } from 'react-router';
import { Ask, type OpenForm, type Question, sendForm, useCenter, useOpenForm } from '../api.gen';
import logo from '../logo.png';
import { Day } from '../study';
import { PALETTES } from '../theme';
import { Fail, Phone } from '../ui';

/** other: «Boshqa» tanlangan bo'lsa, o'zi yozgani. */
type Said = { values: string[]; other?: string };
type All = Record<string, Said>;
const NONE: Said = { values: [] }; const OTHER = '_boshqa';
export const quiet = (q: Question) => q.kind === Ask.info || q.kind === Ask.step;

/** Hozir ko'rinadigan savollar. Yashiringan savolga bog'langani ham yashirin. */
const shown = (qs: Question[], v: All) => {
  const out: Question[] = [];
  for (const q of qs) if (!q.when || (out.some((x) => x.id === q.when!.id) && v[q.when.id]?.values.some((x) => q.when!.any.includes(x)))) out.push(q);
  return out;
};
/** Server ham shu qoidalarni tekshiradi. Bu yerdagisi xatoni savolning o'zida ko'rsatadi. */
function problem(q: Question, a: Said): string | undefined {
  if (quiet(q)) return; const own = a.other?.trim(); const one = a.values[0]?.trim() ?? '';
  if (a.other !== undefined && !own) return "O'zingiz yozing";
  if (!one && !own) return q.req ? (q.kind === Ask.agree ? 'Davom etish uchun belgilang' : q.opts.length || q.kind === Ask.rate ? 'Tanlang' : "To'ldiring") : undefined;
  if (q.kind === Ask.phone && one.length < 9) return "Raqamni to'liq yozing";
  if (q.kind === Ask.email && !/^[^@\s]+@[^@\s.]+(\.[^@\s.]+)+$/.test(one)) return "Email noto'g'ri";
  const checks = q.kind === Ask.checks; const n = q.kind === Ask.number ? Number(one) : checks ? a.values.length + (own ? 1 : 0) : one.length; const unit = q.kind === Ask.number ? '' : checks ? ' ta tanlang' : ' ta belgi';
  if (q.min != null && n < q.min) return `Kamida ${q.min}${unit}`;
  if (q.max != null && n > q.max) return `Ko'pi bilan ${q.max}${unit}`;
}

function Field({ q, a, put, error }: { q: Question; a: Said; put: (a: Said) => void; error?: string }) {
  const one = a.values[0] ?? ''; const say = (x: string) => put({ values: x ? [x] : [] }); const base = { label: q.label, description: q.hint || undefined, withAsterisk: q.req, error, size: 'md' as const };
  if (q.kind === Ask.info) return <Text size="sm" className="note" style={{ whiteSpace: 'pre-line' }}>{q.label}</Text>;
  if (q.kind === Ask.step) return null;
  const list = [...q.opts.map((o) => ({ value: o.id, label: o.name })), ...(q.other ? [{ value: OTHER, label: 'Boshqa' }] : [])];
  const more = a.other !== undefined && <TextInput mt={8} size="md" aria-label={`${q.label}: boshqa`} placeholder="O'zingiz yozing" maxLength={200} value={a.other} onChange={(e) => put({ ...a, other: e.currentTarget.value })} />;
  const pick = (x: string | null) => put(x === OTHER ? { values: [], other: '' } : { values: x ? [x] : [] }); const picked = a.other !== undefined ? OTHER : one || null;
  switch (q.kind) {
    case Ask.select: return <div><Select {...base} placeholder="Tanlang" clearable={!q.req} data={list} value={picked} onChange={pick} />{more}</div>;
    case Ask.radio: case Ask.yesno: return <div><Radio.Group {...base} value={picked} onChange={pick}><Stack gap={8} mt={8}>{list.map((o) => <Radio.Card key={o.value} value={o.value} className="opt"><Radio.Indicator />{o.label}</Radio.Card>)}</Stack></Radio.Group>{more}</div>;
    case Ask.checks: return <div><Checkbox.Group {...base} value={[...a.values, ...(a.other !== undefined ? [OTHER] : [])]} onChange={(x) => put({ values: x.filter((y) => y !== OTHER), other: x.includes(OTHER) ? a.other ?? '' : undefined })}><Stack gap={8} mt={8}>{list.map((o) => <Checkbox.Card key={o.value} value={o.value} className="opt"><Checkbox.Indicator />{o.label}</Checkbox.Card>)}</Stack></Checkbox.Group>{more}</div>;
    case Ask.agree: return <Checkbox size="md" label={<>{q.label}{q.req && <Text span c="red.7"> *</Text>}</>} description={base.description} error={error} checked={one === 'ha'} onChange={(e) => say(e.currentTarget.checked ? 'ha' : '')} />;
    case Ask.rate: return <div role="group" aria-label={q.label}><Text fw={500}>{q.label}{q.req && <Text span c="red.7"> *</Text>}</Text>{q.hint && <Text size="sm" c="dimmed">{q.hint}</Text>}<Rating size={38} mt={6} value={Number(one)} onChange={(n) => say(n ? String(n) : '')} />{error && <Text size="sm" c="red.7" mt={4}>{error}</Text>}</div>;
    case Ask.phone: return <Phone label={q.label} size="md" withAsterisk={q.req} error={error} value={one} onChange={say} />;
    case Ask.date: return <Day label={q.label} description={base.description} withAsterisk={q.req} error={error} size="md" clearable value={one} onChange={(x) => say(x ?? '')} />;
    case Ask.area: return <Textarea {...base} autosize minRows={3} maxRows={8} maxLength={1000} placeholder={q.place} value={one} onChange={(e) => say(e.currentTarget.value)} />;
    case Ask.number: return <NumberInput {...base} allowDecimal={false} hideControls placeholder={q.place} value={one} onChange={(x) => say(String(x))} />;
    default: return <TextInput {...base} type={q.kind === Ask.email ? 'email' : q.kind === Ask.time ? 'time' : 'text'} autoComplete={q.std === 'name' ? 'name' : undefined} maxLength={200} placeholder={q.place} value={one} onChange={(e) => say(e.currentTarget.value)} />;
  }
}

/** send bo'lmasa, bu faqat namuna: hech narsa yuborilmaydi. */
export function FormView({ form: f, send }: { form: OpenForm; send?: (replies: { id: string; values: string[]; other: string }[]) => Promise<unknown> }) {
  const center = useCenter().data; const box = useRef<HTMLFormElement>(null);
  const [v, setV] = useState<All>({}); const [bad, setBad] = useState<Record<string, string>>({}); const [at, setAt] = useState(0); const [sent, setSent] = useState(false); const [busy, setBusy] = useState(false); const [fail, setFail] = useState('');
  const tone = f.color && PALETTES[f.color]?.colors; const style = tone ? ({ '--mantine-primary-color-filled': tone[5], '--mantine-primary-color-filled-hover': tone[6] } as CSSProperties) : undefined;
  const frame = (x: ReactNode) => <div className="public" style={style}>{f.logo && <Row gap={9} mb="md" justify={sent || f.closed ? 'center' : undefined}><img src={logo} alt={center?.name ?? ''} height={40} className="logo" /></Row>}{x}</div>;
  if (f.closed) return frame(<Stack ta="center" gap="xs"><Text component="h1" m={0} fw={700} size="xl">{f.title}</Text><Text>{f.closed}</Text>{center?.channel && <Button component="a" href={center.channel} target="_blank" rel="noreferrer" size="md" mt="sm" variant="default" leftSection={<IconBrandTelegram size={19} />}>Telegram kanalimiz</Button>}</Stack>);
  if (sent) return frame(<Stack align="center" ta="center" gap="sm" role="status"><IconCircleCheck size={52} color="var(--mantine-color-green-6)" /><Text component="h1" m={0} fw={700} size="xl" lh={1.25}>{f.done.title}</Text>{f.done.text && <Text style={{ whiteSpace: 'pre-line' }}>{f.done.text}</Text>}
    {f.done.url && <Button component="a" href={f.done.url} target="_blank" rel="noreferrer" fullWidth size="md">Davom etish</Button>}
    {f.done.channel && center?.channel && <Button component="a" href={center.channel} target="_blank" rel="noreferrer" fullWidth size="md" variant={f.done.url ? 'default' : 'filled'} leftSection={<IconBrandTelegram size={19} />}>Kanalga a'zo bo'lish</Button>}
    {!send && <Button variant="default" size="xs" onClick={() => { setSent(false); setV({}); setAt(0); }}>Boshidan ko'rish</Button>}</Stack>);
  const qs = shown(f.qs, v); const all: Question[][] = [[]]; for (const q of qs) q.kind === Ask.step ? all.push([q]) : all.at(-1)!.push(q);
  const pages = all.filter((p) => p.some((q) => q.kind !== Ask.step)); const i = Math.min(at, Math.max(0, pages.length - 1)); const page = pages[i] ?? []; const last = i >= pages.length - 1;
  async function next() {
    const wrong = Object.fromEntries(page.map((q) => [q.id, problem(q, v[q.id] ?? NONE)]).filter(([, e]) => e)) as Record<string, string>; setBad(wrong); setFail('');
    if (Object.keys(wrong).length) return void setTimeout(() => box.current?.querySelector<HTMLElement>('[aria-invalid="true"], [data-error] button, [data-error] input')?.focus());
    if (!last) { setAt(i + 1); return box.current?.scrollIntoView({ block: 'start' }); }
    if (!send) return setSent(true);
    setBusy(true);
    try { await send(qs.filter((q) => v[q.id]).map((q) => ({ id: q.id, values: v[q.id].values, other: v[q.id].other ?? '' }))); setSent(true); } catch (e) { setFail((e as Error).message); } finally { setBusy(false); }
  }
  return frame(
    <form ref={box} noValidate onSubmit={(e) => { e.preventDefault(); if (!busy) next(); }}><Stack>
      {i === 0 && <div><Text component="h1" m={0} fw={700} fz={24} lh={1.25}>{f.title || 'Forma sarlavhasi'}</Text>{f.text && <Text mt={6} style={{ whiteSpace: 'pre-line' }}>{f.text}</Text>}</div>}
      {pages.length > 1 && <div><Text size="sm" c="dimmed" mb={4}>{i + 1}-sahifa, jami {pages.length}</Text><Progress value={((i + 1) / pages.length) * 100} color={tone ? tone[5] : undefined} aria-label="Qancha to'ldirildi" /></div>}
      {page[0]?.kind === Ask.step && <Text fw={700} size="lg">{page[0].label}</Text>}
      {page.map((q) => <Field key={q.id} q={q} a={v[q.id] ?? NONE} error={bad[q.id]} put={(a) => { setV({ ...v, [q.id]: a }); if (bad[q.id]) { const { [q.id]: _, ...rest } = bad; setBad(rest); } }} />)}
      <Fail text={fail} />
      <Row grow wrap="nowrap">{i > 0 && <Button variant="default" size="md" onClick={() => { setBad({}); setAt(i - 1); }}>Orqaga</Button>}<Button type="submit" size="md" loading={busy}>{last ? f.button || 'Yuborish' : 'Davom etish'}</Button></Row>
    </Stack></form>,
  );
}

/** /f/<nom>?manba=3&reklama=qish */
export function FormOpen() {
  const { slug = '' } = useParams(); const q = new URLSearchParams(useLocation().search); const form = useOpenForm(slug, { query: { staleTime: Infinity, refetchOnWindowFocus: false } });
  useEffect(() => { if (form.data) document.title = form.data.title; }, [form.data]);
  return (
    <main className="open">
      {form.data ? <FormView form={form.data} send={(replies) => sendForm({ slug, source: Number(q.get('manba')) || null, ad: q.get('reklama') ?? '', replies })} />
        : form.error ? <div className="public"><Stack ta="center" gap="xs"><Text component="h1" m={0} fw={700} size="xl">Forma ochilmadi</Text><Text>{form.error.message === 'Topilmadi' ? "Havola eskirgan yoki noto'g'ri." : form.error.message}</Text><Button variant="default" onClick={() => form.refetch()}>Qayta urinish</Button></Stack></div>
          : <Middle h="60dvh"><Loader aria-label="Yuklanmoqda" /></Middle>}
    </main>
  );
}
