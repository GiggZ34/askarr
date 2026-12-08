import { Pressable, ScrollView, StyleSheet, Text } from 'react-native';

import { fonts, spacing, useColors } from '@/theme';

/** One choice among a few, as chips on one row that runs to the edges of the screen. */
export function Chips<T>({
  options,
  selected,
  onSelect,
  label,
}: {
  options: { value: T; key: string; label: string }[];
  selected: T;
  onSelect: (value: T) => void;
  /** Read by screen readers for the whole row. */
  label?: string;
}) {
  const colors = useColors();
  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      accessibilityLabel={label}
      style={styles.strip}
      contentContainerStyle={styles.content}
    >
      {options.map((option) => {
        const chosen = option.value === selected;
        return (
          <Pressable
            key={option.key}
            accessibilityRole="button"
            accessibilityState={{ selected: chosen }}
            onPress={() => onSelect(option.value)}
            style={({ pressed }) => [
              styles.chip,
              chosen
                ? { backgroundColor: colors.accent, borderColor: colors.accent }
                : { backgroundColor: colors.surface, borderColor: colors.border },
              pressed && styles.pressed,
            ]}
          >
            <Text
              style={[styles.label, chosen ? { fontFamily: fonts.semibold, color: colors.onAccent } : { color: colors.text }]}
            >
              {option.label}
            </Text>
          </Pressable>
        );
      })}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  // No growing: in a column the row would take the height left.
  strip: { flexGrow: 0, marginHorizontal: -spacing.l },
  content: { paddingHorizontal: spacing.l, gap: spacing.s },
  chip: { height: 36, borderWidth: 1, borderRadius: 18, paddingHorizontal: 14, justifyContent: 'center' },
  label: { fontFamily: fonts.regular, fontSize: 14 },
  pressed: { opacity: 0.6 },
});
