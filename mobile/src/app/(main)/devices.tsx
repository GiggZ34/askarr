import { useRouter } from 'expo-router';
import { Fragment, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert } from 'react-native';

import type { Schemas } from '@/api/client';
import { useCreatePairingCode, useDevices, useRenameDevice, useRevokeDevice } from '@/api/hooks';
import { Button, ButtonRow, Divider, Field, LoadError, Loading, Notice, Paragraph, Row, Screen, Section } from '@/components/ui';
import { currentLanguage, errorText } from '@/i18n';
import { CodeCard } from '@/features/access/code-card';
import { profileName } from '@/features/profiles/name';
import { useIsOwner, usePairedSession, useSession } from '@/session/session';

type Device = Schemas['Device'];

export default function DevicesScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const session = usePairedSession();
  const devices = useDevices();
  const owner = useIsOwner();
  const [selected, setSelected] = useState<string | null>(null);

  if (devices.isPending) return <Loading />;
  if (devices.isError) return <LoadError error={devices.error} onRetry={() => void devices.refetch()} />;

  const selectedDevice = devices.data.items.find((device) => device.id === selected);
  const mine = devices.data.items.find((device) => device.current)?.profileId;
  const seen = (device: Device) =>
    device.current
      ? t('devices.thisDevice')
      : t('devices.lastSeen', { date: new Date(device.lastSeenAt).toLocaleDateString(currentLanguage()) });
  return (
    <Screen refreshing={devices.isRefetching} onRefresh={() => void devices.refetch()}>
      <Section title={t('devices.paired')} rows>
        {devices.data.items.map((device, index) => (
          <Fragment key={device.id}>
            {index > 0 ? <Divider /> : null}
            <Row
              icon="phone"
              label={device.name}
              // The owner sees everyone's phones: those of another profile say whose.
              detail={device.profileId === mine ? seen(device) : `${profileName(t, { name: device.profileName })} · ${seen(device)}`}
              value={device.platform === 'ios' ? 'iOS' : 'Android'}
              onPress={() => setSelected(device.id === selected ? null : device.id)}
            />
          </Fragment>
        ))}
      </Section>
      {selectedDevice ? <DeviceActions key={selectedDevice.id} device={selectedDevice} onDone={() => setSelected(null)} /> : null}
      {/* A code makes a phone the owner's: only they create one. */}
      {owner ? <AddDevice serverUrl={session.serverUrl} /> : null}
      <Section rows>
        <Row
          label={t('devices.serverAddress')}
          detail={session.serverUrl}
          mono
          value={t('account.changeAddress')}
          onPress={() => router.push('/address')}
        />
      </Section>
    </Screen>
  );
}

function DeviceActions({ device, onDone }: { device: Device; onDone: () => void }) {
  const { t } = useTranslation();
  const { unpair } = useSession();
  const [name, setName] = useState(device.name);
  const rename = useRenameDevice();
  const revoke = useRevokeDevice();

  const remove = () => {
    Alert.alert(
      t('devices.removeConfirmTitle'),
      device.current ? t('devices.removeSelfBody') : t('devices.removeConfirmBody', { name: device.name }),
      [
        { text: t('common.cancel'), style: 'cancel' },
        {
          text: t('common.remove'),
          style: 'destructive',
          onPress: () =>
            revoke.mutate(device.id, {
              // Removing this phone ends its own access: back to pairing.
              onSuccess: () => (device.current ? void unpair() : onDone()),
            }),
        },
      ],
    );
  };

  return (
    <Section title={device.name}>
      <Field label={t('devices.name')} value={name} onChangeText={setName} autoCapitalize="sentences" maxLength={64} />
      <ButtonRow>
        <Button
          title={t('common.rename')}
          variant="secondary"
          loading={rename.isPending}
          disabled={name.trim() === '' || name.trim() === device.name}
          onPress={() => rename.mutate({ id: device.id, name: name.trim() }, { onSuccess: onDone })}
        />
        <Button title={t('common.remove')} variant="danger" loading={revoke.isPending} onPress={remove} />
      </ButtonRow>
      {rename.isError ? <Notice tone="error">{errorText(t, rename.error)}</Notice> : null}
      {revoke.isError ? <Notice tone="error">{errorText(t, revoke.error)}</Notice> : null}
    </Section>
  );
}

/** Creates a one-time code for another phone, shown as text and as a QR code. */
function AddDevice({ serverUrl }: { serverUrl: string }) {
  const { t } = useTranslation();
  const create = useCreatePairingCode();
  const created = create.data;

  return (
    <Section title={t('devices.addTitle')}>
      {created ? (
        <CodeCard serverUrl={serverUrl} code={created.code} expiresAt={created.expiresAt} intro={t('devices.addIntro')} />
      ) : null}
      <ButtonRow>
        <Button
          title={created ? t('devices.addAnother') : t('devices.add')}
          variant={created ? 'secondary' : 'primary'}
          loading={create.isPending}
          onPress={() => create.mutate()}
        />
      </ButtonRow>
      {create.isError ? <Notice tone="error">{errorText(t, create.error)}</Notice> : null}
    </Section>
  );
}

