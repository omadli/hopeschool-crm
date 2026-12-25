// Darsdan lavhalar: avval saqlanadi. Ruxsati bor odam ota-onalarga yuboradi, ruxsati yo'qniki administratorga boradi.
import { Badge, Button, FileButton, Group as Row, Loader, Progress, Stack, Text, Textarea } from '@mantine/core';
import { notifications } from '@mantine/notifications';
import { useQuery as useFetch, useQueryClient } from '@tanstack/react-query';
import { IconAlertCircle, IconCircleCheck, IconDeviceFloppy, IconPhotoPlus, IconSend, IconVideo, IconX } from '@tabler/icons-react';
import { useState } from 'react';
import { addPart, addShot, type AlbumRow, type GroupRow, letterReach, removeShot, saveAlbum, sendAlbum, type ShotRow, useShots } from '../api.gen';
import { HttpError } from '../http';
import { useMine, useSave, when } from '../lib';
import { shrink } from '../photo';
import { Fail, Form, Load, Sheet } from '../ui';

/** Serverdagi bilan bir xil: bo'lak va Telegram botining chegarasi. */
const PART = 900_000; const LIMIT = 50_000_000; const MOST = 10;

/** Videoning o'lchami, uzunligi va birinchi kadri. Brauzer ocholmasa, muqovasiz ketadi. */
async function look(file: File) {
  const v = document.createElement('video'); const url = URL.createObjectURL(file); const none = { width: 0, height: 0, secs: 0, cover: null as Blob | null };
  try {
    v.muted = true; v.playsInline = true; v.preload = 'auto'; v.src = url;
    const ready = (name: string) => new Promise<void>((yes, no) => { v.addEventListener(name, () => yes(), { once: true }); v.addEventListener('error', no, { once: true }); setTimeout(no, 8000); });
    await ready('loadeddata'); const move = ready('seeked'); v.currentTime = Math.min(1, v.duration / 2); await move;
    const k = Math.min(1, 320 / Math.max(v.videoWidth, v.videoHeight)); const c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(v.videoWidth * k)); c.height = Math.max(1, Math.round(v.videoHeight * k)); c.getContext('2d')!.drawImage(v, 0, 0, c.width, c.height);
    return { width: v.videoWidth, height: v.videoHeight, secs: Math.round(v.duration) || 0, cover: await new Promise<Blob | null>((yes) => c.toBlob(yes, 'image/jpeg', 0.8)) };
  } catch { return none; } finally { v.removeAttribute('src'); URL.revokeObjectURL(url); }
}
/** Telefonda internet bir lahza uzilsa, bo'lak qayta ketadi. */
async function part(id: number, n: number, body: Blob) {
  for (let i = 0; ; i++) {
    try { return await addPart(id, n, body); } catch (e) {
      if (i === 4 || !(e instanceof HttpError) || ![0, 429, 502, 503, 504].includes(e.status)) throw e;
      await new Promise((go) => setTimeout(go, 1000 * 2 ** i));
    }
  }
}
async function upload(group: number, day: string, file: File, step: (share: number) => void) {
  const video = !file.type.startsWith('image/');
  if (video && file.size > LIMIT) throw new Error('Video 50 MB dan katta. Qisqaroq qilib oling yoki kesib yuboring');
  const { cover, ...size } = video ? await look(file) : { width: 0, height: 0, secs: 0, cover: null };
  const data = video ? file : await shrink(file); const count = Math.ceil(data.size / PART);
  const id = await addShot(group, { video, size: data.size, ...size }, { day });
  try {
    if (cover) await part(id, 0, cover);
    for (let n = 1; n <= count; n++) { await part(id, n, data.slice((n - 1) * PART, n * PART)); step(n / count); }
  } catch (e) { await removeShot(id).catch(() => {}); throw e; }
}

