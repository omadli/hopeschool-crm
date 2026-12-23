// Rasm: telefonda kamera ochiladi, yuborishdan oldin kichraytiriladi.
import { Button, FileButton, Group as Row } from '@mantine/core';
import { IconCamera, IconPhoto, IconX } from '@tabler/icons-react';
import { useState } from 'react';
import { Sheet, usePhone } from './ui';

/** Server 1 MB gacha qabul qiladi. */
const MOST = 900_000;
/** 5 MB lik surat ~300 KB bo'ladi, joylashuv kabi yashirin ma'lumoti ham tushib qoladi. */
export async function shrink(file: File) {
  const b = await createImageBitmap(file).catch(() => { throw new Error('Bu fayl rasm emas yoki ochilmadi'); });
  for (const [side, quality] of [[1600, 0.82], [1600, 0.6], [1100, 0.6]]) {
    const k = Math.min(1, side / Math.max(b.width, b.height)); const c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(b.width * k)); c.height = Math.max(1, Math.round(b.height * k));
    const x = c.getContext('2d')!; x.fillStyle = '#fff'; x.fillRect(0, 0, c.width, c.height); x.drawImage(b, 0, 0, c.width, c.height);
    const out = await new Promise<Blob | null>((ok) => c.toBlob(ok, 'image/jpeg', quality));
    if (out && out.size <= MOST) return out;
  }
  throw new Error('Rasm juda katta');
}
export function PhotoButtons({ busy, onFiles }: { busy: boolean; onFiles: (f: File[]) => void }) {
  const phone = usePhone();
  return (
    <Row gap={8} grow={phone}>
      {phone && <FileButton accept="image/*" capture="environment" onChange={(f) => f && onFiles([f])}>{(p) => <Button {...p} variant="default" px="xs" loading={busy} leftSection={<IconCamera size={18} />}>Rasmga olish</Button>}</FileButton>}
      <FileButton multiple accept="image/*" onChange={(f) => f.length && onFiles(f)}>{(p) => <Button {...p} variant="default" px="xs" loading={busy} leftSection={<IconPhoto size={18} />}>Rasm yuklash</Button>}</FileButton>
    </Row>
  );
}
export function Photos({ list, base = '/api/photos', onRemove }: { list: number[]; base?: string; onRemove?: (id: number) => void }) {
  const [open, setOpen] = useState<number>(); if (!list.length) return null;
  return (
    <>
      <Row gap={12} mt="sm">{list.map((id, i) => (
        <div key={id} className="photo">
          <button type="button" aria-label={`${i + 1}-rasmni kattalashtirish`} onClick={() => setOpen(id)}><img src={`${base}/${id}`} alt="" loading="lazy" /></button>
          {onRemove && <button type="button" className="photo-x" aria-label={`${i + 1}-rasmni olib tashlash`} onClick={() => onRemove(id)}><IconX size={15} /></button>}
        </div>))}</Row>
      {open && <Sheet opened size="xl" title="Uyga vazifa rasmi" onClose={() => setOpen(undefined)}><img src={`${base}/${open}`} alt="Uyga vazifa rasmi" style={{ display: 'block', width: '100%', borderRadius: 10 }} /></Sheet>}
    </>
  );
}
