import { type ComponentRef, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  type AccessibilityActionEvent,
  type NativeScrollEvent,
  type NativeSyntheticEvent,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  View,
} from 'react-native';

import { Icon, ratingIcon } from '@/components/icons';
import { fonts, radius, useColors } from '@/theme';

/** A rating, or `null` for "not rated". */
export type Rating = number | null;

/** What the wheel offers, from top to bottom. */
const VALUES: readonly Rating[] = [null, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
const ROW = 40;
const HEIGHT = ROW * 5;
const BAND = 48;

function indexOf(value: Rating): number {
  const index = VALUES.indexOf(value);
  return index < 0 ? 0 : index;
}

/** How a row looks from its distance to the chosen one. */
function look(distance: number): { icon: number; font: number; opacity: number } {
  if (distance === 0) return { icon: 30, font: 30, opacity: 1 };
  if (distance === 1) return { icon: 22, font: 21, opacity: 0.6 };
  return { icon: 18, font: 17, opacity: 0.3 };
}

/**
 * Wheel to choose a rating from 1 to 10, like the one that sets an alarm: the row
 * under the band is the choice. The first row removes the rating.
 */
export function RatingWheel({ value, onChange }: { value: Rating; onChange: (value: Rating) => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  const scroll = useRef<ComponentRef<typeof ScrollView>>(null);
  const [index, setIndex] = useState(() => indexOf(value));
  const current = useRef(index);

  // A value set from outside, such as the stored rating once it is read.
  useEffect(() => {
    const target = indexOf(value);
    if (target !== current.current) {
      current.current = target;
      setIndex(target);
      scroll.current?.scrollTo({ y: target * ROW, animated: false });
    }
  }, [value]);

  const onScroll = (event: NativeSyntheticEvent<NativeScrollEvent>) => {
    const raw = Math.round(event.nativeEvent.contentOffset.y / ROW);
    const next = Math.min(VALUES.length - 1, Math.max(0, raw));
    if (next !== current.current) {
      current.current = next;
      setIndex(next);
      onChange(VALUES[next] ?? null);
    }
  };

  const moveTo = (target: number) => {
    if (target < 0 || target >= VALUES.length) return;
    scroll.current?.scrollTo({ y: target * ROW, animated: true });
  };

  const onAccessibilityAction = (event: AccessibilityActionEvent) => {
    if (event.nativeEvent.actionName === 'increment') moveTo(current.current + 1);
    if (event.nativeEvent.actionName === 'decrement') moveTo(current.current - 1);
  };

  const chosen = VALUES[index] ?? null;
  return (
    <View
      accessible
      accessibilityRole="adjustable"
      accessibilityLabel={t('fiche.wheel')}
      accessibilityValue={{
        text: chosen === null ? t('fiche.unrated') : t('fiche.ratingValue', { rating: chosen, name: t(`fiche.scale.n${chosen}.name`) }),
      }}
      accessibilityActions={[{ name: 'increment' }, { name: 'decrement' }]}
      onAccessibilityAction={onAccessibilityAction}
      style={[styles.wheel, { backgroundColor: colors.field, borderColor: colors.divider }]}
    >
      <View style={[styles.band, { backgroundColor: colors.divider }]} />
      <ScrollView
        ref={scroll}
        showsVerticalScrollIndicator={false}
        nestedScrollEnabled
        snapToInterval={ROW}
        decelerationRate="fast"
        scrollEventThrottle={16}
        contentOffset={{ x: 0, y: index * ROW }}
        contentContainerStyle={styles.rows}
        onScroll={onScroll}
      >
        {VALUES.map((rating, position) => {
          const { icon, font, opacity } = look(Math.abs(position - index));
          const selected = position === index;
          const color = selected ? colors.accentText : colors.text;
          return (
            <Pressable key={rating ?? 'none'} onPress={() => moveTo(position)} style={[styles.row, { opacity }]}>
              <View style={styles.icon}>
                {rating === null ? null : <Icon name={ratingIcon(rating)} color={color} size={icon} />}
              </View>
              <Text
                style={[
                  styles.number,
                  { fontFamily: selected ? fonts.title : fonts.titleSemibold, fontSize: font, color },
                ]}
              >
                {rating ?? '–'}
              </Text>
            </Pressable>
          );
        })}
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  wheel: { height: HEIGHT, borderWidth: 1, borderRadius: radius.card, overflow: 'hidden' },
  band: {
    position: 'absolute',
    left: 8,
    right: 8,
    top: (HEIGHT - BAND) / 2,
    height: BAND,
    borderRadius: radius.control,
  },
  // The first and the last row can reach the band.
  rows: { paddingVertical: (HEIGHT - ROW) / 2 },
  row: { height: ROW, flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 14 },
  icon: { width: 40, alignItems: 'flex-end' },
  number: { width: 40, lineHeight: ROW },
});
