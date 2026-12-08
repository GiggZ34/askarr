import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, ScrollView, StyleSheet, Text, View } from 'react-native';

import { useStreaming, useWatchlist } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Divider, LoadError, Paragraph } from '@/components/ui';
import { platformLabel } from '@/features/streaming/choice';
import { titleMeta } from '@/features/titles/media';
import { Poster } from '@/features/titles/poster';
import { fonts, spacing, useColors } from '@/theme';

import { type WatchlistItem, onPlatform, platformFilters } from './kept';

/** The titles kept to watch, the last first, with a filter by subscription. */
export function WatchlistView({ onOpen }: { onOpen: (item: WatchlistItem) => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  const list = useWatchlist();
  const streaming = useStreaming();
  const [platform, setPlatform] = useState<string | null>(null);
  if (list.isError) return <LoadError error={list.error} onRetry={() => void list.refetch()} />;
  if (!list.data) return null;

  const items = list.data.items;
  const home = streaming.data?.country ?? '';
  const filters = platformFilters(items, home);
  // A filter whose last title left the list is dropped.
  const chosen = filters.some((filter) => filter.key === platform) ? platform : null;
  const shown = onPlatform(items, chosen);
  if (items.length === 0) return <Paragraph>{t('watchlist.empty')}</Paragraph>;

  return (
    <View style={styles.list}>
      {filters.length > 0 ? (
        <ScrollView horizontal showsHorizontalScrollIndicator={false} style={styles.strip} contentContainerStyle={styles.chips}>
          {[{ key: null, label: t('watchlist.all') }, ...filters].map((filter) => {
            const selected = filter.key === chosen;
            return (
              <Pressable
                key={filter.key ?? 'all'}
                accessibilityRole="button"
                accessibilityState={{ selected }}
                onPress={() => setPlatform(filter.key)}
                style={({ pressed }) => [
                  styles.chip,
                  selected
                    ? { backgroundColor: colors.accent, borderColor: colors.accent }
                    : { backgroundColor: colors.surface, borderColor: colors.border },
                  pressed && styles.pressed,
                ]}
              >
                <Text style={[styles.chipText, { color: selected ? colors.onAccent : colors.text }]}>{filter.label}</Text>
              </Pressable>
            );
          })}
        </ScrollView>
      ) : null}
      <View>
        {shown.map((item, index) => {
          const first = item.onSubscriptions[0];
          return (
            <View key={`${item.mediaType}:${item.tmdbId}`}>
              {index > 0 ? <Divider /> : null}
              <Pressable
                accessibilityRole="button"
                onPress={() => onOpen(item)}
                style={({ pressed }) => [styles.row, pressed && styles.pressed]}
              >
                <Poster title={item.title} posterUrl={item.posterUrl} size="thumb" />
                <View style={styles.text}>
                  <Text style={[styles.title, { color: colors.text }]} numberOfLines={2}>
                    {item.title}
                  </Text>
                  <Text style={[styles.meta, { color: colors.muted }]}>{titleMeta(t, item)}</Text>
                  {first ? (
                    <View style={styles.on}>
                      <Icon name="tv" color={colors.success} size={14} strokeWidth={2.2} />
                      <Text style={[styles.onText, { color: colors.success }]}>
                        {t('streaming.on', { platform: platformLabel(first, home) })}
                      </Text>
                    </View>
                  ) : null}
                </View>
                <Icon name="chevronRight" color={colors.faint} size={16} strokeWidth={2.4} />
              </Pressable>
            </View>
          );
        })}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  list: { gap: spacing.m },
  strip: { flexGrow: 0, marginHorizontal: -spacing.l },
  chips: { paddingHorizontal: spacing.l, gap: spacing.s },
  chip: { height: 36, borderWidth: 1, borderRadius: 18, paddingHorizontal: 14, justifyContent: 'center' },
  chipText: { fontFamily: fonts.regular, fontSize: 14 },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, paddingVertical: 10 },
  text: { flex: 1, gap: 3 },
  title: { fontFamily: fonts.semibold, fontSize: 16 },
  meta: { fontFamily: fonts.regular, fontSize: 13 },
  on: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  onText: { fontFamily: fonts.semibold, fontSize: 13 },
  pressed: { opacity: 0.55 },
});
