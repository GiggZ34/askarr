import { useRouter } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { usePatchSettings, useProviderLogout, useProviderModels, useSettings } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, LoadError, Loading, Notice, Paragraph, Row, Screen, Section } from '@/components/ui';
import { type Model, priceText, splitMaker } from '@/features/providers/models';
import { OpenRouterSignIn } from '@/features/providers/openrouter-sign-in';
import { errorText } from '@/i18n';
import { fonts, spacing, useColors } from '@/theme';

/** OpenRouter: the sign-in, then the few models kept among its hundreds. */
export default function OpenRouterProviderScreen() {
  const { t } = useTranslation();
  const settings = useSettings();
  if (settings.isPending) return <Loading />;
  if (settings.isError) return <LoadError error={settings.error} onRetry={() => void settings.refetch()} />;
  const stored = settings.data.openrouter;
  // A server older than the app.
  if (!stored) {
    return (
      <Screen>
        <Notice tone="warning">{t('openrouter.serverTooOld')}</Notice>
      </Screen>
    );
  }
  return (
    <Screen>
      <Section title={t('provider.status')} rows>
        <Row
          label={t('provider.connection')}
          value={t(stored.apiKey.isSet ? 'provider.connected' : 'provider.notConnected')}
          status={stored.apiKey.isSet ? 'success' : 'warning'}
        />
      </Section>
      {stored.apiKey.isSet ? <KeptModels stored={stored} /> : <OpenRouterSignIn />}
    </Screen>
  );
}

function KeptModels({ stored }: { stored: Schemas['OpenRouterView'] }) {
  const { t, i18n } = useTranslation();
  const colors = useColors();
  const router = useRouter();
  const models = useProviderModels('openrouter');
  const save = usePatchSettings('openrouter');
  const logout = useProviderLogout('openrouter');
  // Until OpenRouter's names are read, a model shows under the name the server keeps.
  const kept: Model[] =
    models.data?.items ?? stored.models.map((id) => ({ id, name: id, isDefault: id === stored.defaultModel }));

  return (
    <>
      <Section title={t('openrouter.myModels')} rows>
        {kept.length === 0 ? (
          <View style={styles.empty}>
            <Notice tone="warning">{t('openrouter.noModelNotice')}</Notice>
          </View>
        ) : (
          <View accessibilityRole="radiogroup" accessibilityLabel={t('provider.model')}>
            {kept.map((model, index) => {
              const checked = model.id === stored.defaultModel;
              const name = splitMaker(model.name).name;
              const price = priceText(t, model, i18n.language);
              return (
                <View
                  key={model.id}
                  style={[styles.model, index > 0 && { borderTopWidth: 1, borderTopColor: colors.divider }]}
                >
                  <Pressable
                    accessibilityRole="radio"
                    accessibilityState={{ checked }}
                    onPress={() => save.mutate({ defaultModel: model.id })}
                    style={({ pressed }) => [styles.pick, pressed && styles.pressed]}
                  >
                    <View style={[styles.radio, { borderColor: checked ? colors.accent : colors.faint }]}>
                      {checked ? <View style={[styles.radioDot, { backgroundColor: colors.accent }]} /> : null}
                    </View>
                    <View style={styles.text}>
                      <Text style={[checked ? styles.nameChecked : styles.name, { color: colors.text }]}>{name}</Text>
                      {price ? <Text style={[styles.detail, { color: colors.muted }]}>{price}</Text> : null}
                    </View>
                  </Pressable>
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={t('openrouter.remove', { name })}
                    hitSlop={6}
                    onPress={() => save.mutate({ models: stored.models.filter((id) => id !== model.id) })}
                    style={({ pressed }) => [styles.remove, pressed && styles.pressed]}
                  >
                    <Icon name="cross" color={colors.faint} size={18} strokeWidth={2.2} />
                  </Pressable>
                </View>
              );
            })}
          </View>
        )}
      </Section>
      {models.isPending && stored.models.length > 0 ? <ActivityIndicator color={colors.muted} /> : null}
      {kept.length > 0 ? <Paragraph>{t('openrouter.modelsHint')}</Paragraph> : null}
      {save.isError ? <Notice tone="error">{errorText(t, save.error)}</Notice> : null}
      <ButtonRow>
        <Button
          title={t('openrouter.addModel')}
          variant="secondary"
          onPress={() => router.push('/provider/openrouter-models')}
        />
      </ButtonRow>
      <ButtonRow>
        <Button
          title={t('provider.signOut')}
          variant="dangerGhost"
          loading={logout.isPending}
          onPress={() => logout.mutate()}
        />
      </ButtonRow>
      {logout.isError ? <Notice tone="error">{errorText(t, logout.error)}</Notice> : null}
      <Paragraph center>{t('openrouter.signOutHint')}</Paragraph>
    </>
  );
}

const styles = StyleSheet.create({
  empty: { paddingHorizontal: spacing.m, paddingVertical: spacing.m },
  model: { flexDirection: 'row', alignItems: 'center', minHeight: 58, paddingLeft: spacing.m, paddingRight: 4 },
  pick: { flex: 1, flexDirection: 'row', alignItems: 'center', gap: spacing.m, paddingVertical: 8 },
  radio: { width: 20, height: 20, borderRadius: 10, borderWidth: 2, alignItems: 'center', justifyContent: 'center' },
  radioDot: { width: 10, height: 10, borderRadius: 5 },
  text: { flex: 1, gap: 1 },
  name: { fontFamily: fonts.regular, fontSize: 16 },
  nameChecked: { fontFamily: fonts.semibold, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  remove: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  pressed: { opacity: 0.55 },
});
