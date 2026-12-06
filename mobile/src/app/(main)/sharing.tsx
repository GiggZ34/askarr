import { useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { useManualRefresh, useSharing } from '@/api/hooks';
import { Button, ButtonRow, Divider, LoadError, Loading, Paragraph, Screen, Section } from '@/components/ui';
import { formatNumber, sizeParts } from '@/features/sharing/format';
import { currentLanguage } from '@/i18n';
import { fonts, radius, useColors } from '@/theme';

/** A size with its unit, such as `27 Mo` or `2,7 Go`. */
function useSize() {
  const { t } = useTranslation();
  const language = currentLanguage();
  return (gb: number) => {
    const { value, unit } = sizeParts(gb, language);
    return t(`sharing.size.${unit}`, { value });
  };
}

/** What the server shares, read in qBittorrent: the files where sharing counts most first. */
export default function SharingScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const sharing = useSharing();
  const { refreshing, refresh } = useManualRefresh(sharing.refetch);
  const language = currentLanguage();
  const size = useSize();

  if (sharing.isPending) return <Loading />;
  if (sharing.isError) return <LoadError error={sharing.error} onRetry={() => void sharing.refetch()} />;

  if (sharing.data.status === 'not_configured') {
    return (
      <Screen>
        <Paragraph>{t('sharing.notConfigured')}</Paragraph>
        <ButtonRow>
          <Button
            title={t('sharing.setUp')}
            onPress={() => router.push({ pathname: '/connection/[service]', params: { service: 'qbittorrent' } })}
          />
        </ButtonRow>
      </Screen>
    );
  }

  const { files, uploadedGb, ratio, allTimeUploadedGb, allTimeRatio } = sharing.data;
  const noRatio = '–';
  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Totals
        cells={[
          { value: size(uploadedGb), label: t('sharing.uploaded') },
          { value: String(files.length), label: t('sharing.files') },
          { value: ratio == null ? noRatio : formatNumber(ratio, 2, language), label: t('sharing.ratio') },
        ]}
      />
      {files.length === 0 ? (
        <Paragraph>{t('sharing.empty')}</Paragraph>
      ) : (
        <Section title={t('sharing.mostNeeded')} rows>
          {files.map((file, index) => (
            // Two torrents may carry the same title.
            <Fragment key={`${index}-${file.name}`}>
              {index > 0 ? <Divider /> : null}
              <FileRow file={file} language={language} />
            </Fragment>
          ))}
        </Section>
      )}
      {/* qBittorrent also counts what torrents since removed sent: told apart, so the totals above add up. */}
      {allTimeUploadedGb > uploadedGb ? (
        <Paragraph>
          {t('sharing.allTime', {
            size: size(allTimeUploadedGb),
            ratio: allTimeRatio == null ? noRatio : formatNumber(allTimeRatio, 2, language),
          })}
        </Paragraph>
      ) : null}
    </Screen>
  );
}

function Totals({ cells }: { cells: { value: string; label: string }[] }) {
  const colors = useColors();
  return (
    <View style={[styles.totals, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      {cells.map((cell, index) => (
        <View
          key={cell.label}
          accessible
          accessibilityLabel={`${cell.value} ${cell.label}`}
          style={[styles.total, index > 0 && { borderLeftWidth: 1, borderLeftColor: colors.divider }]}
        >
          <Text style={[styles.totalValue, { color: colors.text }]}>{cell.value}</Text>
          <Text style={[styles.totalLabel, { color: colors.muted }]}>{cell.label}</Text>
        </View>
      ))}
    </View>
  );
}

function FileRow({ file, language }: { file: Schemas['SharedFile']; language: string }) {
  const { t } = useTranslation();
  const colors = useColors();
  const size = useSize();
  const counts =
    file.seeders == null
      ? null
      : t('sharing.counts', { seeders: file.seeders, leechers: file.leechers ?? 0 });
  const facts = [file.mediaType ? t(`media.${file.mediaType}`) : null, counts].filter(Boolean).join(' · ');
  return (
    <View style={styles.row}>
      <View style={styles.rowHead}>
        <Text style={[styles.name, { color: colors.text }]}>{file.name}</Text>
        {file.seeders == null ? null : (
          <Text
            style={[
              styles.badge,
              file.fewSources
                ? { backgroundColor: colors.warningBackground, color: colors.warning }
                : { backgroundColor: colors.successBackground, color: colors.success },
            ]}
          >
            {t(file.fewSources ? 'sharing.fewSources' : 'sharing.wellShared')}
          </Text>
        )}
      </View>
      {facts ? <Text style={[styles.detail, { color: colors.muted }]}>{facts}</Text> : null}
      <Text style={[styles.detail, { color: colors.muted }]}>
        {t('sharing.sent', { size: size(file.uploadedGb), ratio: formatNumber(file.ratio, 2, language) })}
        {file.indexer ? ` · ${t('sharing.via', { indexer: file.indexer })}` : ''}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  totals: { flexDirection: 'row', borderRadius: radius.card, borderWidth: 1 },
  total: { flex: 1, alignItems: 'center', paddingVertical: 12, paddingHorizontal: 8 },
  totalValue: { fontFamily: fonts.bold, fontSize: 20 },
  totalLabel: { fontFamily: fonts.regular, fontSize: 12, textAlign: 'center' },
  row: { gap: 6, paddingVertical: 12 },
  rowHead: { flexDirection: 'row', alignItems: 'flex-start', justifyContent: 'space-between', gap: 10 },
  name: { flex: 1, fontFamily: fonts.semibold, fontSize: 16 },
  badge: {
    borderRadius: 6,
    overflow: 'hidden',
    paddingVertical: 3,
    paddingHorizontal: 8,
    fontFamily: fonts.semibold,
    fontSize: 12,
  },
  detail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
});
