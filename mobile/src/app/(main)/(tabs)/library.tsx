import { useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, useWindowDimensions, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { useManualRefresh, useSettings } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Paragraph, Screen, Title } from '@/components/ui';
import { FilterChips } from '@/features/library/filter-chips';
import { type ShelfFilter, type ShelfItem, useShelf } from '@/features/library/shelf';
import { ShelfSection } from '@/features/library/shelf-section';
import { fonts, spacing, useColors } from '@/theme';

/** What Radarr and Sonarr hold, films then series, and what was watched elsewhere. */
export default function LibraryScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const { width } = useWindowDimensions();
  const [filter, setFilter] = useState<ShelfFilter>('all');
  const movies = useShelf('movie', filter);
  const series = useShelf('tv', filter);
  const settings = useSettings();
  // Only a server connected to qBittorrent knows what it shares.
  const shares = Boolean(settings.data?.qbittorrent?.url) && settings.data?.qbittorrent?.apiKey.isSet === true;
  const { refreshing, refresh } = useManualRefresh(() => Promise.all([movies.refetch(), series.refetch()]));

  const open = (item: ShelfItem) => router.push(`/title/${item.mediaType}/${item.tmdbId}`);
  const seeAll = (type: Schemas['MediaType']) => router.push({ pathname: '/library/[type]', params: { type, filter } });
  // Nothing at all, and both services answered: the library itself is empty.
  const empty =
    filter === 'all' &&
    [movies, series].every((shelf) => !shelf.isPending && !shelf.isError && shelf.items.length === 0 && shelf.unread.length === 0);

  return (
    <Screen inset refreshing={refreshing} onRefresh={refresh}>
      <View style={styles.head}>
        <Title size={34}>{t('shelf.title')}</Title>
        {shares ? (
          <Pressable
            accessibilityRole="button"
            onPress={() => router.push('/sharing')}
            style={({ pressed }) => [styles.link, pressed && styles.pressed]}
          >
            <Icon name="send" color={colors.accentText} size={18} strokeWidth={2.2} />
            <Text style={[styles.linkText, { color: colors.accentText }]}>{t('sharing.title')}</Text>
          </Pressable>
        ) : null}
      </View>
      <FilterChips value={filter} onChange={setFilter} />
      {empty ? (
        <Paragraph>{t('shelf.empty')}</Paragraph>
      ) : (
        <>
          <ShelfSection
            mediaType="movie"
            shelf={movies}
            width={width - spacing.l * 2}
            onOpen={open}
            onSeeAll={() => seeAll('movie')}
          />
          <ShelfSection
            mediaType="tv"
            shelf={series}
            width={width - spacing.l * 2}
            onOpen={open}
            onSeeAll={() => seeAll('tv')}
          />
        </>
      )}
    </Screen>
  );
}

const styles = StyleSheet.create({
  head: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: spacing.m },
  link: { flexDirection: 'row', alignItems: 'center', gap: 6, minHeight: 44 },
  linkText: { fontFamily: fonts.semibold, fontSize: 15 },
  pressed: { opacity: 0.55 },
});
