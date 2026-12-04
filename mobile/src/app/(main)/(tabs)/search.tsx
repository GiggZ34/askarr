import { useRouter } from 'expo-router';
import { type ReactElement, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ActivityIndicator,
  FlatList,
  Keyboard,
  Pressable,
  RefreshControl,
  StyleSheet,
  Text,
  TextInput,
  useWindowDimensions,
  View,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError } from '@/api/client';
import { type SearchScope, useManualRefresh, useRefreshTitleShelves, useTitleSearch } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Failure, Notice, Paragraph, Row, Section, Segmented, Title } from '@/components/ui';
import { TILE_GAP, tileWidth } from '@/features/library/shelf-tile';
import { AddSheet } from '@/features/titles/add-sheet';
import { DiscoverSection } from '@/features/titles/discover-section';
import { DiscoverTile } from '@/features/titles/discover-tile';
import type { Title as TitleData } from '@/features/titles/media';
import { type ShelfSpec, shelvesFor, uniqueTitles } from '@/features/titles/shelves';
import { fonts, radius, spacing, useColors } from '@/theme';

const TYPING_PAUSE_MS = 350;

function useDebounced<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(value), delayMs);
    return () => clearTimeout(timer);
  }, [value, delayMs]);
  return debounced;
}

function titleKey(title: TitleData): string {
  return `${title.mediaType}-${title.tmdbId}`;
}

/**
 * Titles to discover on shelves, as in the Library, and a search that shows its results
 * as the same tiles. A title that is not in the library is added from its tile.
 */
export default function SearchScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const { width } = useWindowDimensions();
  const room = width - spacing.l * 2;
  const [text, setText] = useState('');
  const [scope, setScope] = useState<SearchScope>('all');
  const [adding, setAdding] = useState<TitleData | null>(null);
  const query = useDebounced(text.trim(), TYPING_PAUSE_MS);
  const searching = query !== '';
  const search = useTitleSearch(query, scope);
  const refreshShelves = useRefreshTitleShelves();
  const { refreshing, refresh } = useManualRefresh(() => (searching ? search.refetch() : refreshShelves()));
  const titles = uniqueTitles(search.data?.pages);

  // The keyboard is put away first: left open, it would come back over the results on return.
  const open = (title: TitleData) => {
    Keyboard.dismiss();
    router.push({
      pathname: '/title/[mediaType]/[tmdbId]',
      params: { mediaType: title.mediaType, tmdbId: String(title.tmdbId) },
    });
  };
  const confirm = (title: TitleData) => {
    Keyboard.dismiss();
    setAdding(title);
  };
  const seeAll = (spec: ShelfSpec) =>
    router.push({ pathname: '/shelf/[shelf]', params: { shelf: spec.shelf, ...(spec.type ? { type: spec.type } : {}) } });

  let body: ReactElement | undefined;
  if (!searching) {
    body = (
      <View style={styles.shelves}>
        {shelvesFor(scope).map((spec, index) => (
          <DiscoverSection
            key={`${spec.shelf}-${spec.type ?? 'all'}`}
            spec={spec}
            width={room}
            onOpen={open}
            onAdd={confirm}
            onSeeAll={() => seeAll(spec)}
            // One message is enough when TMDB cannot be reached: the first shelf carries it.
            onError={index === 0 ? (error, retry) => <SearchFailure error={error} onRetry={retry} /> : undefined}
          />
        ))}
        <Section rows>
          <Row label={t('search.journal')} icon="list" onPress={() => router.push('/journal')} />
        </Section>
      </View>
    );
  } else if (search.isPending) {
    body = <ActivityIndicator color={colors.muted} style={styles.waiting} />;
  } else if (search.isError) {
    body = <SearchFailure error={search.error} onRetry={() => void search.refetch()} />;
  } else if (titles.length === 0) {
    body = <Paragraph>{t('search.noResult', { query })}</Paragraph>;
  }

  return (
    <View style={[styles.flex, { backgroundColor: colors.background }]}>
      <FlatList
        data={searching && !search.isError ? titles : []}
        keyExtractor={titleKey}
        numColumns={2}
        columnWrapperStyle={styles.row}
        renderItem={({ item }) => (
          <DiscoverTile title={item} width={tileWidth(room)} onOpen={() => open(item)} onAdd={() => confirm(item)} />
        )}
        ListHeaderComponent={
          <View style={styles.header}>
            <Title size={34}>{t('search.title')}</Title>
            <SearchField value={text} onChange={setText} />
            <Segmented
              label={t('search.scope')}
              options={[
                { value: 'all', label: t('search.all') },
                { value: 'movie', label: t('search.movies') },
                { value: 'tv', label: t('search.series') },
              ]}
              selected={scope}
              onSelect={setScope}
            />
            {searching && titles.length > 0 ? (
              <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
                {t('discover.results')}
              </Text>
            ) : null}
          </View>
        }
        ListEmptyComponent={body}
        ListFooterComponent={search.isFetchingNextPage ? <ActivityIndicator color={colors.muted} /> : undefined}
        onEndReached={() => {
          if (searching && search.hasNextPage && !search.isFetchingNextPage) void search.fetchNextPage();
        }}
        onEndReachedThreshold={0.5}
        contentContainerStyle={[styles.content, { paddingTop: insets.top + spacing.xl }]}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        // Lets the end of the list scroll above the keyboard.
        automaticallyAdjustKeyboardInsets
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} tintColor={colors.muted} />}
      />
      <AddSheet title={adding} onClose={() => setAdding(null)} />
    </View>
  );
}

