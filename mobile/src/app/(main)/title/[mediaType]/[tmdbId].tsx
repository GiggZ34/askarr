import { useLocalSearchParams } from 'expo-router';
import { Fragment, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { useManualRefresh, useTitle } from '@/api/hooks';
import { Star } from '@/components/icons';
import { Divider, LoadError, Loading, Row, Screen, Section } from '@/components/ui';
import { AddSheet } from '@/features/titles/add-sheet';
import { LibraryCard } from '@/features/titles/library-state';
import { type MediaType, titleMeta } from '@/features/titles/media';
import { Poster } from '@/features/titles/poster';
import { currentLanguage } from '@/i18n';
import { formatRating } from '@/lib/format';
import { fonts, spacing, useColors } from '@/theme';

export default function TitleScreen() {
  const { t } = useTranslation();
  const colors = useColors();
  const params = useLocalSearchParams<{ mediaType: string; tmdbId: string }>();
  const mediaType: MediaType = params.mediaType === 'tv' ? 'tv' : 'movie';
  const title = useTitle(mediaType, Number(params.tmdbId));
  const { refreshing, refresh } = useManualRefresh(title.refetch);
  const [confirming, setConfirming] = useState(false);

  if (title.isPending) return <Loading />;
  if (title.isError) return <LoadError error={title.error} onRetry={() => void title.refetch()} />;

  const data = title.data;
  const chips = [...(data.isAnime ? [t('media.anime')] : []), ...data.genres];
  return (
    <>
      <Screen refreshing={refreshing} onRefresh={refresh}>
        <View style={styles.head}>
          <Poster title={data.title} posterUrl={data.posterUrl} size="large" />
          <View style={styles.headText}>
            <Text accessibilityRole="header" style={[styles.title, { color: colors.text }]}>
              {data.title}
            </Text>
            {data.originalTitle && data.originalTitle !== data.title ? (
              <Text style={[styles.meta, { color: colors.muted }]}>{data.originalTitle}</Text>
            ) : null}
            <Text style={[styles.meta, { color: colors.muted }]}>{titleMeta(t, data, data.runtimeMinutes)}</Text>
            {data.tmdbRating == null ? null : (
              <View style={styles.rating}>
                <Star color={colors.accentText} size={16} />
                <Text style={[styles.ratingValue, { color: colors.text }]}>
                  {formatRating(data.tmdbRating, currentLanguage())}
                </Text>
                <Text style={[styles.ratingSource, { color: colors.muted }]}>{t('media.ratingSource')}</Text>
              </View>
            )}
          </View>
        </View>
        {chips.length > 0 ? (
          <View style={styles.chips}>
            {chips.map((chip, index) => {
              const anime = data.isAnime && index === 0;
              return (
                <Text
                  key={chip}
                  style={[
                    styles.chip,
                    anime
                      ? { fontFamily: fonts.semibold, backgroundColor: colors.accent, borderColor: colors.accent, color: colors.onAccent }
                      : { backgroundColor: colors.surface, borderColor: colors.border, color: colors.text },
                  ]}
                >
                  {chip}
                </Text>
              );
            })}
          </View>
        ) : null}
        <LibraryCard
          title={data}
          onAdd={() => setConfirming(true)}
          onRetry={() => void title.refetch()}
          retrying={title.isRefetching}
        />
        {data.overview ? (
          <Section title={t('media.overview')}>
            <Text style={[styles.overview, { color: colors.text }]}>{data.overview}</Text>
          </Section>
        ) : null}
        {data.directors.length > 0 ? (
          <Section title={t(mediaType === 'tv' ? 'media.creators' : 'media.directors')}>
            <Text style={[styles.overview, { color: colors.text }]}>{data.directors.join(', ')}</Text>
          </Section>
        ) : null}
        {data.cast.length > 0 ? (
          <Section title={t('media.cast')} rows>
            {data.cast.map((member, index) => (
              <Fragment key={`${member.name}-${index}`}>
                {index > 0 ? <Divider /> : null}
                <Row label={member.name} value={member.character ?? undefined} />
              </Fragment>
            ))}
          </Section>
        ) : null}
      </Screen>
      <AddSheet title={confirming ? data : null} onClose={() => setConfirming(false)} />
    </>
  );
}

const styles = StyleSheet.create({
  head: { flexDirection: 'row', gap: spacing.l },
  headText: { flex: 1, gap: 6 },
  title: { fontFamily: fonts.title, fontSize: 24, lineHeight: 28, letterSpacing: -0.4 },
  meta: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 19 },
  rating: { marginTop: 'auto', flexDirection: 'row', alignItems: 'center', gap: 5 },
  ratingValue: { fontFamily: fonts.semibold, fontSize: 16 },
  ratingSource: { fontFamily: fonts.regular, fontSize: 13 },
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: spacing.s },
  chip: {
    borderWidth: 1,
    borderRadius: 8,
    overflow: 'hidden',
    paddingVertical: 4,
    paddingHorizontal: 10,
    fontFamily: fonts.regular,
    fontSize: 13,
  },
  overview: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 22 },
});
