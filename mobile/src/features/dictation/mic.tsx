import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import { Icon } from '@/components/icons';
import { fonts, useColors } from '@/theme';

import { clock } from './transcript';
import type { Dictation } from './use-dictation';

const BARS = [8, 16, 22, 12, 18];

/** The microphone of a field: starts the dictation, and stops it while it listens. */
export function MicButton({ dictation, disabled = false }: { dictation: Dictation; disabled?: boolean }) {
  const { t } = useTranslation();
  const colors = useColors();
  const { listening } = dictation;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t(listening ? 'dictation.stop' : 'dictation.start')}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={() => (listening ? dictation.stop() : void dictation.start())}
      style={({ pressed }) => [
        styles.button,
        listening
          ? { backgroundColor: colors.accent }
          : [styles.idle, { backgroundColor: colors.surface, borderColor: colors.border }],
        (pressed || disabled) && styles.pressed,
      ]}
    >
      {listening ? (
        <View style={[styles.stopMark, { backgroundColor: colors.onAccent }]} />
      ) : (
        <Icon name="mic" color={colors.accentText} size={20} strokeWidth={2.2} />
      )}
    </Pressable>
  );
}

/** Shown while the phone listens: a level mark, a word and the time spent. */
export function Listening({ seconds }: { seconds: number }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View accessibilityLiveRegion="polite" style={styles.listening}>
      <View style={styles.bars}>
        {BARS.map((height, index) => (
          <View key={index} style={[styles.bar, { height, backgroundColor: colors.accentText }]} />
        ))}
      </View>
      <Text style={[styles.word, { color: colors.accentText }]}>{t('dictation.listening')}</Text>
      <Text style={[styles.time, { color: colors.muted }]}>{clock(seconds)}</Text>
    </View>
  );
}

/** Why the dictation is not running, when there is a reason to give. */
export function DictationProblemText({ dictation }: { dictation: Dictation }) {
  const { t } = useTranslation();
  const colors = useColors();
  if (!dictation.problem) return null;
  return (
    <Text accessibilityRole="alert" style={[styles.problem, { color: colors.danger }]}>
      {t(`dictation.${dictation.problem}`)}
    </Text>
  );
}

const styles = StyleSheet.create({
  button: { width: 40, height: 40, borderRadius: 20, alignItems: 'center', justifyContent: 'center' },
  idle: { borderWidth: 1 },
  stopMark: { width: 12, height: 12, borderRadius: 2 },
  pressed: { opacity: 0.55 },
  listening: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  bars: { flexDirection: 'row', alignItems: 'center', gap: 3, height: 24 },
  bar: { width: 3, borderRadius: 2 },
  word: { fontFamily: fonts.semibold, fontSize: 14 },
  time: { fontFamily: fonts.mono, fontSize: 14 },
  problem: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18, paddingHorizontal: 10 },
});