function SearchField({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View style={[styles.field, { backgroundColor: colors.field, borderColor: colors.border }]}>
      <Icon name="search" color={colors.muted} strokeWidth={2.2} />
      <TextInput
        accessibilityLabel={t('search.placeholder')}
        placeholder={t('search.placeholder')}
        placeholderTextColor={colors.faint}
        value={value}
        onChangeText={onChange}
        autoCapitalize="none"
        autoCorrect={false}
        returnKeyType="search"
        maxLength={200}
        style={[styles.input, { color: colors.text }]}
      />
      {value === '' ? null : (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('search.clear')}
          hitSlop={12}
          onPress={() => onChange('')}
        >
          <Icon name="cross" color={colors.muted} size={18} strokeWidth={2.2} />
        </Pressable>
      )}
    </View>
  );
}

function SearchFailure({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useTranslation();
  const router = useRouter();
  // The only setting a search needs is the TMDB key.
  if (error instanceof ApiError && error.code === 'setting_missing') {
    return (
      <View style={styles.failure}>
        <Notice tone="warning">{t('search.tmdbMissing')}</Notice>
        <ButtonRow>
          <Button
            title={t('add.fix', { service: t('services.tmdb') })}
            variant="secondary"
            onPress={() => router.push({ pathname: '/connection/[service]', params: { service: 'tmdb' } })}
          />
        </ButtonRow>
      </View>
    );
  }
  return <Failure error={error} onRetry={onRetry} />;
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  content: { padding: spacing.l, paddingBottom: spacing.xl, gap: spacing.l },
  row: { gap: TILE_GAP },
  shelves: { gap: spacing.xl },
  heading: { fontFamily: fonts.title, fontSize: 22, lineHeight: 28, letterSpacing: -0.3, marginTop: 6 },
  header: { gap: 14, marginBottom: 6 },
  field: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 10,
    height: 48,
    borderWidth: 1,
    borderRadius: radius.card,
    paddingHorizontal: 14,
  },
  input: { flex: 1, height: 46, padding: 0, fontFamily: fonts.regular, fontSize: 16 },
  waiting: { paddingVertical: spacing.xl },
  failure: { gap: spacing.m },
  pressed: { opacity: 0.55 },
});
