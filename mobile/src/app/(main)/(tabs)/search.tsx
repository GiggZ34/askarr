import { useRouter } from 'expo-router';
import { Fragment, type ReactElement, useEffect, useMemo, useState } from 'react';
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
  View,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError } from '@/api/client';
import { type SearchScope, useAdditions, useManualRefresh, useTitleSearch } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Divider, Failure, Notice, Paragraph, Section, Segmented, Title } from '@/components/ui';
import { AddSheet } from '@/features/titles/add-sheet';
import { AdditionRow } from '@/features/titles/addition-row';
import type { Title as TitleData } from '@/features/titles/media';
import { TitleCard } from '@/features/titles/title-card';
import { fonts, radius, spacing, useColors } from '@/theme';

const TYPING_PAUSE_MS = 350;
const RECENT_COUNT = 3;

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

export default function SearchScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const [text, setText] = useState('');
  const [scope, setScope] = useState<SearchScope>('all');
  const [adding, setAdding] = useState<TitleData | null>(null);
  const query = useDebounced(text.trim(), TYPING_PAUSE_MS);
  const searching = query !== '';
  const search = useTitleSearch(query, scope);
  const additions = useAdditions();
  const { refreshing, refresh } = useManualRefresh(() => (searching ? search.refetch() : additions.refetch()));

  // TMDB may repeat a title from one page to the next.
  const titles = useMemo(() => {
    const seen = new Set<string>();
    return (search.data?.pages.flatMap((page) => page.items) ?? []).filter((title) => {
      const key = titleKey(title);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  }, [search.data]);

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

  let body: ReactElement | undefined;
  if (!searching) {
    body = <RecentAdditions additions={additions} onOpen={open} onJournal={() => router.push('/journal')} />;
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
        renderItem={({ item }) => <TitleCard title={item} onOpen={() => open(item)} onAdd={() => confirm(item)} />}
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

/** What the page shows before a search: the last titles added and the way to the journal. */
function RecentAdditions({
  additions,
  onOpen,
  onJournal,
}: {
  additions: ReturnType<typeof useAdditions>;
  onOpen: (title: TitleData) => void;
  onJournal: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  if (additions.isPending) return <ActivityIndicator color={colors.muted} style={styles.waiting} />;
  if (additions.isError) return <Failure error={additions.error} onRetry={() => void additions.refetch()} />;

  const attempts = additions.data.pages[0]?.items ?? [];
  if (attempts.length === 0) return <Paragraph>{t('search.intro')}</Paragraph>;
  // A title added again after it left the library is shown once, at its latest addition.
  const seen = new Set<string>();
  const recent = attempts
    .filter((addition) => {
      const key = titleKey(addition.title);
      if (addition.outcome !== 'added' || seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .slice(0, RECENT_COUNT);
  return (
    <Section title={t('search.recent')} rows>
      {recent.map((addition) => (
        <Fragment key={addition.id}>
          <AdditionRow addition={addition} show="state" onPress={() => onOpen(addition.title)} />
          <Divider />
        </Fragment>
      ))}
      <Pressable
        accessibilityRole="button"
        onPress={onJournal}
        style={({ pressed }) => [styles.journal, pressed && styles.pressed]}
      >
        <Text style={[styles.journalText, { color: colors.accentText }]}>{t('search.fullJournal')}</Text>
        <Icon name="chevronRight" color={colors.accentText} size={16} strokeWidth={2.4} />
      </Pressable>
    </Section>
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
  content: { padding: spacing.l, paddingBottom: spacing.xl, gap: spacing.m },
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
  journal: { flexDirection: 'row', alignItems: 'center', gap: 10, minHeight: 52 },
  journalText: { flex: 1, fontFamily: fonts.semibold, fontSize: 16 },
  pressed: { opacity: 0.55 },
});
