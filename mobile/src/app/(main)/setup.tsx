import { useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import {
  REQUIRED_SERVICES,
  type Service,
  useMe,
  usePatchSettings,
  useRenameMe,
  useServerStatus,
  useSettings,
} from '@/api/hooks';
import {
  Button,
  ButtonRow,
  Field,
  LoadError,
  Loading,
  Notice,
  Paragraph,
  Screen,
  Section,
  StepBar,
  Title,
} from '@/components/ui';
import { isConfigured, isNewServer, servicesToSetUp } from '@/features/connections/configured';
import { ServiceForm } from '@/features/connections/service-form';
import { currentLanguage, errorText } from '@/i18n';
import { useSession } from '@/session/session';
import { fonts, useColors } from '@/theme';

/** A step of the assistant: the owner's name, then each connection. */
type Step = 'name' | Service;

/**
 * Walks through what is missing after pairing: the owner's name if they have none, then
 * the connections. Every connection can be skipped; only TMDB is needed. A phone paired
 * with a server already in working order sees none of it.
 */
export default function SetupScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const { state, acknowledgePairing } = useSession();
  const settings = useSettings();
  const status = useServerStatus();
  const me = useMe();
  const saveGeneral = usePatchSettings('general');
  const rename = useRenameMe();
  const [step, setStep] = useState(0);
  const [name, setName] = useState('');
  // Decided once, when the server has said how its services are: a service set during
  // the assistant keeps its step until the person moves on.
  const [steps, setSteps] = useState<Step[] | null>(null);
  const fresh = state.status === 'paired' && state.fresh;

  useEffect(() => {
    if (steps !== null || !settings.data || !status.data || !me.data) return;
    const unnamed = me.data.profile.role === 'owner' && me.data.profile.name.trim() === '';
    const missing: Step[] = [...(unnamed ? (['name'] as const) : []), ...servicesToSetUp(settings.data, status.data.services)];
    setSteps(missing);
    if (!fresh) return;
    // The very first phone of a server: the assistant answers in its language. A phone
    // added later leaves the language of the server alone.
    if (isNewServer(settings.data)) saveGeneral.mutate({ language: currentLanguage() });
    acknowledgePairing();
    // Nothing is missing: straight to the app.
    if (missing.length === 0) router.replace('/');
  }, [steps, settings.data, status.data, me.data, fresh]); // eslint-disable-line react-hooks/exhaustive-deps

  if (steps === null) {
    const failed = settings.error ?? status.error ?? me.error;
    if (!failed) return <Loading />;
    return (
      <LoadError
        error={failed}
        onRetry={() => {
          void settings.refetch();
          void status.refetch();
          void me.refetch();
        }}
      />
    );
  }

  const current = steps[step];
  if (!current) {
    return (
      <Screen>
        <Title size={28}>{t('setup.finishedTitle')}</Title>
        <Paragraph>{t('setup.finishedBody')}</Paragraph>
        <ButtonRow>
          <Button title={t('setup.open')} onPress={() => router.replace('/search')} />
        </ButtonRow>
      </Screen>
    );
  }

  const next = () => setStep(step + 1);
  const progress = (
    <StepBar current={step + 1} total={steps.length} label={t('setup.step', { current: step + 1, total: steps.length })} />
  );

  if (current === 'name') {
    const chosen = name.trim();
    return (
      <Screen
        footer={
          <ButtonRow>
            <Button
              title={t('common.continue')}
              disabled={chosen === ''}
              loading={rename.isPending}
              onPress={() => rename.mutate(chosen, { onSuccess: next })}
            />
          </ButtonRow>
        }
      >
        {progress}
        <View style={{ gap: 6 }}>
          <Title size={28}>{t('setup.nameTitle')}</Title>
          <Paragraph>{t('setup.nameIntro')}</Paragraph>
        </View>
        <Section>
          <Field
            label={t('profiles.nameLabel')}
            value={name}
            onChangeText={setName}
            hint={t('setup.nameHint')}
            autoCapitalize="words"
            autoComplete="given-name"
            maxLength={100}
          />
        </Section>
        {rename.isError ? <Notice tone="error">{errorText(t, rename.error)}</Notice> : null}
      </Screen>
    );
  }

  const service = current;
  const optional = !REQUIRED_SERVICES.includes(service);
  const configured = settings.data ? isConfigured(settings.data, service) : false;
  return (
    <Screen
      footer={
        <ButtonRow>
          <Button title={t('common.skip')} variant="ghost" onPress={next} />
          <Button title={t('common.continue')} disabled={!configured} onPress={next} />
        </ButtonRow>
      }
    >
      {progress}
      <View style={{ gap: 6 }}>
        <View style={styles.titleLine}>
          <Title size={28}>{t(`services.${service}`)}</Title>
          {optional ? (
            <Text style={[styles.optional, { color: colors.muted, borderColor: colors.border }]}>{t('setup.optional')}</Text>
          ) : null}
        </View>
        <Paragraph>{t(`setup.intro.${service}`)}</Paragraph>
      </View>
      {service !== 'tmdb' ? <Notice>{t(`setup.without.${service}`)}</Notice> : null}
      <ServiceForm key={service} service={service} />
      {settings.isError ? <Notice tone="error">{t('errors.server_unreachable')}</Notice> : null}
    </Screen>
  );
}

const styles = StyleSheet.create({
  titleLine: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  optional: {
    fontFamily: fonts.semibold,
    fontSize: 12,
    borderWidth: 1,
    borderRadius: 999,
    paddingVertical: 3,
    paddingHorizontal: 10,
    overflow: 'hidden',
  },
});
