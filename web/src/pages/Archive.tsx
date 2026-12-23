import { Button, Stack } from '@mantine/core';
import { IconArrowBackUp } from '@tabler/icons-react';
import { archiveBranch, archiveItem, archiveRole, archiveStaff, useBranches, useLists, usePeople, useRoles } from '../api.gen';
import { useMine, useSave } from '../lib';
import { Card, Empty, Fail, Head, Line } from '../ui';
import { LISTS } from './Settings';

/** Hech narsa o'chirilmaydi: arxivlangani shu yerdan qaytariladi. */
export default function Archive() {
  const { me } = useMine(); const save = useSave(); const mine = { query: { enabled: me.owner } };
  const people = usePeople(mine); const roles = useRoles(mine); const branches = useBranches(); const lists = useLists();
  const gone = <T extends { archived: boolean }>(q: { data?: T[] }) => (q.data ?? []).filter((x) => x.archived);
  const groups = [
    { title: 'Xodimlar', rows: gone(people).map((x) => ({ ...x, back: archiveStaff, sub: undefined })) },
    { title: 'Rollar', rows: gone(roles).map((x) => ({ ...x, back: archiveRole, sub: undefined })) },
    { title: 'Filiallar', rows: gone(branches).map((x) => ({ ...x, back: archiveBranch, sub: x.address })) },
    { title: "Ro'yxatlar", rows: gone(lists).map((x) => ({ ...x, back: archiveItem, sub: LISTS[x.list].label })) },
  ].filter((g) => g.rows.length);
  const error = [people, roles, branches, lists].find((q) => q.error)?.error;
  return (
    <>
      <Head title="Arxiv" hint="Hech narsa o'chib ketmaydi, xohlagan payt qaytarasiz" />
      <Stack>
        <Fail text={save.error || error?.message} />
        {!groups.length && !error && <Card><Empty>Arxiv bo'sh</Empty></Card>}
        {groups.map((g) => <Card key={g.title} title={g.title}>{g.rows.map((x) => <Line key={x.id} title={x.name} sub={x.sub} right={<Button size="xs" variant="default" leftSection={<IconArrowBackUp size={16} />} aria-label={`${x.name}: qaytarish`} disabled={save.busy} onClick={() => save.run(() => x.back(x.id, { archived: false }), `${x.name} qaytarildi`)}>Qaytarish</Button>} />)}</Card>)}
      </Stack>
    </>
  );
}
