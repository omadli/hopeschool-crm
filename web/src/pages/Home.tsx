import { SimpleGrid, Text, ThemeIcon } from '@mantine/core';
import { IconCheck, IconChevronRight } from '@tabler/icons-react';
import { Link } from 'react-router';
import { useBranches, useCenter, usePeople } from '../api.gen';
import { useMine } from '../lib';
import { Card, Head } from '../ui';

/** Tizimni ishga tushirish: bajarilgani o'zi belgilanadi, hammasi bo'lsa ro'yxat yo'qoladi. */
function Start() {
  const { me } = useMine(); const center = useCenter().data; const branches = useBranches().data; const people = usePeople({ query: { enabled: me.owner } }).data;
  if (!center || !branches || (me.owner && !people)) return null;
  const steps = [
    { to: '/sozlamalar', done: !!center.phone, title: "Markaz ma'lumotini to'ldiring", text: 'Telefon, ish vaqti, Telegram kanal va guruh' },
    { to: '/sozlamalar?bolim=filial', done: branches.some((b) => !b.archived), title: "Filiallarni qo'shing", text: "Nomi, manzili va xaritadagi joyi" },
    ...(me.owner ? [{ to: '/xodimlar', done: people!.filter((p) => !p.archived).length > 1, title: "Xodimlarni qo'shing", text: "Har kimga o'z roli va paroli beriladi" }] : []),
  ];
  const left = steps.filter((s) => !s.done).length;
  if (!left) return null;
  return (
    <Card title="Boshlash uchun" hint={`${left} ta ish qoldi`}>
      {steps.map((s) => (
        <Link key={s.to} to={s.to} className="rowlink">
          <ThemeIcon variant={s.done ? 'filled' : 'default'} color="green" radius="xl" size={30}>{s.done && <IconCheck size={17} aria-label="Bajarildi" />}</ThemeIcon>
          <div style={{ flex: 1 }}><Text size="sm" fw={600} td={s.done ? 'line-through' : undefined}>{s.title}</Text><Text size="xs" c="dimmed">{s.text}</Text></div>
          <IconChevronRight size={18} />
        </Link>
      ))}
    </Card>
  );
}

export function Home() {
  const { me, settings } = useMine(); const branch = useBranches().data?.find((b) => b.id === me.branch_id);
  return (
    <>
      <Head title={`Salom, ${me.name.split(' ')[0]}!`} hint={[me.role, branch?.name].filter(Boolean).join(', ')} />
      <SimpleGrid cols={{ base: 1, lg: 2 }}>
        {settings && <Start />}
        <Card title="Tizim qurilmoqda" hint="Bo'limlar tayyor bo'lgani sari shu menyuga qo'shiladi">
          <Text size="sm">Navbatdagisi: o'quvchilar, guruhlar, jadval va dars ko'chirish.</Text>
        </Card>
      </SimpleGrid>
    </>
  );
}
