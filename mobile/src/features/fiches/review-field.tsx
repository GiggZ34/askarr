import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import { Icon } from '@/components/icons';
import { DictationProblemText, Listening, MicButton } from '@/features/dictation/mic';
import { useDictation } from '@/features/dictation/use-dictation';
import { fonts, spacing, useColors } from '@/theme';

/**
 * Where the review is written: the text on top; under it, the way to go further with the
 * agent and the microphone. `onDeepen` is absent when no model can answer.
 */
export function ReviewField({
  value,
  onChange,
  maxLength,
  onDeepen,
}: {
  value: string;
  onChange: (text: string) => void;
  maxLength: number;
  onDeepen?: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const dictation = useDictation({ value, onChange, maxLength });
  const { listening } = dictation;
  return (
    <View style={[styles.box, { backgroundColor: colors.field, borderColor: colors.border }]}>
      <TextInput
        accessibilityLabelledBy="review-label"
        accessibilityLabel={t('fiche.review')}
        value={value}
        onChangeText={onChange}
        multiline
        maxLength={maxLength}
        // What is heard is written here: typing at the same time would be lost.
        editable={!listening}
        placeholder={t('fiche.reviewPlaceholder')}
        placeholderTextColor={colors.faint}
        style={[styles.input, { color: colors.text }]}
      />
      <DictationProblemText dictation={dictation} />
      <View style={styles.bar}>
        {listening ? (
          <View style={styles.listening}>
            <Listening seconds={dictation.seconds} />
          </View>
        ) : onDeepen ? (
          <Pressable
            accessibilityRole="button"
            onPress={onDeepen}
            style={({ pressed }) => [styles.pill, { backgroundColor: colors.divider }, pressed && styles.pressed]}
          >
            <Icon name="chat" color={colors.text} size={18} strokeWidth={2} />
            <Text numberOfLines={1} style={[styles.pillText, { color: colors.text }]}>
              {t('fiche.deepen')}
            </Text>
          </Pressable>
        ) : null}
        <View style={styles.space} />
        <MicButton dictation={dictation} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  box: { borderWidth: 1, borderRadius: 20, paddingTop: 4, paddingBottom: 8, paddingHorizontal: 8, gap: 6 },
  input: {
    minHeight: 100,
    paddingTop: 10,
    paddingBottom: 6,
    paddingHorizontal: spacing.s,
    fontFamily: fonts.regular,
    fontSize: 16,
    lineHeight: 22,
    textAlignVertical: 'top',
  },
  bar: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  listening: { paddingLeft: 6 },
  pill: {
    flexShrink: 1,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 8,
    height: 40,
    borderRadius: 20,
    paddingHorizontal: 14,
  },
  pillText: { flexShrink: 1, fontFamily: fonts.semibold, fontSize: 15 },
  space: { flex: 1 },
  pressed: { opacity: 0.55 },
});