const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
function Tile({ x, n, onRemove }: { x: ShotRow; n: number; onRemove?: () => void }) {
  const [open, setOpen] = useState(false); const name = `${n}-${x.video ? 'video' : 'rasm'}`;
  return (
    <div className="photo shot">
      <div className="shot-in">
        {x.thumb ? (x.ready && !x.video ? <button type="button" aria-label={`${name}ni kattalashtirish`} onClick={() => setOpen(true)}><img src={`/api/shots/${x.id}`} alt="" loading="lazy" /></button> : <img src={`/api/shots/${x.id}`} alt={name} loading="lazy" />) : x.video && <IconVideo size={28} stroke={1.5} />}
        {x.error ? <span className="shot-mark"><IconAlertCircle size={16} />Ketmadi</span> : !x.ready ? <span className="shot-mark"><Loader size={12} color="white" />Yuklanyapti</span> : x.video && <span className="shot-mark"><IconVideo size={14} />{x.secs > 0 && clock(x.secs)}</span>}
      </div>
      {onRemove && <button type="button" className="photo-x" aria-label={`${name}ni olib tashlash`} onClick={onRemove}><IconX size={15} /></button>}
      {open && <Sheet opened size="xl" title={name} onClose={() => setOpen(false)}><img src={`/api/shots/${x.id}?full=true`} alt={name} style={{ display: 'block', width: '100%', borderRadius: 10 }} /></Sheet>}
    </div>
  );
}

