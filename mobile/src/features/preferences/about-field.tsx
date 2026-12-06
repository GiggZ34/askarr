import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, TextInput, View } from 'react-native';

import { DictationProblemText, Listening, MicButton } from '@/features/dictation/mic';
import { useDictation } from '@/features/dictation/use-dictation';
import { fonts, spacing, useColors } from '@/theme';

import { MAX_ABOUT_CHARS } from './stated';

/** A few words of one's own about what one likes to watch, typed or dictated. */
export function AboutField({ value, onChange }: { value: string; onChange: (text: string) => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  const dictation = useDictation({ value, onChange, maxLength: MAX_ABOUT_CHARS });
  const { listening } = dictation;
  return (
    <View style={[styles.box, { backgroundColor: colors.field, borderColor: colors.border }]}>
      <TextInput
        accessibilityLabel={t('preferences.about')}
        value={value}
        onChangeText={onChange}
        multiline
        maxLength={MAX_ABOUT_CHARS}
        // What is heard is written here: typing at the same time would be lost.
        editable={!listening}
        placeholder={t('preferences.aboutPlaceholder')}
        placeholderTextColor={colors.faint}
        style={[styles.input, { color: colors.text }]}
      />
      <DictationProblemText dictation={dictation} />
      <View style={styles.bar}>
        {listening ? (
          <Listening seconds={dictation.seconds} />
        ) : (
          <Text style={[styles.count, { color: colors.faint }]}>
            {value.length} / {MAX_ABOUT_CHARS}
          </Text>
        )}
        <View style={styles.space} />
        <MicButton dictation={dictation} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  box: { borderWidth: 1, borderRadius: 20, paddingTop: 4, paddingBottom: 8, paddingHorizontal: 8, gap: 6 },
  input: {
    minHeight: 88,
    paddingTop: 10,
    paddingBottom: 6,
    paddingHorizontal: spacing.s,
    fontFamily: fonts.regular,
    fontSize: 16,
    lineHeight: 22,
    textAlignVertical: 'top',
  },
  bar: { flexDirection: 'row', alignItems: 'center', gap: 8, paddingLeft: spacing.s },
  count: { fontFamily: fonts.regular, fontSize: 13 },
  space: { flex: 1 },
});
