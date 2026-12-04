import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Icon } from '@/components/icons';
import { currentLanguage, errorCodeText } from '@/i18n';
import { fonts, useColors } from '@/theme';

import { LibraryBadge } from './library-state';

type Addition = Schemas['Addition'];

/**
 * One addition in a list. `show` picks what the right side tells: the present state of
 * the title, or what the attempt gave.
 */
export function AdditionRow({
  addition,
  show,
  by,
  onPress,
}: {
  addition: Addition;
  show: 'state' | 'outcome';
  /** Name of the profile that asked for it, when it is worth saying: someone else's. */
  by?: string;
  onPress: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const language = currentLanguage();
  const date = new Date(addition.createdAt);
  const day = date.toLocaleDateString(language, { day: 'numeric', month: 'short' });
  const kind = t(`media.${addition.title.mediaType}`);
  const failed = addition.outcome === 'failed';
  const detail =
    show === 'state'
      ? `${kind} · ${day}`
      : `${kind} · ${t(`services.${addition.service}`, { defaultValue: addition.service })} · ${day}, ${date.toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' })}`;

  return (
    <Pressable accessibilityRole="button" onPress={onPress} style={({ pressed }) => [styles.row, pressed && styles.pressed]}>
      <View style={styles.text}>
        <Text style={[styles.title, { color: colors.text }]}>{addition.title.title}</Text>
        <Text style={[styles.detail, { color: colors.muted }]}>{detail}</Text>
        {by ? <Text style={[styles.detail, { color: colors.muted }]}>{t('journal.by', { name: by })}</Text> : null}
        {show === 'outcome' && failed && addition.errorCode ? (
          <Text style={[styles.detail, { color: colors.danger }]}>{errorCodeText(t, addition.errorCode)}</Text>
        ) : null}
      </View>
      {show === 'state' ? (
        <LibraryBadge state={addition.title.library} />
      ) : (
        <Text style={[failed ? styles.failed : styles.outcome, { color: failed ? colors.danger : colors.success }]}>
          {t(failed ? 'journal.failed' : 'journal.added')}
        </Text>
      )}
      <Icon name="chevronRight" color={colors.faint} size={16} strokeWidth={2.4} />
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 10, minHeight: 62, paddingVertical: 10 },
  text: { flex: 1, gap: 2 },
  title: { fontFamily: fonts.regular, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  outcome: { fontFamily: fonts.regular, fontSize: 15 },
  failed: { fontFamily: fonts.semibold, fontSize: 15 },
  pressed: { opacity: 0.55 },
});
