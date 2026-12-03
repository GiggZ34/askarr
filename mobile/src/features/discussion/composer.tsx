import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import { Icon } from '@/components/icons';
import { fonts, radius, useColors } from '@/theme';

/** Longest message the server accepts. */
const MAX_MESSAGE_CHARS = 4000;

/**
 * Where the person writes. While an answer is being written, the field gives way to the
 * button that stops it.
 */
export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  answering,
  placeholder,
}: {
  value: string;
  onChange: (value: string) => void;
  onSend: () => void;
  onStop: () => void;
  answering: boolean;
  placeholder: string;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const empty = value.trim() === '';
  return (
    <View style={[styles.box, { backgroundColor: colors.field, borderColor: colors.border }]}>
      {answering ? (
        <Text style={[styles.answering, { color: colors.faint }]}>{t('discussion.answering')}</Text>
      ) : (
        <TextInput
          accessibilityLabel={placeholder}
          placeholder={placeholder}
          placeholderTextColor={colors.faint}
          value={value}
          onChangeText={onChange}
          multiline
          maxLength={MAX_MESSAGE_CHARS}
          style={[styles.input, { color: colors.text }]}
        />
      )}
      {answering ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('discussion.stop')}
          onPress={onStop}
          style={({ pressed }) => [
            styles.button,
            styles.stop,
            { backgroundColor: colors.surface, borderColor: colors.border },
            pressed && styles.pressed,
          ]}
        >
          <View style={[styles.stopMark, { backgroundColor: colors.accentText }]} />
        </Pressable>
      ) : (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('discussion.send')}
          accessibilityState={{ disabled: empty }}
          disabled={empty}
          onPress={onSend}
          style={({ pressed }) => [styles.button, { backgroundColor: colors.accent }, (pressed || empty) && styles.pressed]}
        >
          <Icon name="send" color={colors.onAccent} size={20} strokeWidth={2.4} />
        </Pressable>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  box: {
    flexDirection: 'row',
    alignItems: 'flex-end',
    gap: 8,
    minHeight: 52,
    borderWidth: 1,
    borderRadius: 14,
    paddingVertical: 5,
    paddingLeft: 14,
    paddingRight: 5,
  },
  input: {
    flex: 1,
    minHeight: 40,
    maxHeight: 120,
    paddingTop: 9,
    paddingBottom: 9,
    fontFamily: fonts.regular,
    fontSize: 16,
    lineHeight: 22,
  },
  answering: { flex: 1, alignSelf: 'center', fontFamily: fonts.regular, fontSize: 16 },
  button: { width: 40, height: 40, borderRadius: radius.control, alignItems: 'center', justifyContent: 'center' },
  stop: { borderWidth: 1 },
  stopMark: { width: 12, height: 12, borderRadius: 2 },
  pressed: { opacity: 0.55 },
});
