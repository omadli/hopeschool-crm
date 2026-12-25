// Ketma-ket dars qoldirayotganlar: kim, nechta dars, kim bog'landi. O'quvchi darsga kelsa, ro'yxatdan o'zi chiqadi.
import { Button, Group as Row, Select, Stack, Text, Textarea } from '@mantine/core';
import { IconCheck, IconDownload, IconMessage2, IconPhone } from '@tabler/icons-react';
import { useState } from 'react';
import { addContact, type Risk, saveLimit, useRisks } from '../api.gen';
import { dayText, phoneText, useMine, useMyGroups, useSave, when } from '../lib';
import { GroupTag, Streak } from '../study';
import { Card, Empty, Face, Fail, Form, Head, Line, Load, Search, Sheet, useQuery } from '../ui';
import { LetterSheet } from './Letters';

const QUICK = ['Darsga keladi', 'Kasal ekan', "Telefonni ko'tarmadi", "O'qishni to'xtatmoqchi"];
function Contacted({ x, onClose }: { x: Risk; onClose: () => void }) {
  const save = useSave(); const [text, setText] = useState('');
  return (
    <Sheet opened onClose={onClose} title={`${x.name}: bog'lanish`}>
      <Form save={save} submit={() => (text.trim() ? save.run(() => addContact(x.enroll_id, { text }), 'Yozildi', onClose) : save.setError('Natijasini yozing'))}>
        <div><Text size="sm" fw={500} mb={6}>Nima dedi?</Text><Row gap={8}>{QUICK.map((t) => <button key={t} type="button" className="chip" aria-pressed={text === t} onClick={() => setText(t)}>{t}</button>)}</Row></div>
        <Textarea label="Izoh" placeholder="Masalan: dushanbadan keladi" autosize minRows={2} maxLength={1000} value={text} onChange={(e) => setText(e.currentTarget.value)} />
      </Form>
    </Sheet>
  );
}

export default function Risks() {
  const list = useRisks(); const { of } = useMyGroups(); const { me, can, settings } = useMine(); const { get, put } = useQuery(); const save = useSave(); const [act, setAct] = useState<Risk>(); const [letter, setLetter] = useState(false);
  const rows = list.data?.rows ?? []; const holat = get('holat') ?? ''; const guruh = get('guruh'); const text = (get('q') ?? '').toLowerCase().trim();
  const near = rows.filter((x) => (!guruh || x.group_id === Number(guruh)) && x.name.toLowerCase().includes(text)); const shown = near.filter((x) => !holat || (holat === 'boglangan') === !!x.contact);
  const wait = near.filter((x) => !x.contact).length; const groups = [...new Set(rows.map((x) => x.group_id))].map(of).filter((g) => !!g);
  const excel = async () => { const { toExcel } = await import('../excel'); await toExcel('Dars qoldirganlar', ["O'quvchi", 'Guruh', 'Ketma-ket', 'Sababli', 'Oxirgi kelgan', 'Ota-onasi', 'Ota-ona telefoni', "O'quvchi telefoni", "Bog'lanish"], shown.map((x) => [x.name, of(x.group_id)?.name, x.streak, x.excused, x.seen && dayText(x.seen), x.parent_name, x.parent_phone && phoneText(x.parent_phone), x.phone && phoneText(x.phone), x.contact?.text])); };
  return (
    <>
      <Head title="Dars qoldirganlar" hint={list.data && `Ketma-ket ${list.data.limit} va undan ko'p darsga kelmaganlar`}>{can('xabarlar') && shown.length > 0 && <Button variant="default" leftSection={<IconMessage2 size={18} />} onClick={() => setLetter(true)}>Xabar yuborish</Button>}{can('excel') && shown.length > 0 && <Button variant="default" leftSection={<IconDownload size={18} />} onClick={excel}>Excel</Button>}</Head>
      <Stack gap="sm" mb="md">
        <Row gap="sm" align="flex-end">
          <Search placeholder="O'quvchi ismi" />
          {groups.length > 1 && <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="Guruh" placeholder="Guruh" clearable searchable data={groups.map((g) => ({ value: String(g.id), label: g.name }))} value={guruh ?? null} onChange={(v) => put({ guruh: v })} />}
          {settings && list.data && <Select flex="1 1 130px" maw={{ sm: 220 }} aria-label="Nechta darsdan keyin ro'yxatga tushadi" allowDeselect={false} disabled={save.busy} data={Array.from({ length: 10 }, (_, i) => ({ value: String(i + 1), label: `${i + 1} ta darsdan keyin` }))} value={String(list.data.limit)} onChange={(v) => save.run(() => saveLimit({ limit: Number(v) }), 'Saqlandi')} />}
        </Row>
        <div className="pick">{([['', 'Hammasi', near.length], ['kutmoqda', "Bog'lanish kerak", wait], ['boglangan', "Bog'lanilgan", near.length - wait]] as const).map(([k, label, n]) => <button key={k} type="button" className="chip" aria-pressed={holat === k} onClick={() => put({ holat: k })}>{label}<span>{n}</span></button>)}</div>
      </Stack>
      <Fail text={save.error} />
      <Card><Load of={list}>{() => (!shown.length ? <Empty>{rows.length ? 'Topilmadi' : "Ketma-ket dars qoldirayotgan o'quvchi yo'q"}</Empty> : (
        <div className="rows">{shown.map((x) => { const g = of(x.group_id); const tel = x.parent_phone ?? x.phone; return (
          <div key={x.enroll_id} className="risk">
            <Line to={can('oquvchilar') ? `/oquvchilar/${x.student_id}` : undefined} left={<Face name={x.name} size={42} />} title={x.name} right={<Streak n={x.streak} />}
              sub={<Stack gap={3} mt={2}>{g && <GroupTag g={g} />}{g && !me.teacher && <span>{g.teacher}</span>}<span>{x.seen ? `Oxirgi marta ${dayText(x.seen)} kuni kelgan` : 'Hali biror marta kelmagan'}{x.excused ? `, ${x.excused} tasi sababli` : ', hammasi sababsiz'}</span></Stack>} />
            {x.contact && <Text size="sm" mb={8} style={{ overflowWrap: 'anywhere' }}><IconCheck size={15} style={{ verticalAlign: -2 }} /> {x.contact.text} ({x.contact.who}, {when(x.contact.at)})</Text>}
            <Row gap={8}>
              {tel && <Button component="a" href={`tel:+998${tel}`} variant="default" size="sm" leftSection={<IconPhone size={16} />} title={phoneText(tel)}>{x.parent_phone ? 'Ota-onasi' : "O'quvchi"}</Button>}
              {can('oquvchilar', 2) && <Button size="sm" variant={x.contact ? 'default' : 'filled'} onClick={() => setAct(x)}>Bog'landim</Button>}
            </Row>
          </div>); })}</div>
      ))}</Load></Card>
      {letter && <LetterSheet to={{ scope: 'oquvchilar', ids: [...new Set(shown.map((x) => x.student_id))], name: `${new Set(shown.map((x) => x.student_id)).size} ta o'quvchi` }} onClose={() => setLetter(false)} />}
      {act && <Contacted x={act} onClose={() => setAct(undefined)} />}
    </>
  );
}