function SendSheet({ g, a, note, onClose }: { g: GroupRow; a: AlbumRow; note: string; onClose: () => void }) {
  const save = useSave(); const to = { scope: 'guruhlar' as const, ids: [g.id], side: 'ota' as const };
  const reach = useFetch({ queryKey: ['kimga', to], queryFn: () => letterReach(to) }); const r = reach.data;
  return (
    <Sheet opened onClose={onClose} title="Ota-onalarga yuborilsinmi?">
      <Form save={save} submit={() => save.run(() => sendAlbum(a.id, { note, shots: a.shots.map((x) => x.id) }), 'Lavhalar yuborilyapti', onClose)} label={r?.people ? `${r.people} kishiga yuborish` : 'Yuborish'}>
        <Text size="sm">{g.name} guruhidagi ota-onalarga {a.shots.length} ta lavha botdan boradi. Yuborilgach, qaytarib bo'lmaydi.</Text>
        {note && <Text size="sm" className="note" style={{ whiteSpace: 'pre-line', overflowWrap: 'anywhere' }}>{note}</Text>}
        <Fail text={reach.error?.message} />
        {r && r.missed.length > 0 && <Text size="sm" className="note">Botga ulanmagani uchun {r.missed.length} o'quvchining ota-onasiga yetmaydi: {r.missed.slice(0, 5).join(', ')}{r.missed.length > 5 && ` va yana ${r.missed.length - 5} ta`}</Text>}
      </Form>
    </Sheet>
  );
}

export function Shots({ g, day }: { g: GroupRow; day: string }) {
  const { me } = useMine(); const save = useSave(); const all = useQueryClient(); const fresh = () => all.invalidateQueries();
  const list = useShots(g.id, { day }, { query: { refetchInterval: (d) => (d.state.data?.some((a) => a.shots.some((x) => !x.ready && !x.error)) ? 3000 : false) } });
  const [step, setStep] = useState<{ n: number; of: number; share: number }>(); const [typed, setTyped] = useState<string>(); const [ask, setAsk] = useState(false);
  const bad = (title: string) => (e: Error) => { notifications.show({ color: 'red', title, message: e.message }); };
  const add = async (picked: File[], have: number) => {
    const files = picked.slice(0, MOST - have); if (files.length < picked.length) notifications.show({ color: 'yellow', message: `Bir marta ${MOST} tagacha yuboriladi, ortiqchasi olinmadi` });
    const stay = (e: BeforeUnloadEvent) => e.preventDefault(); addEventListener('beforeunload', stay);
    // Bittasi o'tmasa ham, qolganlari yuklanadi.
    for (const [i, f] of files.entries()) { const at = (share: number) => setStep({ n: i + 1, of: files.length, share }); at(0); await upload(g.id, day, f, at).catch(bad(f.name)); await fresh(); }
    removeEventListener('beforeunload', stay); setStep(undefined);
  };
  return (
    <Load of={list}>{(albums) => {
      const a = albums.find((x) => !x.sent_at); const shots = a?.shots ?? []; const note = typed ?? a?.note ?? ''; const wait = !!step || shots.some((x) => !x.ready); const saved = !!a?.saved_at && note.trim() === a.note;
      return (
        <Stack gap="md">
          <Text size="sm" c="dimmed">{me.shares ? 'Rasm yoki video qo\'shib, saqlang. Ota-onalarga faqat "Ota-onalarga yuborish"ni bossangiz boradi.' : 'Rasm yoki video qo\'shib, "Saqlash"ni bosing. Administrator ko\'rib chiqib, ota-onalarga yuboradi.'} Bitta video 50 MB gacha.</Text>
          {shots.length > 0 && <Row gap={12}>{shots.map((x, i) => <Tile key={x.id} x={x} n={i + 1} onRemove={step ? undefined : () => { removeShot(x.id).then(fresh, bad("O'chirilmadi")); }} />)}</Row>}
          {step && <div><Text size="sm" mb={6}>Yuklanyapti: {step.n} / {step.of}. Sahifani yopmang</Text><Progress value={step.share * 100} aria-label="Yuklanish" /></div>}
          {a && shots.length > 0 && <Textarea label="Izoh" description="Ixtiyoriy, lavhalar tagida boradi" placeholder="Masalan: Bugun yangi mavzuni o'yin orqali o'tdik" autosize minRows={2} maxLength={600} value={note} onChange={(e) => setTyped(e.currentTarget.value)} />}
          {a && shots.length > 0 && !step && (saved
            ? <Row gap={8} wrap="nowrap" className="note"><IconCircleCheck size={20} color="var(--mantine-color-green-6)" style={{ flex: 'none' }} /><Text size="sm">{me.shares ? `${a.who} saqlagan. Ota-onalarga hali yuborilmagan` : "Saqlandi. Administrator ko'rib chiqib, ota-onalarga yuboradi"}</Text></Row>
            : <Text size="sm" fw={600} c="orange.8">Hali saqlanmagan</Text>)}
          <Row gap="sm">
            {shots.length < MOST && <FileButton multiple accept="image/*,video/mp4,video/quicktime" onChange={(f) => { if (f.length) void add(f, shots.length); }}>{(p) => <Button {...p} variant={shots.length ? 'default' : 'filled'} loading={!!step} leftSection={<IconPhotoPlus size={18} />}>Rasm yoki video qo'shish</Button>}</FileButton>}
            {a && shots.length > 0 && !saved && <Button variant={me.shares ? 'default' : 'filled'} loading={save.busy} disabled={!!step || shots.some((x) => x.error)} leftSection={<IconDeviceFloppy size={18} />} onClick={() => save.run(() => saveAlbum(a.id, { note, shots: shots.map((x) => x.id) }), 'Lavhalar saqlandi', () => setTyped(undefined))}>Saqlash</Button>}
            {me.shares && shots.length > 0 && <Button disabled={wait} leftSection={<IconSend size={18} />} onClick={() => setAsk(true)}>Ota-onalarga yuborish</Button>}
          </Row>
          {!step && shots.some((x) => !x.ready && !x.error) && <Text size="sm" c="dimmed">Telegram'ga yuklanyapti. Internet uzilib, fayl shu holatda qolib ketsa, uni olib tashlab qayta qo'shing.</Text>}
          {me.shares && saved && a.who !== me.name && shots.some((x) => x.video) && <Text size="sm" c="dimmed">Videoni ko'rish uchun botga kelgan xabarni oching.</Text>}
          <Fail text={save.error || shots.find((x) => x.error)?.error} />
          {albums.filter((x) => x.sent_at).map((x) => (
            <div key={x.id} className="note">
              <Row justify="space-between" gap={8}><Text size="sm" c="dimmed">{x.who}, {when(x.sent_at!)}</Text><Badge variant="light" color="green" tt="none">Yuborilgan</Badge></Row>
              {x.note && <Text size="sm" mt={6} style={{ whiteSpace: 'pre-line', overflowWrap: 'anywhere' }}>{x.note}</Text>}
              <Row gap={12} mt="sm">{x.shots.map((s, i) => <Tile key={s.id} x={s} n={i + 1} />)}</Row>
            </div>))}
          {ask && a && <SendSheet g={g} a={a} note={note.trim()} onClose={() => { setAsk(false); setTyped(undefined); }} />}
        </Stack>
      );
    }}</Load>
  );
}
