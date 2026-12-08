import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import { useStreaming, useWatchlist } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Chips } from '@/components/chips';
import { Divider, LoadError, Paragraph } from '@/components/ui';
import { OnPlatformLine } from '@/features/streaming/on-platform';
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
        <Chips
          options={[
            { value: null, key: 'all', label: t('watchlist.all') },
            ...filters.map((filter) => ({ value: filter.key, key: filter.key, label: filter.label })),
          ]}
          selected={chosen}
          onSelect={setPlatform}
        />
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
                  {first ? <OnPlatformLine on={first} home={home} /> : null}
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
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, paddingVertical: 10 },
  text: { flex: 1, gap: 3 },
  title: { fontFamily: fonts.semibold, fontSize: 16 },
  meta: { fontFamily: fonts.regular, fontSize: 13 },
  pressed: { opacity: 0.55 },
});
