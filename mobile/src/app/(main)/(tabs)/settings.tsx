import { useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import {
  type AnyService,
  OPTIONAL_SERVICES,
  REQUIRED_SERVICES,
  SERVICES,
  useDevices,
  useLetterboxd,
  useMe,
  useProfiles,
  useServerStatus,
  useSettings,
} from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Divider, LoadError, Loading, Row, Screen, Section, Title, type Tone } from '@/components/ui';
import { AccountSection } from '@/features/access/account-section';
import { isConfigured } from '@/features/connections/configured';
import { profileName } from '@/features/profiles/name';
import { pickName, shortModelName, useProviders } from '@/features/providers/models';
import { useIsOwner } from '@/session/session';
import { fonts, radius, spacing, useColors } from '@/theme';

export default function SettingsScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const settings = useSettings();
  const status = useServerStatus();
  const devices = useDevices();
  const me = useMe();
  const letterboxd = useLetterboxd();
  const owner = useIsOwner();
  const profiles = useProfiles(owner);
  const { fallback, ready } = useProviders();

  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;

  const model = pickName(fallback, undefined);
  const profile = (
    <Section title={t('profiles.mine')} rows>
      <Row
        icon="person"
        label={me.data ? profileName(t, me.data.profile) : t('status.checking')}
        detail={t(owner ? 'profiles.ownerDetail' : 'profiles.memberDetail')}
        onPress={() => router.push('/name')}
      />
      <Divider />
      <Row
        icon="heart"
        label={t('preferences.title')}
        detail={t('preferences.rowDetail')}
        onPress={() => router.push('/preferences')}
      />
      <Divider />
      <Row
        icon="tv"
        label={t('streaming.title')}
        detail={t('streaming.rowDetail')}
        onPress={() => router.push('/subscriptions')}
      />
      {owner ? null : (
        <>
          <Divider />
          <Row
            icon="tv"
            label={t('linkJellyfin.title')}
            value={me.data?.profile.jellyfin ?? t('linkJellyfin.notLinked')}
            onPress={() => router.push('/link-jellyfin')}
          />
        </>
      )}
      <Divider />
      <Row
        icon="people"
        label={t('letterboxd.title')}
        detail={t('letterboxd.rowDetail')}
        value={letterboxd.data ? String(letterboxd.data.items.length) : undefined}
        onPress={() => router.push('/letterboxd')}
      />
    </Section>
  );

  // A member sees their profile and what is theirs: the account is the owner's.
  if (!owner) {
    return (
      <Screen inset refreshing={devices.isRefetching} onRefresh={() => void Promise.all([devices.refetch(), me.refetch()])}>
        <Title size={34}>{t('settings.title')}</Title>
        {profile}
        <View style={[styles.managed, { backgroundColor: colors.surface, borderColor: colors.border }]}>
          <Icon name="lock" color={colors.faint} size={18} strokeWidth={2.2} />
          <Text style={[styles.reminderText, { color: colors.muted }]}>{t('profiles.managed')}</Text>
        </View>
        <Section title={t('settings.application')} rows>
          <Row
            label={t('settings.devices')}
            value={devices.data ? String(devices.data.items.length) : undefined}
            onPress={() => router.push('/devices')}
          />
          <Divider />
          <Row label={t('settings.about')} onPress={() => router.push('/about')} />
        </Section>
        <AccountSection owner={false} />
      </Screen>
    );
  }

  // Only what Askarr cannot work without is missing; the rest is a choice.
  const unfinished = REQUIRED_SERVICES.some((service) => !isConfigured(settings.data, service));
  const optionalServices = SERVICES.filter((service) => !REQUIRED_SERVICES.includes(service));
  const refresh = () => {
    void settings.refetch();
    void status.refetch();
    void devices.refetch();
    void me.refetch();
    void profiles.refetch();
  };

  return (
    <Screen inset refreshing={settings.isRefetching} onRefresh={refresh}>
      <Title size={34}>{t('settings.title')}</Title>
      {profile}
      {unfinished ? (
        <View style={[styles.reminder, { backgroundColor: colors.warningBackground }]}>
          <View style={styles.reminderLine}>
            <Icon name="warning" color={colors.warning} strokeWidth={2.2} />
            <Text style={[styles.reminderText, { color: colors.warning }]}>{t('settings.unfinished')}</Text>
          </View>
          <ButtonRow>
            <Button title={t('settings.resumeSetup')} variant="secondary" onPress={() => router.push('/setup')} />
          </ButtonRow>
        </View>
      ) : null}
      <Section title={t('settings.accountConnections')} rows>
        {REQUIRED_SERVICES.map((service, index) => (
          <Fragment key={service}>
            {index > 0 ? <Divider /> : null}
            <ServiceRow
              service={service}
              configured={isConfigured(settings.data, service)}
              status={status.data?.services[service]}
              onPress={() => router.push({ pathname: '/connection/[service]', params: { service } })}
            />
          </Fragment>
        ))}
      </Section>
      <Section title={t('settings.accountOptional')} rows>
        {optionalServices.map((service, index) => (
          <Fragment key={service}>
            {index > 0 ? <Divider /> : null}
            <ServiceRow
              service={service}
              optional
              configured={isConfigured(settings.data, service)}
              status={status.data?.services[service]}
              onPress={() => router.push({ pathname: '/connection/[service]', params: { service } })}
            />
          </Fragment>
        ))}
        {/* A server older than the app does not know them. */}
        {OPTIONAL_SERVICES.filter((service) => settings.data[service] !== undefined).map((service) => (
          <Fragment key={service}>
            <Divider />
            <ServiceRow
              service={service}
              optional
              configured={Boolean(settings.data[service]?.url) && settings.data[service]?.apiKey.isSet === true}
              status={status.data?.services[service]}
              onPress={() => router.push({ pathname: '/connection/[service]', params: { service } })}
            />
          </Fragment>
        ))}
      </Section>
      <Section title={t('settings.accountModels')} rows>
        <Row
          label={t('models.title')}
          value={!ready ? t('status.checking') : fallback ? (model ? shortModelName(model) : undefined) : t('status.notConfigured')}
          status={!ready ? 'info' : fallback ? undefined : 'warning'}
          onPress={() => router.push('/models')}
        />
      </Section>
      <Section title={t('settings.accountInstallation')} rows>
        <Row
          label={t('settings.general')}
          value={settings.data.general.language === 'fr' ? t('general.french') : t('general.english')}
          onPress={() => router.push('/general')}
        />
        <Divider />
        <Row
          label={t('profiles.title')}
          value={profiles.data ? String(profiles.data.items.filter((item) => !item.removed).length) : undefined}
          onPress={() => router.push('/profiles')}
        />
        <Divider />
        <Row
          label={t('settings.devices')}
          value={devices.data ? String(devices.data.items.length) : undefined}
          onPress={() => router.push('/devices')}
        />
        <Divider />
        <Row label={t('settings.server')} value={status.data?.server.version} onPress={() => router.push('/server')} />
        <Divider />
        <Row label={t('settings.about')} onPress={() => router.push('/about')} />
      </Section>
      <AccountSection owner />
    </Screen>
  );
}

function ServiceRow({
  service,
  optional = false,
  configured,
  status,
  onPress,
}: {
  service: AnyService;
  /** Nothing is missing when it is not set. */
  optional?: boolean;
  configured: boolean;
  status: Schemas['ServiceStatus'] | undefined;
  onPress: () => void;
}) {
  const { t } = useTranslation();
  const state: { value: string; tone: Tone } = !configured
    ? optional
      ? { value: t('status.optional'), tone: 'info' }
      : { value: t('status.notConfigured'), tone: 'warning' }
    : !status
      ? { value: t('status.checking'), tone: 'info' }
      : status.reachable
        ? { value: t('status.connected'), tone: 'success' }
        : { value: t('status.unreachable'), tone: 'error' };
  return <Row label={t(`services.${service}`)} value={state.value} status={state.tone} onPress={onPress} />;
}

const styles = StyleSheet.create({
  reminder: { borderRadius: radius.card, paddingVertical: 14, paddingHorizontal: spacing.l, gap: spacing.m },
  reminderLine: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  managed: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: spacing.m,
    borderWidth: 1,
    borderRadius: radius.card,
    paddingVertical: 14,
    paddingHorizontal: spacing.l,
  },
  reminderText: { flex: 1, fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
});
