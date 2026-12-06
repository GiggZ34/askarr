import { Pressable, StyleSheet, Text } from 'react-native';

import { Icon } from '@/components/icons';
import { fonts, useColors } from '@/theme';

/** What a chip says: nothing, "I like", "I avoid", or simply "yes". */
export type ChipState = 'off' | 'liked' | 'avoided' | 'on';

/** A word to press: a genre, or a kind of title. Its look says what was stated of it. */
export function Chip({
  label,
  state,
  accessibilityLabel,
  onPress,
}: {
  label: string;
  state: ChipState;
  /** What a screen reader says: the word and what is stated of it. */
  accessibilityLabel: string;
  onPress: () => void;
}) {
  const colors = useColors();
  const filled = state === 'liked' || state === 'on';
  const avoided = state === 'avoided';
  const color = filled ? colors.onAccent : avoided ? colors.muted : colors.text;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={accessibilityLabel}
      onPress={onPress}
      style={({ pressed }) => [
        styles.chip,
        filled
          ? { backgroundColor: colors.accent, borderColor: colors.accent }
          : { backgroundColor: colors.surface, borderColor: avoided ? colors.faint : colors.border },
        avoided && styles.avoided,
        pressed && styles.pressed,
      ]}
    >
      {state === 'liked' ? <Icon name="heart" color={color} size={14} strokeWidth={2.4} /> : null}
      {state === 'avoided' ? <Icon name="ban" color={color} size={14} strokeWidth={2.2} /> : null}
      {state === 'on' ? <Icon name="tick" color={color} size={14} strokeWidth={2.6} /> : null}
      <Text style={[styles.label, { color }, avoided && styles.struck]}>{label}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  chip: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    minHeight: 44,
    paddingHorizontal: 14,
    borderWidth: 1,
    borderRadius: 22,
  },
  avoided: { borderStyle: 'dashed' },
  label: { fontFamily: fonts.semibold, fontSize: 15 },
  struck: { textDecorationLine: 'line-through' },
  pressed: { opacity: 0.55 },
});
