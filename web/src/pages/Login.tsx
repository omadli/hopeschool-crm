import { Button, Image, Paper, PasswordInput, Stack, Text, Title } from '@mantine/core';
import { useQueryClient } from '@tanstack/react-query';
import { type FormEvent, type ReactNode, useState } from 'react';
import { changePassword, getMeQueryKey, signIn, useCenter } from '../api.gen';
import { leave, useSave } from '../lib';
import logo from '../logo.png';
import { telegram } from '../telegram';
import { Fail, Form, Phone } from '../ui';

const Gate = ({ title, hint, children }: { title: string; hint: string; children: ReactNode }) => (
  <main className="gate">
    <Paper className="card" p={{ base: 'lg', sm: 32 }} w="100%" maw={400}>
      <Image src={logo} h={72} w="auto" mx="auto" className="logo" alt="Hope School" />
      <Title order={1} size="h3" ta="center" mt="lg">{title}</Title>
      <Text size="sm" c="dimmed" ta="center" mb="lg">{hint}</Text>
      {children}
    </Paper>
  </main>
);

/** Brauzer izi. Olinmasa ham kirishga xalaqit bermaydi, faqat yangi qurilma haqida ogohlantirish uchun. */
async function deviceId() {
  try {
    const { load } = await import('@fingerprintjs/fingerprintjs');
    // monitoring kutubxona egasiga statistika yuboradi, bizga kerak emas.
    return (await (await load({ monitoring: false })).get()).visitorId;
  } catch {
    return undefined;
  }
}

// Faqat demo.hopeschool.uz da: parol yozmasdan, rolni tanlab kiriladi. Haqiqiy tizimda bunday odamlar yo'q.
const DEMO = /^demo\./.test(location.hostname) ? [['Rahbar', '900000001'], ['Qabul xodimi', '900000002'], ["O'qituvchi", '900000011'], ['Ota-ona', '900001001'], ["O'quvchi", '900002001']] : [];

export function Login() {
  const all = useQueryClient(); const center = useCenter().data;
  const [phone, setPhone] = useState(''); const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false); const [error, setError] = useState(telegram.error);
  function submit(e: FormEvent) {
    e.preventDefault();
    if (phone.length < 9) return setError("Raqamni to'liq yozing");
    if (!password) return setError('Parolni yozing');
    enter(phone, password);
  }
  async function enter(phone: string, password: string) {
    setBusy(true); setError('');
    try {
      const me = await signIn({ phone, password, device: await deviceId() });
      // Sessiyasi tugagan boshqa odamning ro'yxatlari qolmasin.
      all.removeQueries({ type: 'inactive' });
      all.setQueryData(getMeQueryKey(), me);
    } catch (x) {
      setError((x as Error).message);
      setBusy(false);
    }
  }
  if (DEMO.length) return (
    <Gate title="Hope School CRM: demo" hint="Kim bo'lib kirasiz? Hamma ma'lumot o'ylab topilgan, istagancha bosib ko'ring.">
      <Stack gap="xs">
        {DEMO.map(([name, tel]) => <Button key={tel} size="md" variant="default" disabled={busy} onClick={() => enter(tel, 'demo-parol-1')}>{name}</Button>)}
        <Fail text={error} />
        <Text size="xs" c="dimmed" ta="center" mt="xs">Demo har kecha tozalanib, yangidan to'ldiriladi.</Text>
      </Stack>
    </Gate>
  );
  return (
    <Gate title={`${center?.name ?? 'Hope School'} CRM`} hint="Telefon raqamingiz bilan kiring">
      <form noValidate onSubmit={submit}><Stack>
        <Phone label="Telefon raqam" size="md" autoFocus autoComplete="username" value={phone} onChange={setPhone} />
        <PasswordInput label="Parol" size="md" autoComplete="current-password" placeholder="Parolingiz" value={password} onChange={(e) => setPassword(e.currentTarget.value)} />
        <Fail text={error} />
        <Button type="submit" size="md" loading={busy}>Kirish</Button>
        <Text size="xs" c="dimmed" ta="center">Parolsiz kirish uchun Telegram botimizga raqamingizni yuboring. Parolni markaz rahbari beradi.</Text>
      </Stack></form>
    </Gate>
  );
}

export function PasswordForm({ first, done }: { first?: boolean; done?: () => void }) {
  const save = useSave(); const [old, setOld] = useState(''); const [fresh, setFresh] = useState(''); const [again, setAgain] = useState('');
  function submit() {
    if (!old) return save.setError(first ? 'Sizga berilgan parolni yozing' : 'Hozirgi parolni yozing');
    if (fresh.length < 8) return save.setError("Yangi parol kamida 8 belgi bo'lsin");
    if (fresh !== again) return save.setError('Yangi parol ikki joyda bir xil emas');
    save.run(() => changePassword({ old, new: fresh }), 'Parol almashtirildi', done);
  }
  return (
    <Form save={save} submit={submit} label="Parolni almashtirish">
      <PasswordInput label={first ? 'Sizga berilgan parol' : 'Hozirgi parol'} autoComplete="current-password" value={old} onChange={(e) => setOld(e.currentTarget.value)} />
      <PasswordInput label="Yangi parol" description="Kamida 8 belgi" autoComplete="new-password" value={fresh} onChange={(e) => setFresh(e.currentTarget.value)} />
      <PasswordInput label="Yangi parol, yana bir marta" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.currentTarget.value)} />
    </Form>
  );
}

export function NewPassword() {
  const save = useSave();
  return (
    <Gate title="O'z parolingizni qo'ying" hint="Vaqtinchalik parolni boshqa odam ham biladi">
      <PasswordForm first />
      <Button variant="default" fullWidth mt="xs" onClick={() => save.run(leave)}>Chiqish</Button>
    </Gate>
  );
}
