import { useRouter } from 'expo-router';
import { Fragment, useState } from 'react';
import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { Alert } from 'react-native';

import type { Schemas } from '@/api/client';
import { PROVIDERS, useProfiles, useServerStatus, useSetProfileOwnersOwn, useSetProfileRemoved } from '@/api/hooks';
import {
  Button,
  ButtonRow,
  Divider,
  LoadError,
  Loading,
  Notice,
  Row,
  Screen,
  Section,
  Toggle,
} from '@/components/ui';
import { profileName } from '@/features/profiles/name';
import { errorText } from '@/i18n';

type Profile = Schemas['ProfileEntry'];

/** A member who has no phone yet: they were given a code and have not used it. */
function invited(profile: Profile): boolean {
  return profile.role === 'member' && !profile.removed && profile.devices === 0;
}

/** What a profile's line says under its name. */
function detail(t: TFunction, profile: Profile): string {
  if (profile.removed) return t('profiles.removed');
  if (profile.role === 'owner') return t('profiles.owner');
  if (invited(profile)) return t('profiles.pending');
  const parts = [
    ...(profile.ownersOwn ? [t('profiles.yours')] : []),
    t('profiles.devices', { count: profile.devices }),
    ...(profile.jellyfin ? [t('profiles.jellyfin', { name: profile.jellyfin })] : []),
  ];
  return parts.join(' · ');
}

/** The people of the installation, for the owner: who joined, who is invited, who may no longer. */
export default function ProfilesScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const profiles = useProfiles();
  const [selected, setSelected] = useState<string | null>(null);

  if (profiles.isPending) return <Loading />;
  if (profiles.isError) return <LoadError error={profiles.error} onRetry={() => void profiles.refetch()} />;

  const chosen = profiles.data.items.find((profile) => profile.id === selected && profile.role === 'member');
  return (
    <Screen refreshing={profiles.isRefetching} onRefresh={() => void profiles.refetch()}>
      <Section rows>
        {profiles.data.items.map((profile, index) => (
          <Fragment key={profile.id}>
            {index > 0 ? <Divider /> : null}
            <Row
              icon="person"
              label={profileName(t, profile)}
              detail={detail(t, profile)}
              status={profile.removed ? 'warning' : undefined}
              onPress={
                invited(profile)
                  ? () => router.push({ pathname: '/invite', params: { profile: profile.id, name: profile.name } })
                  : profile.role === 'member'
                    ? () => setSelected(profile.id === selected ? null : profile.id)
                    : undefined
              }
            />
          </Fragment>
        ))}
      </Section>
      <Section rows footer={t('profiles.addNote')}>
        <Row icon="add" label={t('profiles.add')} tone="accent" onPress={() => router.push('/invite')} />
      </Section>
      {chosen ? <ProfileActions key={chosen.id} profile={chosen} onDone={() => setSelected(null)} /> : null}
    </Screen>
  );
}

function ProfileActions({ profile, onDone }: { profile: Profile; onDone: () => void }) {
  const { t } = useTranslation();
  const router = useRouter();
  const change = useSetProfileRemoved();
  const declare = useSetProfileOwnersOwn();
  const status = useServerStatus();
  // While the server is asked, the switch shows what was just chosen.
  const ownersOwn = declare.isPending ? declare.variables.ownersOwn : profile.ownersOwn;
  const subscriptions = PROVIDERS.filter((provider) => {
    const state = status.data?.providers[provider];
    return state?.connected === true && state.mode === 'subscription';
  });

  const remove = () => {
    Alert.alert(t('profiles.removeConfirmTitle'), t('profiles.removeConfirmBody', { name: profile.name }), [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('common.remove'),
        style: 'destructive',
        onPress: () => change.mutate({ id: profile.id, removed: true }, { onSuccess: onDone }),
      },
    ]);
  };

  return (
    <>
      {profile.removed ? null : (
        <Section title={profile.name} rows footer={t('profiles.ownersOwnNote')}>
          <Toggle
            label={t('profiles.ownersOwn')}
            value={ownersOwn}
            onChange={(value) => declare.mutate({ id: profile.id, ownersOwn: value })}
          />
          {ownersOwn
            ? subscriptions.map((provider) => (
                <Fragment key={provider}>
                  <Divider />
                  <Row label={t(`provider.${provider}`)} value={t('profiles.mySubscription')} />
                </Fragment>
              ))
            : null}
        </Section>
      )}
      {declare.isError ? <Notice tone="error">{errorText(t, declare.error)}</Notice> : null}
      <ButtonRow>
        {profile.removed ? (
          <Button
            title={t('profiles.restore')}
            variant="secondary"
            loading={change.isPending}
            onPress={() => change.mutate({ id: profile.id, removed: false }, { onSuccess: onDone })}
          />
        ) : (
          <>
            <Button
              title={t('profiles.newCode')}
              variant="secondary"
              onPress={() => router.push({ pathname: '/invite', params: { profile: profile.id, name: profile.name } })}
            />
            <Button title={t('profiles.remove')} variant="danger" loading={change.isPending} onPress={remove} />
          </>
        )}
      </ButtonRow>
      {change.isError ? <Notice tone="error">{errorText(t, change.error)}</Notice> : null}
    </>
  );
}
