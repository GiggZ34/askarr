import { useTranslation } from 'react-i18next';
import { Pressable, ScrollView, StyleSheet, Text } from 'react-native';

import { fonts, spacing, useColors } from '@/theme';

import { SHELF_FILTERS, type ShelfFilter } from './shelf';

/** The filters of the library, on one row that runs to the edges of the screen. */
export function FilterChips({ value, onChange }: { value: ShelfFilter; onChange: (filter: ShelfFilter) => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <ScrollView
      horizontal
      showsHorizontalScrollIndicator={false}
      accessibilityLabel={t('shelf.filter')}
      style={styles.strip}
      contentContainerStyle={styles.content}
    >
      {SHELF_FILTERS.map((filter) => {
        const selected = filter === value;
        return (
          <Pressable
            key={filter}
            accessibilityRole="button"
            accessibilityState={{ selected }}
            onPress={() => onChange(filter)}
            style={({ pressed }) => [
              styles.chip,
              selected
                ? { backgroundColor: colors.accent, borderColor: colors.accent }
                : { backgroundColor: colors.surface, borderColor: colors.border },
              pressed && styles.pressed,
            ]}
          >
            <Text
              style={[
                styles.label,
                selected ? { fontFamily: fonts.semibold, color: colors.onAccent } : { color: colors.text },
              ]}
            >
              {t(`shelf.filters.${filter}`)}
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
