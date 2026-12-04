import { useTranslation } from 'react-i18next';
import { Modal, Pressable, ScrollView, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { Icon } from '@/components/icons';
import { findModel, type ModelPick, modelDetail, type ProviderModels } from '@/features/providers/models';
import { fonts, radius, spacing, useColors } from '@/theme';

/**
 * The choice of the model of a new conversation, among the connected providers. A
 * conversation keeps the model it started with.
 */
export function ModelSheet({
  visible,
  providers,
  selected,
  fallback,
  onPick,
  onClose,
}: {
  visible: boolean;
  providers: ProviderModels[];
  /** What the next conversation will use. */
  selected: ModelPick | undefined;
  /** The provider used when the person picks nothing: its default model reads "Default". */
  fallback: ProviderModels | undefined;
  onPick: (pick: ModelPick) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const listed = providers.filter((provider) => provider.connected && provider.models && provider.models.length > 0);
  const groups = listed.filter((provider) => !provider.reserved);
  // On the owner's subscription: shown, so that the person knows why they are not offered.
  const reserved = listed.filter((provider) => provider.reserved);
  const chosen = groups.find((group) => group.provider === selected?.provider);
  const chosenId = findModel(chosen?.models, selected?.model ?? chosen?.defaultModel)?.id;
  const defaultId = findModel(fallback?.models, fallback?.defaultModel)?.id;

  return (
    <Modal visible={visible} transparent animationType="fade" statusBarTranslucent onRequestClose={onClose}>
      <View style={styles.modal}>
        <Pressable accessibilityRole="button" accessibilityLabel={t('common.close')} onPress={onClose} style={styles.backdrop} />
        <View
          accessibilityViewIsModal
          style={[styles.sheet, { backgroundColor: colors.surface, paddingBottom: insets.bottom + spacing.l }]}
        >
          <View style={[styles.handle, { backgroundColor: colors.border }]} />
          <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
            {t('discussion.modelTitle')}
          </Text>
          <ScrollView contentContainerStyle={styles.groups}>
            {groups.map((group) => (
              <View key={group.provider} style={styles.group}>
                <Text accessibilityRole="header" style={[styles.groupTitle, { color: colors.muted }]}>
                  {t(`provider.${group.provider}`).toUpperCase()}
                </Text>
                <View style={[styles.rows, { borderColor: colors.border }]}>
                  {(group.models ?? []).map((model, index) => {
                    const checked = group.provider === chosen?.provider && model.id === chosenId;
                    const isDefault = group.provider === fallback?.provider && model.id === defaultId;
                    const detail = isDefault ? t('models.default') : modelDetail(t, model, i18n.language);
                    return (
                      <Pressable
                        key={model.id}
                        accessibilityRole="radio"
                        accessibilityState={{ checked }}
                        onPress={() => onPick({ provider: group.provider, model: model.id })}
                        style={({ pressed }) => [
                          styles.row,
                          index > 0 && { borderTopWidth: 1, borderTopColor: colors.divider },
                          pressed && styles.pressed,
                        ]}
                      >
                        <View style={styles.rowText}>
                          <Text style={[styles.name, { color: colors.text }]}>{model.name}</Text>
                          {detail ? <Text style={[styles.detail, { color: colors.muted }]}>{detail}</Text> : null}
                        </View>
                        {checked ? <Icon name="tick" color={colors.accentText} size={20} strokeWidth={2.6} /> : null}
                      </Pressable>
                    );
                  })}
                </View>
              </View>
            ))}
            {reserved.map((group) => (
              <View key={group.provider} style={styles.group}>
                <Text accessibilityRole="header" style={[styles.groupTitle, { color: colors.muted }]}>
                  {`${t(`provider.${group.provider}`)} · ${t('discussion.reservedGroup')}`.toUpperCase()}
                </Text>
                <View style={[styles.rows, styles.reserved, { borderColor: colors.border }]}>
                  {(group.models ?? []).map((model, index) => (
                    <View
                      key={model.id}
                      accessible
                      accessibilityState={{ disabled: true }}
                      accessibilityLabel={`${model.name}, ${t('discussion.reservedDetail')}`}
                      style={[styles.row, index > 0 && { borderTopWidth: 1, borderTopColor: colors.divider }]}
                    >
                      <View style={styles.rowText}>
                        <Text style={[styles.name, { color: colors.text }]}>{model.name}</Text>
                        <Text style={[styles.detail, { color: colors.muted }]}>{t('discussion.reservedDetail')}</Text>
                      </View>
                      <Icon name="lock" color={colors.faint} size={18} strokeWidth={2.2} />
                    </View>
                  ))}
                </View>
              </View>
            ))}
          </ScrollView>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  modal: { flex: 1, justifyContent: 'flex-end' },
  backdrop: { position: 'absolute', top: 0, right: 0, bottom: 0, left: 0, backgroundColor: 'rgba(20, 12, 24, 0.5)' },
  sheet: {
    maxHeight: '80%',
    borderTopLeftRadius: 20,
    borderTopRightRadius: 20,
    paddingTop: 10,
    paddingHorizontal: spacing.l,
    gap: spacing.l,
  },
  handle: { alignSelf: 'center', width: 40, height: 4, borderRadius: 2 },
  heading: { fontFamily: fonts.title, fontSize: 22, lineHeight: 28, letterSpacing: -0.3 },
  groups: { gap: spacing.l },
  group: { gap: spacing.s },
  groupTitle: { fontFamily: fonts.semibold, fontSize: 12, letterSpacing: 0.8 },
  rows: { borderWidth: 1, borderRadius: radius.card },
  reserved: { opacity: 0.55 },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 52, paddingVertical: 6, paddingHorizontal: 14 },
  rowText: { flex: 1, gap: 1 },
  name: { fontFamily: fonts.semibold, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  pressed: { opacity: 0.55 },
});
