import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Button, ButtonRow } from '@/components/ui';
import { currentLanguage } from '@/i18n';
import { fonts, radius, spacing, useColors } from '@/theme';

import { listed, speed, type StepLook, stepLook, timeLeft } from './download-step';
import { serviceFor, type Title } from './media';
import { type Upcoming, isPreordered, upcomingText } from './upcoming';

type LibraryState = Schemas['LibraryState'];

/** `still`: the bar of a download that does not move, drawn without the accent. */
function ProgressBar({ percent, thin = false, still = false }: { percent: number; thin?: boolean; still?: boolean }) {
  const { t } = useTranslation();
  const colors = useColors();
  const height = thin ? 4 : 6;
  return (
    <View
      accessible
      accessibilityRole="progressbar"
      accessibilityLabel={t('library.downloadProgress', { percent })}
      accessibilityValue={{ min: 0, max: 100, now: percent }}
      style={[thin && styles.thinBar, { height, borderRadius: height / 2, backgroundColor: colors.divider }]}
    >
      <View
        style={{ width: `${percent}%`, height, borderRadius: height / 2, backgroundColor: still ? colors.faint : colors.accent }}
      />
    </View>
  );
}

export function useToneColor(tone: StepLook['tone']): string {
  const colors = useColors();
  return {
    warning: colors.warning,
    accent: colors.accentText,
    muted: colors.muted,
    success: colors.success,
    danger: colors.danger,
  }[tone];
}

/**
 * A title that is wanted or downloading, in a few words: its step, with the share
 * received when it has a bar. `null` for the other states.
 */
export function useStepLine(state: LibraryState | null | undefined): { text: string; look: StepLook } | null {
  const { t } = useTranslation();
  const look = state ? stepLook(state) : null;
  if (!look) return null;
  const percent = state?.progress?.percent;
  const text = look.bar && percent != null ? t('library.stepPercent', { step: t(look.label), percent }) : t(look.label);
  return { text, look };
}

/** A title on its way to the library, on one line: its step, and its bar when it has one. */
function StepBadge({ state }: { state: LibraryState }) {
  const line = useStepLine(state);
  const color = useToneColor(line?.look.tone ?? 'accent');
  if (!line) return null;
  const percent = state.progress?.percent;
  if (line.look.bar) {
    return (
      <View style={styles.downloading}>
        <Text style={[styles.badgeText, { color }]}>{line.text}</Text>
        {percent == null ? null : <ProgressBar percent={percent} thin still={line.look.still} />}
      </View>
    );
  }
  return (
    <View style={styles.badge}>
      <View style={[styles.ring, { borderColor: color }]} />
      <Text style={[styles.badgeText, { color }]}>{line.text}</Text>
    </View>
  );
}

/** What a running download says of itself: speed, time left, sources. */
function useDownloadFacts(progress: LibraryState['progress']): string | null {
  const { t } = useTranslation();
  if (!progress) return null;
  const facts: string[] = [];
  if (progress.bytesPerSecond != null) {
    const { unit, value } = speed(progress.bytesPerSecond);
    facts.push(t(`library.speed.${unit}`, { value: value.toLocaleString(currentLanguage()) }));
  }
  if (progress.secondsLeft != null) {
    const { hours, minutes } = timeLeft(progress.secondsLeft);
    facts.push(
      hours > 0
        ? t('library.left.hours', { hours, minutes: String(minutes).padStart(2, '0') })
        : t('library.left.minutes', { minutes }),
    );
  }
  if (progress.sources != null) {
    facts.push(t(progress.sources === 1 ? 'library.sourcesOne' : 'library.sourcesMany', { count: progress.sources }));
  }
  return facts.length > 0 ? facts.join(' · ') : null;
}

/** State of a title on one line, for a card or a row. Nothing for a title that is absent. */
export function LibraryBadge({ state, upcoming }: { state: LibraryState; upcoming?: Upcoming | null }) {
  const { t } = useTranslation();
  const colors = useColors();
  // Added before it is out: nothing is searched for yet.
  if (isPreordered(state, upcoming)) {
    return (
      <View style={styles.badge}>
        <View style={[styles.ring, { borderColor: colors.accentText }]} />
        <Text style={[styles.badgeText, { color: colors.accentText }]}>{t('upcoming.preordered')}</Text>
      </View>
    );
  }
  switch (state.status) {
    case 'absent':
      return null;
    case 'available':
      return (
        <View style={styles.badge}>
          <View style={[styles.dot, { backgroundColor: colors.success }]} />
          <Text style={[styles.badgeText, { color: colors.success }]}>{t('library.available')}</Text>
        </View>
      );
    case 'wanted':
    case 'downloading':
      return <StepBadge state={state} />;
    case 'unknown':
      return <Text style={[styles.badgeText, { color: colors.muted }]}>{t('library.unknown')}</Text>;
  }
}

