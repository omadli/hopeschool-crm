// bun src/lib.check.ts
import assert from 'node:assert/strict';
import { deviceName, digits, newPassword, phoneText, when } from './lib';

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
console.log('lib: hammasi joyida');
