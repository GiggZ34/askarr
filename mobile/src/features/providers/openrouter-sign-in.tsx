import * as Clipboard from 'expo-clipboard';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import {
  useFinishProviderLogin,
  usePatchSettings,
  useProviderLogin,
  useStartProviderLogin,
} from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Field, Notice, Section } from '@/components/ui';
import { errorText } from '@/i18n';
import { openWebPage } from '@/lib/links';
import { fonts, radius, spacing, useColors } from '@/theme';

/**
 * Signs in to OpenRouter the way it offers to applications: the owner signs in on its
 * page, which shows a code; the code is pasted here and the server turns it into a key.
 * Neither the app nor the server sees a password, and the app never sees the key.
 */
export function OpenRouterSignIn() {
  const { t } = useTranslation();
  const colors = useColors();
  const login = useProviderLogin('openrouter');
  const start = useStartProviderLogin('openrouter');
  const finish = useFinishProviderLogin('openrouter');
  const save = usePatchSettings('openrouter');
  const [code, setCode] = useState('');
  const [byKey, setByKey] = useState(false);
  const [apiKey, setApiKey] = useState('');
  const pending = login.data?.status === 'pending' ? login.data : undefined;

  // The page belongs to one sign-in: the one already waiting, or a new one.
  const open = () => {
    if (pending?.verificationUrl) {
      openWebPage(pending.verificationUrl);
      return;
    }
    start.mutate(undefined, {
      onSuccess: (started) => {
        if (started.verificationUrl) openWebPage(started.verificationUrl);
      },
    });
  };
  const paste = () =>
    void Clipboard.getStringAsync().then((text) => {
      if (text.trim() !== '') setCode(text.trim());
    });

  if (byKey) {
    return (
      <>
        <Section>
          <Field
            label={t('provider.key')}
            value={apiKey}
            onChangeText={setApiKey}
            secureTextEntry
            hint={t('openrouter.keyHint')}
          />
          <ButtonRow>
            <Button
              title={t('common.save')}
              loading={save.isPending}
              disabled={apiKey.trim() === ''}
              onPress={() => save.mutate({ apiKey: apiKey.trim() })}
            />
          </ButtonRow>
          {save.isError ? <Notice tone="error">{errorText(t, save.error)}</Notice> : null}
        </Section>
        <ButtonRow>
          <Button title={t('openrouter.useSignIn')} variant="ghost" onPress={() => setByKey(false)} />
        </ButtonRow>
      </>
    );
  }

  return (
    <>
      <Section>
        <Step number={1} text={t('openrouter.stepOpen')} />
        <ButtonRow>
          <Button title={t('openrouter.openPage')} variant="secondary" loading={start.isPending} onPress={open} />
        </ButtonRow>
        {start.isError ? <Notice tone="error">{errorText(t, start.error)}</Notice> : null}
        <Step number={2} text={t('openrouter.stepCode')} />
        <View style={[styles.code, { backgroundColor: colors.field, borderColor: colors.border }]}>
          <TextInput
            accessibilityLabel={t('openrouter.code')}
            placeholder={t('openrouter.codePlaceholder')}
            placeholderTextColor={colors.faint}
            value={code}
            onChangeText={setCode}
            autoCapitalize="none"
            autoCorrect={false}
            maxLength={512}
            style={[styles.codeText, { color: colors.text }]}
          />
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('openrouter.paste')}
            onPress={paste}
            hitSlop={8}
            style={({ pressed }) => [styles.paste, pressed && styles.pressed]}
          >
            <Icon name="paste" color={colors.accentText} size={22} strokeWidth={2} />
          </Pressable>
        </View>
        <ButtonRow>
          <Button
            title={t('openrouter.validate')}
            loading={finish.isPending}
            disabled={!pending || code.trim() === ''}
            onPress={() => finish.mutate(code.trim())}
          />
        </ButtonRow>
        {finish.isError ? <Notice tone="error">{errorText(t, finish.error)}</Notice> : null}
        <Text style={[styles.hint, { color: colors.muted }]}>
          {pending ? t('openrouter.codeValidity') : t('openrouter.openFirst')}
        </Text>
      </Section>
      <ButtonRow>
        <Button title={t('openrouter.useKey')} variant="ghost" onPress={() => setByKey(true)} />
      </ButtonRow>
    </>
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
  step: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 22 },
  stepNumber: { fontFamily: fonts.semibold },
  code: {
    flexDirection: 'row',
    alignItems: 'center',
    minHeight: 56,
    borderWidth: 1,
    borderRadius: radius.control,
    paddingLeft: spacing.m,
    paddingRight: spacing.s,
  },
  codeText: { flex: 1, height: 54, padding: 0, fontFamily: fonts.mono, fontSize: 16 },
  paste: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  hint: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  pressed: { opacity: 0.55 },
});
