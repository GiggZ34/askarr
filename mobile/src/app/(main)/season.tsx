import { Stack, useLocalSearchParams, useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, View } from 'react-native';

import { useManualRefresh, useSeason, useSettings, useTakeEpisodes } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Divider, Failure, LoadError, Loading, Notice, Paragraph, Screen, Section } from '@/components/ui';
import { OnPlatformLine, useMyPlatform } from '@/features/streaming/on-platform';
import { EpisodeState } from '@/features/titles/episode-state';
import { type Episode, canTake, episodeMeta, episodeName } from '@/features/titles/episodes';
import { canAdd } from '@/features/watchlist/kept';
import { WatchButton } from '@/features/watchlist/watch-button';
import { currentLanguage } from '@/i18n';
import { fonts, spacing, useColors } from '@/theme';

/** One season of a series: its episodes, what the library holds of each, and asking for one or for all. */
export default function SeasonScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const params = useLocalSearchParams<{ tmdbId: string; season: string }>();
  const tmdbId = Number(params.tmdbId);
  const number = Number(params.season);
  const season = useSeason(tmdbId, number);
  const settings = useSettings();
  const take = useTakeEpisodes();
  // On one of the person's subscriptions there is nothing to download: watching comes first.
  const platform = useMyPlatform('tv', tmdbId);
  const { refreshing, refresh } = useManualRefresh(season.refetch);

  if (season.isPending) return <Loading />;
  if (season.isError) return <LoadError error={season.error} onRetry={() => void season.refetch()} />;

  const data = season.data;
  // Without Sonarr there is no library: the episodes are read, not asked for.
  // A server one version behind does not say: it is taken as known.
  const known = data.libraryKnown ?? true;
  const addable = canAdd(settings.data, 'tv') && known;
  const missing = data.episodes.some((episode) => episode.status !== 'available');
  const taking = take.isPending ? take.variables : undefined;

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Stack.Screen options={{ title: t('episodes.seasonOf', { title: data.title, season: number }) }} />
      {platform ? (
        <View style={styles.onPlatform}>
          <OnPlatformLine on={platform.on} home={platform.home} />
          <WatchButton mediaType="tv" tmdbId={tmdbId} title={data.title} />
        </View>
      ) : null}
      {known ? null : <Notice tone="warning">{t('episodes.unknown')}</Notice>}
      {/* Also for a season asked for that holds an episode nothing was asked of. */}
      {addable && (data.monitored ? data.episodes.some(canTake) : missing) ? (
        <ButtonRow>
          <Button
            title={t('episodes.takeSeason')}
            variant={platform ? 'secondary' : 'primary'}
            loading={taking !== undefined && taking.episode == null}
            disabled={taking !== undefined}
            onPress={() => take.mutate({ tmdbId, season: number })}
          />
        </ButtonRow>
      ) : null}
      {data.monitored && missing ? <Notice tone="success">{t('episodes.seasonTaken')}</Notice> : null}
      {take.isError ? <Failure error={take.error} onRetry={() => take.reset()} /> : null}
      {data.episodes.length === 0 ? (
        <Paragraph>{t('episodes.none')}</Paragraph>
      ) : (
        <Section rows>
          {data.episodes.map((episode, index) => (
            <Fragment key={episode.number}>
              {index > 0 ? <Divider /> : null}
              <EpisodeRow
                episode={episode}
                known={known}
                onOpen={() =>
                  router.push({ pathname: '/episode', params: { tmdbId, season: number, episode: episode.number } })
                }
                taking={taking?.episode === episode.number}
                onTake={
                  addable && canTake(episode) && taking === undefined
                    ? () => take.mutate({ tmdbId, season: number, episode: episode.number })
                    : undefined
                }
              />
            </Fragment>
          ))}
        </Section>
      )}
    </Screen>
  );
}

function EpisodeRow({
  episode,
  known,
  onOpen,
  onTake,
  taking,
}: {
  episode: Episode;
  /** False when Sonarr could not be read: no state is shown. */
  known: boolean;
  onOpen: () => void;
  /** Absent: the episode is there, on its way, to come, or cannot be asked for now. */
  onTake?: () => void;
  taking: boolean;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const meta = episodeMeta(t, episode, currentLanguage());
  return (
    <Pressable accessibilityRole="button" onPress={onOpen} style={({ pressed }) => [styles.row, pressed && styles.pressed]}>
      <Text style={[styles.number, { color: colors.faint }]}>{episode.number}</Text>
      <View style={styles.text}>
        <Text numberOfLines={1} style={[styles.name, { color: colors.text }]}>
          {episodeName(t, episode)}
        </Text>
        {meta ? <Text style={[styles.meta, { color: colors.muted }]}>{meta}</Text> : null}
      </View>
      {taking ? (
        <ActivityIndicator color={colors.muted} />
      ) : onTake ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('episodes.takeNumbered', { episode: episode.number })}
          hitSlop={6}
          onPress={onTake}
          style={({ pressed }) => [styles.take, { borderColor: colors.border }, pressed && styles.pressed]}
        >
          <Icon name="arrowDown" color={colors.accentText} size={20} strokeWidth={2.2} />
        </Pressable>
      ) : !known || episode.status === 'absent' ? null : (
        <EpisodeState episode={episode} />
      )}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  onPlatform: { gap: spacing.m },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 62, paddingVertical: 6 },
  number: { width: 24, fontFamily: fonts.mono, fontSize: 14 },
  text: { flex: 1, gap: 2 },
  name: { fontFamily: fonts.semibold, fontSize: 16 },
  meta: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  take: { width: 40, height: 40, borderRadius: 20, borderWidth: 1, alignItems: 'center', justifyContent: 'center' },
  pressed: { opacity: 0.55 },
});
