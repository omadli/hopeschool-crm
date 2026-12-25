import { Button, Stack } from '@mantine/core';
import { IconArrowBackUp } from '@tabler/icons-react';
import { archiveBranch, archiveCourse, archiveGroup, archiveHoliday, archiveItem, archiveLead, archiveRole, archiveStaff, archiveStudent, useBranches, useCourses, useGroups, useHolidays, useLeads, useLists, usePeople, useRoles, useStudents } from '../api.gen';
import { dayText, today, useMine, useSave } from '../lib';
import { Card, Empty, Fail, Head, Line, Pages, useQuery } from '../ui';
import { LISTS } from './Settings';

/** Hech narsa o'chirilmaydi: arxivlangani shu yerdan qaytariladi. */
export default function Archive() {
  const { me, can, settings } = useMine(); const save = useSave(); const q = useQuery(); const mine = { query: { enabled: me.owner } }; const set = { query: { enabled: settings } }; const may = (area: 'oquvchilar' | 'guruhlar' | 'lidlar') => ({ query: { enabled: can('arxiv') && can(area, 2) } });
  const kids = useStudents({ archived: true, page: q.page }, may('oquvchilar')); const leads = useLeads({ archived: true, page: Number(q.get('lidlar')) || 1 }, may('lidlar')); const classes = useGroups(may('guruhlar')); const courses = useCourses(set); const holidays = useHolidays(set);
  const people = usePeople(mine); const roles = useRoles(mine); const branches = useBranches(set); const lists = useLists(set);
  const gone = <T extends { archived: boolean }>(q: { data?: T[] }) => (q.data ?? []).filter((x) => x.archived);
  const groups = [
    { title: "O'quvchilar", rows: (kids.data?.rows ?? []).map((x) => ({ ...x, back: archiveStudent, sub: x.parent_name })), more: <Pages total={kids.data?.pages ?? 0} value={q.page} onChange={(n) => q.put({ sahifa: String(n) })} /> },
    { title: 'Lidlar', rows: (leads.data?.rows ?? []).map((x) => ({ ...x, back: archiveLead, sub: undefined })), more: <Pages total={leads.data?.pages ?? 0} value={Number(q.get('lidlar')) || 1} onChange={(n) => q.put({ lidlar: String(n) })} /> },
    { title: 'Guruhlar', rows: gone(classes).map((x) => ({ ...x, back: archiveGroup, sub: x.teacher })) },
    { title: 'Kurslar', rows: gone(courses).map((x) => ({ ...x, back: archiveCourse, sub: x.note })) },
    { title: 'Bayramlar', rows: gone(holidays).filter((x) => x.to >= today()).map((x) => ({ ...x, back: archiveHoliday, sub: dayText(x.from) })) },
    { title: 'Xodimlar', rows: gone(people).map((x) => ({ ...x, back: archiveStaff, sub: undefined })) },
    { title: 'Rollar', rows: gone(roles).map((x) => ({ ...x, back: archiveRole, sub: undefined })) },
    { title: 'Filiallar', rows: gone(branches).map((x) => ({ ...x, back: archiveBranch, sub: x.address })) },
    { title: "Ro'yxatlar", rows: gone(lists).map((x) => ({ ...x, back: archiveItem, sub: LISTS[x.list].label })) },
  ].filter((g) => g.rows.length);
  const error = [kids, leads, classes, courses, holidays, people, roles, branches, lists].find((q) => q.error)?.error;
  return (
    <>
      <Head title="Arxiv" hint="Hech narsa o'chib ketmaydi, xohlagan payt qaytarasiz" />
      <Stack>
        <Fail text={save.error || error?.message} />
        {!groups.length && !error && <Card><Empty>Arxiv bo'sh</Empty></Card>}
        {groups.map((g) => <Card key={g.title} title={g.title}>{g.rows.map((x) => <Line key={x.id} title={x.name} sub={x.sub} right={<Button size="xs" variant="default" leftSection={<IconArrowBackUp size={16} />} aria-label={`${x.name}: qaytarish`} disabled={save.busy} onClick={() => save.run(() => x.back(x.id, { archived: false }), `${x.name} qaytarildi`)}>Qaytarish</Button>} />)}{'more' in g && g.more}</Card>)}
      </Stack>
    </>
  );
}
