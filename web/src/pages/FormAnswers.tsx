// Bitta formaga kelgan javoblar: savol bo'yicha hisobi va Excel.
import { Button, Group as Row, Stack, Text } from '@mantine/core';
import { IconDownload } from '@tabler/icons-react';
import { type FormAnswer, type FormRow, type Question, useFormAnswers } from '../api.gen';
import { toExcel } from '../excel';
import { dayText, phoneText, tally, today } from '../lib';
import { Empty, Load, Sheet } from '../ui';
import { quiet } from './FormView';
import { Bar } from './LeadStats';

const of = (r: FormAnswer, q: Question) => r.answers.find((a) => a.id === q.id);
const counted = (q: Question) => ['radio', 'select', 'checks', 'yesno', 'rate'].includes(q.kind);

export function FormAnswers({ f, onClose }: { f: FormRow; onClose: () => void }) {
  const all = useFormAnswers(f.id); const qs = f.def.qs.filter((q) => !quiet(q));
  const save = (rows: FormAnswer[]) => toExcel(`${f.def.title} javoblari`, ['Sana', 'Reklama', ...qs.map((q) => q.label)], rows.map((r) => [dayText(today(Date.parse(r.at))), r.ad, ...qs.map((q) => { const a = of(r, q); return a && a.kind === 'phone' ? phoneText(a.text) : a?.text; })]));
  return (
    <Sheet opened onClose={onClose} title={f.def.title}><Load of={all}>{(rows) => (!rows.length ? <Empty>Hali hech kim to'ldirmagan</Empty> : (
      <Stack gap="lg">
        <Row justify="space-between"><Text size="sm" c="dimmed">{rows.length} ta javob</Text><Button variant="default" leftSection={<IconDownload size={17} />} onClick={() => save(rows)}>Excel</Button></Row>
        {!qs.some(counted) && <Text size="sm">Bu formada variantli savol yo'q. Hamma javobni Excel'da ko'rasiz.</Text>}
        {qs.filter(counted).map((q) => { const texts = rows.flatMap((r) => of(r, q)?.text ?? []); const sum = q.kind === 'rate' && texts.length ? texts.reduce((s, x) => s + Number(x), 0) / texts.length : 0; return (
          <section key={q.id}><Text fw={600}>{q.label}</Text><Text size="xs" c="dimmed" mb="xs">{texts.length} kishi javob bergan{sum > 0 && `, o'rtacha ${sum.toFixed(1)}`}</Text>
            <Stack gap="sm">{tally(q, texts).map(([name, n]) => <Bar key={name} name={name} n={n} of={texts.length} />)}</Stack></section>); })}
      </Stack>))}</Load></Sheet>
  );
}
