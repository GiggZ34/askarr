import { useLocalSearchParams, useRouter } from 'expo-router';
import { type ComponentRef, type ReactNode, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, RefreshControl, ScrollView, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useManualRefresh, useTitle } from '@/api/hooks';
import { Icon, Star } from '@/components/icons';
import { AboveKeyboard, Button, ButtonRow, LoadError, Loading } from '@/components/ui';
import { MyRating } from '@/features/fiches/my-rating';
import { AddSheet } from '@/features/titles/add-sheet';
import { CastStrip } from '@/features/titles/cast-strip';
import { Facts } from '@/features/titles/facts';
import { Gallery } from '@/features/titles/gallery';
import { LibraryBadge, LibraryCard } from '@/features/titles/library-state';
import { type MediaType, serviceFor } from '@/features/titles/media';
import { Poster } from '@/features/titles/poster';
import { TitleHero } from '@/features/titles/title-hero';
import { currentLanguage } from '@/i18n';
import { formatRating, runtimeParts } from '@/lib/format';
import { openWebPage } from '@/lib/links';
import { fonts, spacing, useColors } from '@/theme';

/** Room the back button takes under the status bar. */
const BACK_ROOM = 56;
/** How far the head of the page climbs over the picture. */
const OVERLAP = 56;

function Heading({ children }: { children: string }) {
  const colors = useColors();
  return (
    <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
      {children}
    </Text>
  );
}

/** The page has no navigation bar: this button stays in the corner while it scrolls. */
function BackButton() {
  const { t } = useTranslation();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const router = useRouter();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t('common.back')}
      hitSlop={8}
      onPress={() => (router.canGoBack() ? router.back() : router.replace('/'))}
      style={({ pressed }) => [
        styles.back,
        { top: insets.top + spacing.s, backgroundColor: colors.surface, borderColor: colors.border },
        pressed && styles.pressed,
      ]}
    >
      <Icon name="chevronLeft" color={colors.accentText} strokeWidth={2.4} />
    </Pressable>
  );
}

function Frame({ children }: { children: ReactNode }) {
  const colors = useColors();
  return (
    // The review is at the bottom of the page: on Android it has to end above the keyboard.
    <AboveKeyboard style={{ backgroundColor: colors.background }}>
      {children}
      <BackButton />
    </AboveKeyboard>
  );
}

