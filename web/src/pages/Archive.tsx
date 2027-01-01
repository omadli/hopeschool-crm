import { ActionIcon, Button, Group as Row, Stack, Text } from '@mantine/core';
import { IconArrowBackUp, IconTrash } from '@tabler/icons-react';
import { archiveBranch, archiveCourse, archiveGroup, archiveHoliday, archiveItem, archiveLead, archiveRole, archiveStaff, archiveStudent, erase, Thing, useBranches, useCourses, useGroups, useHolidays, useLeads, useLists, usePeople, useRoles, useStudents } from '../api.gen';
import { useState } from 'react';
import { dayText, today, useMine, useSave } from '../lib';
import { Card, Empty, Fail, Head, Line, Pages, Sheet, useQuery } from '../ui';
import { LISTS } from './Settings';

/** Arxivlangani shu yerdan qaytariladi. Xato kiritilganini faqat rahbar butunlay o'chiradi. */
export default function Archive() {
  const { me, can, settings } = useMine(); const save = useSave(); const [doomed, setDoomed] = useState<{ what: Thing; id: number; name: string }>(); const q = useQuery(); const mine = { query: { enabled: me.owner } }; const set = { query: { enabled: settings } }; const may = (area: 'oquvchilar' | 'guruhlar' | 'lidlar') => ({ query: { enabled: can('arxiv') && can(area, 2) } });
  const kids = useStudents({ archived: true, page: q.page }, may('oquvchilar')); const leads = useLeads({ archived: true, page: Number(q.get('lidlar')) || 1 }, may('lidlar')); const classes = useGroups(may('guruhlar')); const courses = useCourses(set); const holidays = useHolidays(set);
  const people = usePeople(mine); const roles = useRoles(mine); const branches = useBranches(set); const lists = useLists(set);
  const gone = <T extends { archived: boolean }>(q: { data?: T[] }) => (q.data ?? []).filter((x) => x.archived);
  const groups = [
    { title: "O'quvchilar", rows: (kids.data?.rows ?? []).map((x) => ({ ...x, what: Thing.oquvchi, back: archiveStudent, sub: x.parent_name })), more: <Pages total={kids.data?.pages ?? 0} value={q.page} onChange={(n) => q.put({ sahifa: String(n) })} /> },
    { title: 'Lidlar', rows: (leads.data?.rows ?? []).map((x) => ({ ...x, what: Thing.lid, back: archiveLead, sub: undefined })), more: <Pages total={leads.data?.pages ?? 0} value={Number(q.get('lidlar')) || 1} onChange={(n) => q.put({ lidlar: String(n) })} /> },
    { title: 'Guruhlar', rows: gone(classes).map((x) => ({ ...x, what: Thing.guruh, back: archiveGroup, sub: x.teacher })) },
    { title: 'Kurslar', rows: gone(courses).map((x) => ({ ...x, what: Thing.kurs, back: archiveCourse, sub: x.note })) },
    { title: 'Bayramlar', rows: gone(holidays).filter((x) => x.to >= today()).map((x) => ({ ...x, what: Thing.bayram, back: archiveHoliday, sub: dayText(x.from) })) },
    { title: 'Xodimlar', rows: gone(people).map((x) => ({ ...x, what: Thing.xodim, back: archiveStaff, sub: undefined })) },
    { title: 'Rollar', rows: gone(roles).map((x) => ({ ...x, what: Thing.rol, back: archiveRole, sub: undefined })) },
    { title: 'Filiallar', rows: gone(branches).map((x) => ({ ...x, what: Thing.filial, back: archiveBranch, sub: x.address })) },
    { title: "Ro'yxatlar", rows: gone(lists).map((x) => ({ ...x, what: Thing.royxat, back: archiveItem, sub: LISTS[x.list].label })) },
  ].filter((g) => g.rows.length);
  const error = [kids, leads, classes, courses, holidays, people, roles, branches, lists].find((q) => q.error)?.error;
  return (
    <>
      <Head title="Arxiv" hint="Arxivdagi narsa xohlagan payt qaytariladi" />
      <Stack>
        <Fail text={(!doomed && save.error) || error?.message} />
        {!groups.length && !error && <Card><Empty>Arxiv bo'sh</Empty></Card>}
        {groups.map((g) => <Card key={g.title} title={g.title}>{g.rows.map((x) => <Line key={x.id} title={x.name} sub={x.sub} right={<Row gap={6} wrap="nowrap"><Button size="xs" variant="default" leftSection={<IconArrowBackUp size={16} />} aria-label={`${x.name}: qaytarish`} disabled={save.busy} onClick={() => save.run(() => x.back(x.id, { archived: false }), `${x.name} qaytarildi`)}>Qaytarish</Button>{me.owner && <ActionIcon variant="default" size={30} c="red.8" aria-label={`${x.name}: butunlay o'chirish`} disabled={save.busy} onClick={() => { save.setError(''); setDoomed({ what: x.what, id: x.id, name: x.name }); }}><IconTrash size={16} /></ActionIcon>}</Row>} />)}{'more' in g && g.more}</Card>)}
      </Stack>
      {doomed && <Sheet opened onClose={() => setDoomed(undefined)} title={`${doomed.name}: butunlay o'chirilsinmi?`}><Stack>
        <Text size="sm">Qaytarib bo'lmaydi. Xato kiritilgan yozuvlar uchun. To'lovi, davomati yoki boshqa tarixi bor yozuv o'chmaydi, arxivda qoladi.</Text>
        <Fail text={save.error} />
        <Row grow><Button variant="default" onClick={() => setDoomed(undefined)}>Yo'q</Button><Button color="red.8" loading={save.busy} onClick={() => save.run(() => erase({ what: doomed.what, id: doomed.id }), `${doomed.name} o'chirildi`, () => setDoomed(undefined))}>O'chirish</Button></Row>
      </Stack></Sheet>}
    </>
  );
}
