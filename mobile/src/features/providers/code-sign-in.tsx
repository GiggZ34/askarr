import * as Clipboard from 'expo-clipboard';
import * as Linking from 'expo-linking';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';

import {
  useCancelProviderLogin,
  useProviderLogin,
  useProviderLogout,
  useServerStatus,
  useStartProviderLogin,
} from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Notice } from '@/components/ui';
import { errorText } from '@/i18n';
import { fonts, radius, spacing, useColors } from '@/theme';

/** How long the copy button shows that the code was copied. */
const COPIED_MS = 2000;

/**
 * Signs in to OpenAI with a code: the owner enters it on OpenAI's own site, with their
 * account. Neither the app nor the server sees a password.
 */
export function CodeSignIn() {
  const { t } = useTranslation();
  const status = useServerStatus();
  const login = useProviderLogin('openai');
  const start = useStartProviderLogin('openai');
  const cancel = useCancelProviderLogin('openai');
  const logout = useProviderLogout('openai');
  const connected = status.data?.providers.openai.connected === true;
  const state = login.data;

  if (state?.status === 'pending' && state.userCode && state.verificationUrl) {
    return (
      <Steps
        code={state.userCode}
        url={state.verificationUrl}
        cancelling={cancel.isPending}
        onCancel={() => cancel.mutate()}
      />
    );
  }
  if (connected) {
    return (
      <>
        <ButtonRow>
          <Button title={t('provider.signOut')} variant="danger" loading={logout.isPending} onPress={() => logout.mutate()} />
        </ButtonRow>
        {logout.isError ? <Notice tone="error">{errorText(t, logout.error)}</Notice> : null}
      </>
    );
  }
  return (
    <>
      {start.isError ? <Notice tone="error">{errorText(t, start.error)}</Notice> : null}
      {!start.isError && state?.status === 'failed' ? <Notice tone="error">{t('provider.signInFailed')}</Notice> : null}
      <ButtonRow>
        <Button title={t('provider.signIn')} loading={start.isPending} onPress={() => start.mutate()} />
      </ButtonRow>
    </>
  );
}

function Steps({
  code,
  url,
  cancelling,
  onCancel,
}: {
  code: string;
  url: string;
  cancelling: boolean;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), COPIED_MS);
    return () => clearTimeout(timer);
  }, [copied]);
  const copy = () => void Clipboard.setStringAsync(code).then(() => setCopied(true));

  return (
    <View style={styles.steps}>
      <Step number={1} text={t('provider.stepOpen')} />
      <ButtonRow>
        <Button title={t('provider.openPage')} onPress={() => void Linking.openURL(url)} />
      </ButtonRow>
      <Step number={2} text={t('provider.stepCode')} />
      <View style={[styles.code, { backgroundColor: colors.divider }]}>
        <Text selectable accessibilityLabel={t('provider.code', { code })} style={[styles.codeText, { color: colors.text }]}>
          {code}
        </Text>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t(copied ? 'provider.copied' : 'provider.copy')}
          onPress={copy}
          hitSlop={8}
          style={({ pressed }) => [styles.copy, pressed && styles.pressed]}
        >
          <Icon name={copied ? 'tick' : 'copy'} color={colors.accentText} size={22} strokeWidth={2} />
        </Pressable>
      </View>
      <View accessibilityRole="text" accessibilityLiveRegion="polite" style={styles.waiting}>
        <ActivityIndicator size="small" color={colors.muted} />
        <Text style={[styles.waitingText, { color: colors.muted }]}>{t('provider.waiting')}</Text>
      </View>
      <ButtonRow>
        <Button title={t('common.cancel')} variant="ghost" loading={cancelling} onPress={onCancel} />
      </ButtonRow>
    </View>
  );
}

function Step({ number, text }: { number: number; text: string }) {
  const colors = useColors();
  return (
    <Text style={[styles.step, { color: colors.text }]}>
      <Text style={styles.stepNumber}>{number}. </Text>
      {text}
    </Text>
  );
}

const styles = StyleSheet.create({
  steps: { gap: spacing.m },
  step: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 22 },
  stepNumber: { fontFamily: fonts.semibold },
  code: {
    flexDirection: 'row',
    alignItems: 'center',
    minHeight: 56,
    borderRadius: radius.control,
    paddingLeft: spacing.l,
    paddingRight: spacing.s,
  },
  codeText: { flex: 1, fontFamily: fonts.mono, fontSize: 22, letterSpacing: 2 },
  copy: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  waiting: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  waitingText: { flex: 1, fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
  pressed: { opacity: 0.55 },
});