export default function TitleScreen() {
  const { t } = useTranslation();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const params = useLocalSearchParams<{ mediaType: string; tmdbId: string }>();
  const mediaType: MediaType = params.mediaType === 'tv' ? 'tv' : 'movie';
  const tmdbId = Number(params.tmdbId);
  const title = useTitle(mediaType, tmdbId);
  const { refreshing, refresh } = useManualRefresh(title.refetch);
  const [confirming, setConfirming] = useState(false);
  const scroll = useRef<ComponentRef<typeof ScrollView>>(null);
  // Where "My rating" starts in the page, to scroll to it: the body, then the section in it.
  const bodyTop = useRef(0);
  const ratingTop = useRef(0);

  if (title.isPending) {
    return (
      <Frame>
        <Loading />
      </Frame>
    );
  }
  if (title.isError) {
    return (
      <Frame>
        <View style={[styles.flex, { paddingTop: insets.top + BACK_ROOM }]}>
          <LoadError error={title.error} onRetry={() => void title.refetch()} />
        </View>
      </Frame>
    );
  }

  const data = title.data;
  const language = currentLanguage();
  const status = data.library.status;
  // A server one version behind does not send them.
  const indexers = data.indexers ?? [];
  const trailer = data.trailer;
  const playTrailer = () => {
    if (trailer) openWebPage(trailer.url);
  };

  const chips: { label: string; accent?: boolean }[] = [{ label: t(`media.${data.mediaType}`) }];
  if (data.isAnime) chips.push({ label: t('media.anime'), accent: true });
  if (data.year) chips.push({ label: String(data.year) });
  if (data.runtimeMinutes) {
    const runtime = runtimeParts(data.runtimeMinutes);
    chips.push({ label: t(runtime.hours > 0 ? 'media.runtimeHours' : 'media.runtimeMinutes', runtime) });
  }
  if (data.seasons) chips.push({ label: t(data.seasons > 1 ? 'media.seasonsMany' : 'media.seasonsOne', { n: data.seasons }) });
  if (data.episodes) chips.push({ label: t(data.episodes > 1 ? 'media.episodesMany' : 'media.episodesOne', { n: data.episodes }) });
  for (const genre of data.genres) chips.push({ label: genre });

  const watched = data.fiche
    ? data.fiche.watchedAt
      ? t('fiche.watchedOn', {
          date: new Date(data.fiche.watchedAt).toLocaleDateString(language, { day: 'numeric', month: 'short' }),
        })
      : t('fiche.watched')
    : null;

  return (
    <Frame>
      <ScrollView
        ref={scroll}
        style={styles.flex}
        contentContainerStyle={{ paddingBottom: insets.bottom + spacing.xl }}
        // The picture runs under the status bar.
        contentInsetAdjustmentBehavior="never"
        automaticallyAdjustKeyboardInsets
        keyboardShouldPersistTaps="handled"
        // The review has no key to close the keyboard: dragging the page does.
        keyboardDismissMode="on-drag"
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} tintColor={colors.muted} />}
      >
        <TitleHero title={data.title} backdropUrl={data.backdropUrl} />
        <View
          onLayout={(event) => {
            bodyTop.current = event.nativeEvent.layout.y;
          }}
          style={[styles.body, data.backdropUrl ? { marginTop: -OVERLAP } : null]}
        >
          <View style={styles.head}>
            <View style={[styles.cover, { borderColor: colors.background }]}>
              <Poster title={data.title} posterUrl={data.posterUrl} size="cover" />
            </View>
            <View style={styles.headText}>
              <Text accessibilityRole="header" style={[styles.title, { color: colors.text }]}>
                {data.title}
              </Text>
              {data.directors.length > 0 ? (
                <Text numberOfLines={1} style={[styles.by, { color: colors.muted }]}>
                  {data.directors.slice(0, 2).join(', ')}
                </Text>
              ) : null}
            </View>
          </View>

          <View style={styles.chips}>
            {chips.map((chip, index) => (
              <Text
                key={`${chip.label}-${index}`}
                style={[
                  styles.chip,
                  chip.accent
                    ? { fontFamily: fonts.semibold, backgroundColor: colors.accent, borderColor: colors.accent, color: colors.onAccent }
                    : { backgroundColor: colors.surface, borderColor: colors.border, color: colors.text },
                ]}
              >
                {chip.label}
              </Text>
            ))}
          </View>

          <View style={styles.state}>
            {data.tmdbRating == null ? null : (
              <View
                accessible
                accessibilityLabel={t('media.rating', { rating: formatRating(data.tmdbRating, language) })}
                style={styles.rating}
              >
                <Star color={colors.accentText} size={16} />
                <Text style={[styles.ratingValue, { color: colors.text }]}>{formatRating(data.tmdbRating, language)}</Text>
                <Text style={[styles.ratingSource, { color: colors.muted }]}>{t('media.ratingSource')}</Text>
              </View>
            )}
            <LibraryBadge state={data.library} />
            {watched ? <Text style={[styles.watched, { color: colors.muted }]}>{watched}</Text> : null}
          </View>

          <View style={styles.actions}>
            {status === 'absent' ? (
              <ButtonRow>
                <Button
                  title={t('library.addTo', { service: t(`services.${serviceFor(mediaType)}`) })}
                  onPress={() => setConfirming(true)}
                />
              </ButtonRow>
            ) : null}
            {trailer ? (
              <ButtonRow>
                <Button
                  icon="play"
                  title={t('media.watchTrailer')}
                  variant={status === 'absent' ? 'secondary' : 'primary'}
                  onPress={playTrailer}
                />
              </ButtonRow>
            ) : null}
            <ButtonRow>
              <Button
                title={t(data.fiche?.rating == null ? 'fiche.rate' : 'fiche.edit')}
                variant="secondary"
                onPress={() =>
                  scroll.current?.scrollTo({ y: bodyTop.current + ratingTop.current - insets.top - BACK_ROOM, animated: true })
                }
              />
            </ButtonRow>
          </View>

          {/* A title on its way has more to say than one line: its progress, or what blocks it.
              One that is there says where it was downloaded from, when that is known. */}
          {status === 'wanted' ||
          status === 'downloading' ||
          status === 'unknown' ||
          (status === 'available' && indexers.length > 0) ? (
            <LibraryCard
              title={data}
              indexers={indexers}
              onAdd={() => setConfirming(true)}
              onRetry={() => void title.refetch()}
              retrying={title.isRefetching}
            />
          ) : null}

          {trailer || data.images.length > 0 ? (
            <View style={styles.section}>
              <Heading>{t('media.images')}</Heading>
              <Gallery title={data.title} trailer={trailer} images={data.images} onPlay={playTrailer} />
            </View>
          ) : null}

          <View
            onLayout={(event) => {
              ratingTop.current = event.nativeEvent.layout.y;
            }}
            style={styles.section}
          >
            <Heading>{t('fiche.title')}</Heading>
            <MyRating mediaType={mediaType} tmdbId={tmdbId} name={data.title} summary={data.fiche} />
          </View>

          {data.tagline || data.overview ? (
            <View style={styles.section}>
              <Heading>{t('media.overview')}</Heading>
              {data.tagline ? <Text style={[styles.tagline, { color: colors.text }]}>{data.tagline}</Text> : null}
              {data.overview ? <Text style={[styles.overview, { color: colors.text }]}>{data.overview}</Text> : null}
            </View>
          ) : null}

          {data.cast.length > 0 ? (
            <View style={styles.section}>
              <Heading>{t('media.cast')}</Heading>
              <CastStrip cast={data.cast} />
            </View>
          ) : null}

          <View style={styles.section}>
            <Heading>{t('media.information')}</Heading>
            <Facts title={data} />
          </View>
        </View>
      </ScrollView>
      <AddSheet title={confirming ? data : null} onClose={() => setConfirming(false)} />
    </Frame>
  );
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  back: {
    position: 'absolute',
    left: spacing.l,
    width: 40,
    height: 40,
    borderRadius: 20,
    // The button passes over pictures and cards: the line keeps its edge visible.
    borderWidth: 1,
    alignItems: 'center',
    justifyContent: 'center',
  },
  pressed: { opacity: 0.55 },
  body: { paddingHorizontal: spacing.l, gap: 20 },
  head: { flexDirection: 'row', alignItems: 'flex-end', gap: 14 },
  cover: { borderWidth: 2, borderRadius: 14, overflow: 'hidden' },
  headText: { flex: 1, gap: 4 },
  title: { fontFamily: fonts.title, fontSize: 26, lineHeight: 30, letterSpacing: -0.5 },
  by: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 19 },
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
  state: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', columnGap: spacing.l, rowGap: spacing.s },
  rating: { flexDirection: 'row', alignItems: 'center', gap: 5 },
  ratingValue: { fontFamily: fonts.bold, fontSize: 16 },
  ratingSource: { fontFamily: fonts.regular, fontSize: 13 },
  watched: { fontFamily: fonts.regular, fontSize: 15 },
  actions: { gap: spacing.s },
  section: { gap: 10 },
  heading: { fontFamily: fonts.title, fontSize: 20, lineHeight: 26, letterSpacing: -0.3 },
  tagline: { fontFamily: fonts.semibold, fontSize: 15, lineHeight: 22 },
  overview: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 23 },
});
