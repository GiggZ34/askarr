import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text } from 'react-native';

import { useKeepToWatch, useWatchlist } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow } from '@/components/ui';
import type { MediaType } from '@/features/titles/media';
import { fonts, radius, useColors } from '@/theme';

import { isKept } from './kept';

/**
 * Keeps a title to watch, or takes it off the list. `compact` sits in a proposal card;
 * otherwise it takes the width of the page of a title.
 */
export function WatchButton({
  mediaType,
  tmdbId,
  title,
  compact = false,
}: {
  mediaType: MediaType;
  tmdbId: number;
  title: string;
  compact?: boolean;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const list = useWatchlist();
  const keep = useKeepToWatch();
  const kept = isKept(list.data?.items, mediaType, tmdbId);
  const toggle = () => keep.mutate({ mediaType, tmdbId, keep: !kept });
  const busy = keep.isPending || (keep.isSuccess && list.isFetching);

  if (!compact) {
    return (
      <ButtonRow>
        <Button
          icon={kept ? 'tick' : 'bookmark'}
          title={t(kept ? 'watchlist.kept' : 'watchlist.keep')}
          variant={kept ? 'secondary' : 'primary'}
          loading={busy}
          onPress={toggle}
        />
      </ButtonRow>
    );
  }
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ selected: kept, busy }}
      accessibilityLabel={t(kept ? 'watchlist.keptTitle' : 'watchlist.keepTitle', { title })}
      onPress={toggle}
      disabled={busy}
      style={({ pressed }) => [
        styles.compact,
        kept
          ? { backgroundColor: colors.successBackground, borderColor: colors.successBackground }
          : { backgroundColor: colors.surface, borderColor: colors.border },
        pressed && styles.pressed,
      ]}
    >
      {busy ? (
        <ActivityIndicator color={colors.muted} />
      ) : (
        <>
          <Icon
            name={kept ? 'tick' : 'bookmark'}
            color={kept ? colors.success : colors.accentText}
            size={18}
            strokeWidth={2.2}
          />
          <Text style={[styles.text, { color: kept ? colors.success : colors.accentText }]}>
            {t(kept ? 'watchlist.kept' : 'watchlist.keep')}
          </Text>
        </>
      )}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  compact: {
    height: 44,
    minWidth: 120,
    paddingHorizontal: 14,
    borderRadius: radius.control,
    borderWidth: 1,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 6,
  },
  text: { fontFamily: fonts.semibold, fontSize: 15 },
  pressed: { opacity: 0.55 },
});