/** State of a title with its explanation and, when it is absent, the way to add it. */
export function LibraryCard({
  title,
  indexers = [],
  onAdd,
  onRetry,
  retrying,
  comingSeason,
}: {
  title: Title;
  /** The indexers what the title has, or is downloading, came from. */
  indexers?: string[];
  onAdd: () => void;
  onRetry: () => void;
  retrying: boolean;
  /** A season still to come that Sonarr takes as it airs. */
  comingSeason?: number | null;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const service = t(`services.${serviceFor(title.mediaType)}`);
  const { status, progress } = title.library;
  const episodes =
    progress?.episodesAvailable != null && progress.episodesTotal != null
      ? t('library.episodes', { available: progress.episodesAvailable, total: progress.episodesTotal })
      : null;
  const detail = (text: string | null) => (text ? <Text style={[styles.detail, { color: colors.muted }]}>{text}</Text> : null);
  const from = indexers.length > 0 ? listed(indexers, t('common.and')) : null;
  const look = stepLook(title.library);
  const stepColor = useToneColor(look?.tone ?? 'accent');
  const facts = useDownloadFacts(progress);
  // A series is searched one episode after the other: where the search is at.
  const searchedAt =
    title.library.step === 'searching' && progress?.searchEpisode != null
      ? { episode: progress.searchEpisode, episodes: progress.searchEpisodes }
      : null;

  let content;
  // Added before it is out: when it comes out says more than the search.
  if (isPreordered(title.library, title.upcoming)) {
    return (
      <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
        <View style={styles.badge}>
          <View style={[styles.ring, styles.large, { borderColor: colors.accentText }]} />
          <Text style={[styles.status, { color: colors.accentText }]}>{t('upcoming.preordered')}</Text>
        </View>
        {title.upcoming ? detail(upcomingText(t, title.upcoming, currentLanguage())) : null}
      </View>
    );
  }
  switch (status) {
    case 'absent':
      content = (
        <>
          {detail(t('library.absent'))}
          <ButtonRow>
            <Button title={t('library.addTo', { service })} onPress={onAdd} />
          </ButtonRow>
        </>
      );
      break;
    case 'wanted':
    case 'downloading':
      if (!look) break;
      content = look.bar ? (
        <>
          <View style={styles.spread}>
            <Text style={[styles.status, { color: stepColor }]}>{t(look.label)}</Text>
            {progress?.percent == null ? null : (
              <Text style={[styles.percent, { color: colors.text }]}>{t('library.percent', { percent: progress.percent })}</Text>
            )}
          </View>
          {progress?.percent == null ? null : <ProgressBar percent={progress.percent} still={look.still} />}
          {detail(look.detail ? t(look.detail, { service }) : facts)}
          {detail(episodes)}
          {detail(from ? t('library.via', { names: from }) : null)}
        </>
      ) : (
        <>
          <View style={styles.badge}>
            <View style={[styles.ring, styles.large, { borderColor: stepColor }]} />
            <Text style={[styles.status, { color: stepColor }]}>{t(look.label)}</Text>
          </View>
          {detail(
            searchedAt
              ? t(searchedAt.episodes == null ? 'library.stepDetail.searchingAt' : 'library.stepDetail.searchingAtOf', {
                  service,
                  ...searchedAt,
                })
              : look.detail
                ? t(look.detail, { service })
                : null,
          )}
          {status === 'downloading' ? detail(episodes) : null}
          {status === 'downloading' ? detail(from ? t('library.via', { names: from }) : null) : null}
        </>
      );
      break;
    case 'available':
      content = (
        <>
          <View style={styles.badge}>
            <View style={[styles.dot, styles.large, { backgroundColor: colors.success }]} />
            <Text style={[styles.status, { color: colors.success }]}>{t('library.available')}</Text>
          </View>
          {detail(episodes)}
          {detail(from ? t(title.mediaType === 'tv' ? 'library.downloadedViaTv' : 'library.downloadedVia', { names: from }) : null)}
          {comingSeason == null ? null : detail(t('upcoming.seasonComing', { season: comingSeason }))}
        </>
      );
      break;
    case 'unknown':
      content = (
        <>
          <Text style={[styles.status, { color: colors.text }]}>{t('library.unknown')}</Text>
          {detail(t('library.unknownDetail', { service }))}
          <ButtonRow>
            <Button title={t('common.retry')} variant="secondary" loading={retrying} onPress={onRetry} />
          </ButtonRow>
        </>
      );
      break;
  }
  return <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>{content}</View>;
}

const styles = StyleSheet.create({
  badge: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  badgeText: { fontFamily: fonts.regular, fontSize: 15 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  ring: { width: 8, height: 8, borderRadius: 4, borderWidth: 2 },
  large: { width: 10, height: 10, borderRadius: 5 },
  downloading: { alignItems: 'flex-end', gap: 6 },
  thinBar: { width: 110 },
  card: { borderRadius: radius.card, borderWidth: 1, padding: spacing.l, gap: 10 },
  status: { fontFamily: fonts.semibold, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
  spread: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' },
  percent: { fontFamily: fonts.mono, fontSize: 14 },
});
