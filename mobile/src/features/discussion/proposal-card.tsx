import { useRouter } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { useSettings } from '@/api/hooks';
import { Icon, Star } from '@/components/icons';
import { OnPlatformLine, VodLine, useMyPlatform, useVod } from '@/features/streaming/on-platform';
import { LibraryBadge } from '@/features/titles/library-state';
import { titleMeta } from '@/features/titles/media';
import { Poster } from '@/features/titles/poster';
import { UpcomingLine } from '@/features/titles/upcoming-line';
import { canAdd } from '@/features/watchlist/kept';
import { WatchButton } from '@/features/watchlist/watch-button';
import { currentLanguage } from '@/i18n';
import { formatRating } from '@/lib/format';
import { openHomePage } from '@/lib/links';
import { fonts, radius, spacing, useColors } from '@/theme';

type Proposal = Schemas['Proposal'];

/**
 * A title the agent proposes: what it is, why it was picked, and its state. Adding goes
 * through the confirmation sheet, like everywhere else.
 */
export function ProposalCard({
  proposal,
  onOpen,
  onAdd,
  forPeople = 1,
}: {
  proposal: Proposal;
  onOpen: () => void;
  /** Absent: the proposal is read, not added. */
  onAdd?: () => void;
  /** How many people the conversation is for: the reason then speaks to them all. */
  forPeople?: number;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const router = useRouter();
  const { title } = proposal;
  // The one episode the person described: the card leads to it rather than to an addition.
  const episode = proposal.episode ?? null;
  const platform = useMyPlatform(title.mediaType, title.tmdbId);
  const vod = useVod(title.mediaType, title.tmdbId);
  const rating = title.tmdbRating == null ? null : formatRating(title.tmdbRating, currentLanguage());
  return (
    <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      <View style={styles.head}>
        <Poster title={title.title} posterUrl={title.posterUrl} size="small" />
        <View style={styles.headText}>
          <Text accessibilityRole="button" onPress={onOpen} style={[styles.title, { color: colors.text }]}>
            {title.title}
          </Text>
          <Text style={[styles.meta, { color: colors.muted }]}>{titleMeta(t, title)}</Text>
          {episode ? (
            <Text style={[styles.episode, { color: colors.accentText }]}>
              {[t('episodes.episodeOf', { season: episode.season, episode: episode.number }), episode.name]
                .filter((part) => !!part)
                .join(' · ')}
            </Text>
          ) : null}
          {title.upcoming ? <UpcomingLine upcoming={title.upcoming} /> : null}
          {vod ? <VodLine /> : platform ? <OnPlatformLine on={platform.on} home={platform.home} /> : null}
          <View style={styles.footer}>
            {rating === null ? (
              <View />
            ) : (
              <View accessible accessibilityLabel={t('media.rating', { rating })} style={styles.rating}>
                <Star color={colors.accentText} size={14} />
                <Text style={[styles.ratingText, { color: colors.text }]}>{rating}</Text>
              </View>
            )}
            {episode ? (
              <Pressable
                accessibilityRole="button"
                onPress={() =>
                  router.push({
                    pathname: '/episode',
                    params: { tmdbId: title.tmdbId, season: episode.season, episode: episode.number },
                  })
                }
                style={({ pressed }) => [styles.add, { backgroundColor: colors.accent }, pressed && styles.pressed]}
              >
                <Text style={[styles.addText, { color: colors.onAccent }]}>{t('episodes.see')}</Text>
              </Pressable>
            ) : (
              <ProposalAction
                proposal={proposal}
                onAdd={onAdd}
                onSubscription={platform !== undefined || vod !== undefined}
                watchUrl={vod?.watchUrl ?? undefined}
              />
            )}
          </View>
        </View>
      </View>
      <View style={[styles.why, { backgroundColor: colors.background }]}>
        <View style={styles.whyHead}>
          {forPeople > 1 ? <Icon name="people" color={colors.accentText} size={14} strokeWidth={2.2} /> : null}
          <Text style={[styles.whyLabel, { color: colors.accentText }]}>
            {t(forPeople > 2 ? 'discussion.whyAll' : forPeople === 2 ? 'discussion.whyBoth' : 'discussion.why')}
          </Text>
        </View>
        <Text style={[styles.reason, { color: colors.text }]}>{proposal.reason}</Text>
      </View>
    </View>
  );
}

/** The state of the title when it has one in the library; otherwise what can be done with the proposal. */
function ProposalAction({
  proposal,
  onAdd,
  onSubscription,
  watchUrl,
}: {
  proposal: Proposal;
  onAdd?: () => void;
  /** Included in one of the person's subscriptions, or on demand: kept to watch rather than added. */
  onSubscription: boolean;
  /** On demand, with a page to watch it on: it opens there. */
  watchUrl?: string;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const settings = useSettings();
  const { status, title } = proposal;
  // Without Radarr, or Sonarr, there is no library: the title is kept to watch on a platform.
  // On a subscription, there is nothing to download: it is kept to watch. Adding stays on its page.
  const toWatch = onSubscription && title.library.status === 'absent' && status === 'proposed';
  if (watchUrl && title.library.status === 'absent' && status === 'proposed') {
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t('streaming.watchTitle', { title: title.title })}
        onPress={() => openHomePage(watchUrl)}
        style={({ pressed }) => [styles.add, { backgroundColor: colors.accent }, pressed && styles.pressed]}
      >
        <Text style={[styles.addText, { color: colors.onAccent }]}>{t('streaming.watch')}</Text>
      </Pressable>
    );
  }
  if (!canAdd(settings.data, title.mediaType) || toWatch) {
    return <WatchButton mediaType={title.mediaType} tmdbId={title.tmdbId} title={title.title} compact />;
  }
  if (title.library.status !== 'absent') return <LibraryBadge state={title.library} upcoming={title.upcoming} />;
  if (status === 'adding') return <ActivityIndicator color={colors.muted} />;
  if (!onAdd) return null;
  if (status === 'proposed' || status === 'failed') {
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={t('library.addTitle', { title: title.title })}
        onPress={onAdd}
        style={({ pressed }) => [styles.add, { backgroundColor: colors.accent }, pressed && styles.pressed]}
      >
        <Text style={[styles.addText, { color: colors.onAccent }]}>
          {status === 'failed' ? t('common.retry') : t(title.upcoming ? 'upcoming.preorder' : 'library.add')}
        </Text>
      </Pressable>
    );
  }
  const label = status === 'added' ? 'discussion.added' : status === 'expired' ? 'discussion.expired' : 'discussion.dismissed';
  return <Text style={[styles.state, { color: status === 'added' ? colors.success : colors.muted }]}>{t(label)}</Text>;
}

const styles = StyleSheet.create({
  card: { borderRadius: radius.card, borderWidth: 1, padding: spacing.m, gap: 10 },
  head: { flexDirection: 'row', gap: spacing.m },
  headText: { flex: 1, gap: 3 },
  title: { fontFamily: fonts.semibold, fontSize: 16, lineHeight: 21 },
  meta: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  episode: { fontFamily: fonts.semibold, fontSize: 13, lineHeight: 18 },
  footer: {
    marginTop: 'auto',
    minHeight: 44,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: spacing.s,
  },
  rating: { flexDirection: 'row', alignItems: 'center', gap: 4 },
  ratingText: { fontFamily: fonts.semibold, fontSize: 14 },
  add: { height: 44, paddingHorizontal: 18, borderRadius: radius.control, alignItems: 'center', justifyContent: 'center' },
  addText: { fontFamily: fonts.semibold, fontSize: 15 },
  state: { fontFamily: fonts.regular, fontSize: 15 },
  why: { borderRadius: 8, paddingVertical: 10, paddingHorizontal: spacing.m, gap: 4 },
  whyHead: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  whyLabel: { fontFamily: fonts.semibold, fontSize: 12 },
  reason: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
  pressed: { opacity: 0.55 },
});
