// bun src/lib.check.ts
import assert from 'node:assert/strict';
import { readRows } from './excel';
import { addMonths, monthText, share, addDays, daysText, dayText, deviceName, digits, lasts, later, mondayOf, nearDay, newPassword, num, phoneText, today, weekday, when } from './lib';

const now = Date.parse('2026-12-23T20:30:00Z'); // Toshkentda 24-dekabr 01:30
assert.equal(when('2026-12-23T19:05:00Z', now), 'bugun, 00:05');
assert.equal(when('2026-12-23T18:59:00Z', now), 'kecha, 23:59');
assert.equal(when('2026-12-01T04:00:00Z', now), '1-dekabr, 09:00');
assert.equal(when('2025-12-31T19:00:00Z', now), '1-yanvar, 00:00');
assert.equal(when('2025-06-01T04:00:00Z', now), '1-iyun 2025, 09:00');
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
assert.equal(dayText('2027-01-05', '2026'), '5-yanvar 2027');
assert.equal(nearDay('2026-12-25', '2026-12-24'), 'Ertaga');
assert.equal(nearDay('2026-12-28', '2026-12-24'), '28-dekabr, du');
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
console.log('lib: hammasi joyida');
