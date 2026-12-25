import { ActionIcon, Alert, Avatar, Box, Button, Group as Row, Modal, type ModalProps, Pagination, Paper, Skeleton, Stack, Text, TextInput, ThemeIcon, Title } from '@mantine/core';
import { useMediaQuery } from '@mantine/hooks';
import { type Icon, IconAlertCircle, IconMoodEmpty } from '@tabler/icons-react';
import { type FormEvent, type ReactNode, useEffect, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { digits, mask, useSave } from './lib';

export const usePhone = () => useMediaQuery('(max-width: 48em)', undefined, { getInitialValueInEffect: false });

export function Head({ title, hint, children }: { title: ReactNode; hint?: ReactNode; children?: ReactNode }) {
  return (
    <Row justify="space-between" mb={{ base: 'md', sm: 'lg' }}>
      <div style={{ flex: '1 1 170px', minWidth: 0 }}>
        <Title order={1} size="h2">{title}</Title>
        {hint && <Text size="sm" c="dimmed" mt={2}>{hint}</Text>}
      </div>
      {children && <Row gap="sm" className="acts">{children}</Row>}
    </Row>
  );
}

export function Card({ title, icon: I, hint, right, children }: { title?: ReactNode; icon?: Icon; hint?: ReactNode; right?: ReactNode; children: ReactNode }) {
  return (
    <Paper className="card" p={{ base: 'md', sm: 'lg' }}>
      {title && (
        <Row justify="space-between" align="flex-start" wrap="nowrap" mb="sm">
          <Row gap="sm" wrap="nowrap" align={hint ? 'flex-start' : 'center'} style={{ minWidth: 0 }}>{I && <ThemeIcon variant="light" size={34} radius="md" flex="none"><I size={20} stroke={1.8} /></ThemeIcon>}<div style={{ minWidth: 0 }}><Title order={2} size="h4">{title}</Title>{hint && <Text size="sm" c="dimmed">{hint}</Text>}</div></Row>
          {right && <Box flex="none">{right}</Box>}
        </Row>
      )}
      {children}
    </Paper>
  );
}

export const Line = ({ to, left, title, sub, right }: { to?: string; left?: ReactNode; title: ReactNode; sub?: ReactNode; right?: ReactNode }) => {
  const body = <>
    {left}
    <div style={{ flex: 1, minWidth: 0 }}>
      <Text size="sm" fw={600} component="div" style={{ overflowWrap: 'anywhere' }}>{title}</Text>
      {sub && <Text size="xs" c="dimmed" component="div" style={{ overflowWrap: 'anywhere' }}>{sub}</Text>}
    </div>
    {right && <div style={{ textAlign: 'right', flex: 'none' }}>{right}</div>}
  </>;
  return to ? <Link to={to} className="line">{body}</Link> : <div className="line">{body}</div>;
};

export const Face = ({ name, size = 40 }: { name: string; size?: number }) => <Avatar name={name} color="initials" size={size} radius="xl" alt="" />;
export const IconBtn = ({ label, icon: I, ...p }: { label: string; icon: Icon; onClick: () => void; disabled?: boolean; loading?: boolean }) => (
  <ActionIcon variant="default" size={38} aria-label={label} title={label} {...p}><I size={18} /></ActionIcon>
);
export const Empty = ({ children }: { children: ReactNode }) => (
  <Box ta="center" py="xl"><IconMoodEmpty size={34} stroke={1.4} opacity={0.5} /><Text size="sm" c="dimmed">{children}</Text></Box>
);
export const Pages = ({ total, value, onChange }: { total: number; value: number; onChange: (n: number) => void }) =>
  total > 1 && <Row justify="center" mt="md"><Pagination total={total} value={value} onChange={onChange} /></Row>;

/** So'rov holati: yuklanmoqda, xato yoki ma'lumot. */
export function Load<T>({ of, children }: { of: { data?: T; error: Error | null; refetch: () => unknown }; children: (data: T) => ReactNode }) {
  if (of.data !== undefined) return children(of.data);
  if (of.error) return <Fail text={of.error.message} retry={() => of.refetch()} />;
  return <Stack gap="sm" aria-label="Yuklanmoqda" aria-busy>{[0, 1, 2].map((i) => <Skeleton key={i} h={52} />)}</Stack>;
}
export const Fail = ({ text, retry }: { text?: string; retry?: () => void }) =>
  text ? <Alert color="red" icon={<IconAlertCircle />} role="alert"><Row justify="space-between">{text}{retry && <Button size="xs" variant="default" onClick={retry}>Qayta urinish</Button>}</Row></Alert> : null;

/** Umumiy oyna: telefonda pastdan chiqadi, yopilganda klaviatura fokusi o'z joyiga qaytadi. */
export function Sheet({ title, children, ...p }: ModalProps & { title: ReactNode }) {
  const [from] = useState(() => document.activeElement as HTMLElement | null);
  useEffect(() => () => { setTimeout(() => { if (from?.isConnected) from.focus({ preventScroll: true }); }); }, [from]);
  return <Modal size="md" radius="lg" centered className="sheet" title={<Text fw={700} size="lg" style={{ overflowWrap: 'anywhere' }}>{title}</Text>} {...p}>{children}</Modal>;
}
/** Arxivlashdan oldin nima bo'lishini aytadi. */
export function Ask({ name, text, run, onClose, onDone }: { name: string; text: string; run: () => Promise<unknown>; onClose: () => void; onDone?: () => void }) {
  const save = useSave();
  return (
    <Sheet opened onClose={onClose} title={`${name}: arxivga solinsinmi?`}>
      <Stack><Text size="sm">{text}</Text><Fail text={save.error} /><Row grow><Button variant="default" onClick={onClose}>Yo'q</Button><Button loading={save.busy} onClick={() => save.run(run, `${name} arxivga solindi`, () => { onClose(); onDone?.(); })}>Arxivga solish</Button></Row></Stack>
    </Sheet>
  );
}
/** Oynadagi forma: xato matni va doim ko'rinib turadigan saqlash tugmasi. */
export function Form({ save, submit, label = 'Saqlash', hide, children }: { save: ReturnType<typeof useSave>; submit: () => void; label?: string; hide?: boolean; children: ReactNode }) {
  return (
    <form noValidate onSubmit={(e: FormEvent) => { e.preventDefault(); if (!save.busy) submit(); }}>
      <Stack>
        {children}
        <Fail text={save.error} />
        <div className="stick" hidden={hide}><Button type="submit" size="md" fullWidth loading={save.busy}>{label}</Button></div>
      </Stack>
    </form>
  );
}

type PhoneProps = { value: string; onChange: (d: string) => void; label: string; error?: ReactNode; size?: string; autoFocus?: boolean; autoComplete?: string; withAsterisk?: boolean };
export const Phone = ({ value, onChange, ...p }: PhoneProps) => (
  <TextInput {...p} data-autofocus={p.autoFocus} type="tel" inputMode="tel" leftSection="+998" leftSectionWidth="calc(var(--input-padding) + 4.6ch)" classNames={{ wrapper: 'phone' }} placeholder="90 123 45 67" value={mask(value)} onChange={(e) => onChange(digits(e.currentTarget.value))} />
);

/** Filtrlar manzilda turadi: sahifa yangilansa ham, havola yuborilsa ham saqlanadi. Hozirgi manzildan o'qiladi: kechikkan qidiruv keyingi bosishni o'chirib yubormaydi. */
export function useQuery() {
  const [q, setQ] = useSearchParams();
  const put = (p: Record<string, string | null | undefined>) => { const now = new URLSearchParams(location.search); for (const [k, v] of Object.entries(p)) if (v) now.set(k, v); else now.delete(k); setQ(now, { replace: true }); };
  return { get: (k: string) => q.get(k) ?? undefined, put, page: Math.max(1, Number(q.get('sahifa')) || 1) };
}
/** Yozib bo'lguncha kutadi: har harfga so'rov ketmaydi. */
export function Search({ placeholder }: { placeholder: string }) {
  const { get, put } = useQuery(); const [text, setText] = useState(get('q') ?? '');
  useEffect(() => { if (text === (get('q') ?? '')) return; const t = setTimeout(() => put({ q: text, sahifa: null }), 300); return () => clearTimeout(t); }, [text]);
  return <TextInput flex="1 1 220px" maw={{ sm: 340 }} aria-label="Qidiruv" placeholder={placeholder} value={text} onChange={(e) => setText(e.currentTarget.value)} />;
}
