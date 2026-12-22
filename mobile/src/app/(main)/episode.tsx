import { Stack, useLocalSearchParams } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { Image, StyleSheet, Text, View } from 'react-native';

import { useManualRefresh, useSeason, useSettings, useTakeEpisodes } from '@/api/hooks';
import { Button, ButtonRow, Failure, LoadError, Loading, Notice, Paragraph, Screen, Section } from '@/components/ui';
import { EpisodeState } from '@/features/titles/episode-state';
import { canTake, episodeMeta, episodeName } from '@/features/titles/episodes';
import { canAdd } from '@/features/watchlist/kept';
import { currentLanguage } from '@/i18n';
import { fonts, radius, useColors } from '@/theme';

/** One episode of a series: its picture, what happens in it, where it is, and asking for it. */
export default function EpisodeScreen() {
  const { t } = useTranslation();
  const colors = useColors();
  const params = useLocalSearchParams<{ tmdbId: string; season: string; episode: string }>();
  const tmdbId = Number(params.tmdbId);
  const number = Number(params.season);
  const wanted = Number(params.episode);
  // The episodes of a season are read together: the page of the season has them already.
  const season = useSeason(tmdbId, number);
  const settings = useSettings();
  const take = useTakeEpisodes();
  const { refreshing, refresh } = useManualRefresh(season.refetch);

  if (season.isPending) return <Loading />;
  if (season.isError) return <LoadError error={season.error} onRetry={() => void season.refetch()} />;

  const episode = season.data.episodes.find((known) => known.number === wanted);
  const heading = t('episodes.episodeOf', { season: number, episode: wanted });
  if (!episode) {
    return (
      <Screen>
        <Stack.Screen options={{ title: heading }} />
        <Paragraph>{t('episodes.none')}</Paragraph>
      </Screen>
    );
  }

  // A server one version behind does not say: it is taken as known.
  const known = season.data.libraryKnown ?? true;
  const name = episodeName(t, episode);
  const meta = [season.data.title, episodeMeta(t, episode, currentLanguage())].filter((part) => part !== '').join(' · ');
  return (
    <Screen
      refreshing={refreshing}
      onRefresh={refresh}
      footer={
        known && canAdd(settings.data, 'tv') && canTake(episode) ? (
          <ButtonRow>
            <Button
              icon="arrowDown"
              title={t('episodes.takeEpisode')}
              loading={take.isPending}
              onPress={() => take.mutate({ tmdbId, season: number, episode: wanted })}
            />
          </ButtonRow>
        ) : undefined
      }
    >
      <Stack.Screen options={{ title: heading }} />
      {episode.stillUrl ? (
        <Image
          source={{ uri: episode.stillUrl }}
          accessibilityLabel={t('media.backdrop', { title: name })}
          resizeMode="cover"
          style={[styles.still, { backgroundColor: colors.divider }]}
        />
      ) : null}
      <View style={styles.head}>
        <Text accessibilityRole="header" style={[styles.name, { color: colors.text }]}>
          {name}
        </Text>
        <Text style={[styles.meta, { color: colors.muted }]}>{meta}</Text>
      </View>
      <Text style={[styles.overview, { color: episode.overview ? colors.text : colors.muted }]}>
        {episode.overview ?? t('episodes.noOverview')}
      </Text>
      {known ? (
        <Section>
          <EpisodeState episode={episode} />
        </Section>
      ) : (
        <Notice tone="warning">{t('episodes.unknown')}</Notice>
      )}
      {take.isError ? <Failure error={take.error} onRetry={() => take.reset()} /> : null}
    </Screen>
  );
}

const styles = StyleSheet.create({
  still: { width: '100%', aspectRatio: 16 / 9, borderRadius: radius.card },
  head: { gap: 4 },
  name: { fontFamily: fonts.title, fontSize: 24, lineHeight: 28, letterSpacing: -0.4 },
  meta: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 19 },
  overview: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 23 },
});
