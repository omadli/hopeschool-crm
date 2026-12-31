// bun src/lib.check.ts
import assert from 'node:assert/strict';
import { readRows } from './excel';
import { addDays, addMonths, ball, dayText, daysText, deviceName, digits, lasts, later, level, mean, mondayOf, monthText, nearDay, newPassword, num, officialDays, phoneText, share, tally, today, weekday, when } from './lib';

const now = Date.parse('2026-12-23T20:30:00Z'); // Toshkentda 24-dekabr 01:30
assert.equal(when('2026-12-23T19:05:00Z', now), 'bugun, 00:05');
assert.equal(when('2026-12-23T18:59:00Z', now), 'kecha, 23:59');
assert.equal(when('2026-12-01T04:00:00Z', now), '01.12.2026, 09:00');
assert.equal(when('2025-12-31T19:00:00Z', now), '01.01.2026, 00:00');
assert.equal(when('2025-06-01T04:00:00Z', now), '01.06.2025, 09:00');
assert.equal(digits('+998 90 123-45-67'), '901234567');
assert.equal(digits('998 12 34'), '9981234');
assert.equal(phoneText('901234567'), '+998 90 123 45 67');
assert.equal(deviceName('Mozilla/5.0 (Windows NT 10.0) Chrome/140 Safari/537 Edg/140'), 'Edge, Windows kompyuter');
assert.equal(deviceName('Mozilla/5.0 (iPhone; CPU iPhone OS 18 like Mac OS X) Version/18 Safari/604'), 'Safari, iPhone');
assert.equal(deviceName(''), "Noma'lum qurilma");
assert.match(newPassword(), /^[a-z2-9]{5}-[a-z2-9]{5}$/);
assert.equal(today(now), '2026-12-24');
assert.equal(addDays('2026-12-31', 1), '2027-01-01');
assert.equal(addDays('2028-03-01', -1), '2028-02-29');
assert.equal(weekday('2027-03-01'), 1);
assert.equal(mondayOf('2027-03-07'), '2027-03-01');
assert.equal(dayText('2027-01-05'), '05.01.2027');
assert.equal(nearDay('2026-12-25', '2026-12-24'), 'Ertaga');
assert.equal(nearDay('2026-12-28', '2026-12-24'), '28.12.2026, du');
const ahead = officialDays([{ from: '2027-03-20', to: '2027-03-22' }], '2027-01-01');
assert.deepEqual([ahead.length, ahead[0].day, ahead.some((x) => x.name === "Navro'z")], [6, '2027-01-01', false]);
assert.deepEqual(officialDays([], '2026-12-09').slice(0, 2).map((x) => x.day), ['2027-01-01', '2027-03-08']);
assert.equal(daysText([1, 3, 5]), 'Toq kunlar');
assert.equal(daysText([2, 7]), 'Se, Yak');
assert.equal(num(1250000), '1 250 000');
assert.equal(later('09:45', 30), '10:15');
assert.equal(lasts('09:00', '10:30'), 90);
assert.deepEqual(readRows([['Ism-familiya', 'Telefon', 'Ota-onasi', 'Ota-ona telefoni', 'Guruh', "Eski qarz, so'm"], ['Ali', 901234567, null, null, 'Kimyo', '150 000'], [null, null], ['Vali', '+998 90 123', null, null, null, 'yoq']]), [
  { line: 2, name: 'Ali', phone: '901234567', parent_name: '', parent_phone: '', group: 'Kimyo', debt: 150000 },
  { line: 4, name: 'Vali', phone: '+998 90 123', parent_name: '', parent_phone: '', group: '', debt: -1 },
]);
assert.equal(typeof readRows([['Boshqa', 'jadval']]), 'string');
assert.deepEqual([addMonths('2026-12', 1), addMonths('2027-01', -1), addMonths('2026-05', 0), monthText('2027-01')], ['2027-01', '2026-12', '2026-05', 'Yanvar 2027']);
assert.equal(share([{ came: 'keldi' }, { came: 'kechikdi' }, { came: 'kelmadi' }, { came: null }]), 67);
assert.equal(share([{}]), undefined);
const marks = (...x: [number | null, number][]) => x.map(([grade, out_of]) => ({ grade, out_of }));
assert.deepEqual([mean(marks([5, 5], [4, 5], [null, 5])).text, mean(marks([8, 10], [9, 10])).text, mean(marks([5, 5], [50, 100])).text, mean([]).text], ['4.5', '8.5 / 10', '75%', '–']);
assert.deepEqual(marks([3, 5], [86, 100], [7, 10], [0, 10]).map(level), [3, 5, 3, 2]);
assert.deepEqual(marks([4, 5], [0, 10]).map(ball), ['4', '0 / 10']);
console.log('lib: hammasi joyida');

// Forma javoblari: variant nomida vergul bo'lsa ham to'g'ri sanaladi
const picks = { kind: 'checks', opts: [{ name: 'Ingliz' }, { name: 'Ingliz, IELTS' }, { name: 'Kimyo' }] };
assert.deepEqual(tally(picks, ['Ingliz, IELTS, Kimyo', 'Ingliz', 'Kimyo, chizmachilik']), [['Kimyo', 2], ['Ingliz, IELTS', 1], ['Ingliz', 1], ['Boshqa', 1]]);
assert.deepEqual(tally({ kind: 'rate', opts: [] }, ['5', '4', '5']), [['5 yulduz', 2], ['4 yulduz', 1]]);
