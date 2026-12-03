import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Button, ButtonRow } from '@/components/ui';
import { fonts, radius, spacing, useColors } from '@/theme';

import { serviceFor, type Title } from './media';

type LibraryState = Schemas['LibraryState'];

function ProgressBar({ percent, thin = false }: { percent: number; thin?: boolean }) {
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
      <View style={{ width: `${percent}%`, height, borderRadius: height / 2, backgroundColor: colors.accent }} />
    </View>
  );
}

/** State of a title on one line, for a card or a row. Nothing for a title that is absent. */
export function LibraryBadge({ state }: { state: LibraryState }) {
  const { t } = useTranslation();
  const colors = useColors();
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
      return (
        <View style={styles.badge}>
          <View style={[styles.ring, { borderColor: colors.warning }]} />
          <Text style={[styles.badgeText, { color: colors.warning }]}>{t('library.wanted')}</Text>
        </View>
      );
    case 'downloading': {
      const percent = state.progress?.percent;
      return (
        <View style={styles.downloading}>
          <Text style={[styles.badgeText, { color: colors.accentText }]}>
            {percent == null ? t('library.downloading') : t('library.downloadingPercent', { percent })}
          </Text>
          {percent == null ? null : <ProgressBar percent={percent} thin />}
        </View>
      );
    }
    case 'unknown':
      return <Text style={[styles.badgeText, { color: colors.muted }]}>{t('library.unknown')}</Text>;
  }
}

/** State of a title with its explanation and, when it is absent, the way to add it. */
export function LibraryCard({
  title,
  onAdd,
  onRetry,
  retrying,
}: {
  title: Title;
  onAdd: () => void;
  onRetry: () => void;
  retrying: boolean;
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

  let content;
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
      content = (
        <>
          <View style={styles.badge}>
            <View style={[styles.ring, styles.large, { borderColor: colors.warning }]} />
            <Text style={[styles.status, { color: colors.warning }]}>{t('library.wanted')}</Text>
          </View>
          {detail(t('library.wantedDetail', { service }))}
        </>
      );
      break;
    case 'downloading':
      content = (
        <>
          <View style={styles.spread}>
            <Text style={[styles.status, { color: colors.accentText }]}>{t('library.downloading')}</Text>
            {progress?.percent == null ? null : (
              <Text style={[styles.percent, { color: colors.text }]}>{t('library.percent', { percent: progress.percent })}</Text>
            )}
          </View>
          {progress?.percent == null ? null : <ProgressBar percent={progress.percent} />}
          {detail(episodes)}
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
