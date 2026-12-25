import { Badge, Button, SimpleGrid, Text } from '@mantine/core';
import { IconDeviceDesktop, IconDeviceMobile, IconDevices, IconUserCircle } from '@tabler/icons-react';
import { useState } from 'react';
import { endOthers, endSession, useMySessions } from '../api.gen';
import { deviceName, phoneText, useMine, useSave, when } from '../lib';
import { Card, Face, Fail, Head, Line, Load, Sheet } from '../ui';
import { PasswordForm } from './Login';

export function Profile() {
  const { me } = useMine(); const open = useMySessions(); const save = useSave(); const [change, setChange] = useState(false);
  return (
    <>
      <Head title="Profilim" />
      <SimpleGrid cols={{ base: 1, lg: 2 }} style={{ alignItems: 'start' }}>
        <Card icon={IconUserCircle} title="Men">
          <Line left={<Face name={me.name} size={48} />} title={me.name} sub={<>{me.role}<br />{phoneText(me.phone)}</>} />
          {me.password ? <Button variant="default" mt="md" onClick={() => setChange(true)}>Parolni almashtirish</Button> : <Text size="sm" c="dimmed" mt="md">Telegram bot orqali parolsiz kirasiz</Text>}
        </Card>
        <Card icon={IconDevices} title="Kirgan qurilmalarim" hint="Tanimagan qurilma bo'lsa, darrov chiqaring va parolni almashtiring">
          <Fail text={save.error} />
          <Load of={open}>{(list) => (
            <>
              {list.map((s) => {
                const I = /iPhone|Android|iPad/.test(s.agent) ? IconDeviceMobile : IconDeviceDesktop;
                return <Line key={s.id} left={<I size={24} stroke={1.6} />} title={deviceName(s.agent)} sub={<>Kirgan: {when(s.at)}<br />IP {s.ip}</>} right={s.current ? <Badge variant="light" color="green" tt="none">Shu qurilma</Badge> : <Button size="xs" variant="default" onClick={() => save.run(() => endSession(s.id), 'Qurilma chiqarildi')}>Chiqarish</Button>} />;
              })}
              {list.length > 1 && <Button variant="default" mt="md" loading={save.busy} onClick={() => save.run(endOthers, 'Boshqa qurilmalar chiqarildi')}>Boshqa hamma qurilmadan chiqish</Button>}
              {list.length === 1 && <Text size="sm" c="dimmed">Boshqa ochiq qurilma yo'q</Text>}
            </>
          )}</Load>
        </Card>
      </SimpleGrid>
      <Sheet opened={change} onClose={() => setChange(false)} title="Parolni almashtirish"><PasswordForm done={() => setChange(false)} /></Sheet>
    </>
  );
}
