import { useRouter } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { Modal, Pressable, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError } from '@/api/client';
import { type ArrService, useAddTitle, useConfirmProposal } from '@/api/hooks';
import { Button, ButtonRow, Notice } from '@/components/ui';
import { errorText } from '@/i18n';
import { fonts, radius, spacing, useColors } from '@/theme';

import { serviceFor, type Title } from './media';

/**
 * Asks before adding a title: nothing reaches Radarr or Sonarr without this tap.
 * Shown while `title` is set. With `proposalId`, confirming adds the title of that
 * proposal of the agent; without it, the title is added by hand.
 */
export function AddSheet({
  title,
  proposalId,
  onClose,
}: {
  title: Title | null;
  proposalId?: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Modal visible={title !== null} transparent animationType="fade" statusBarTranslucent onRequestClose={onClose}>
      <View style={styles.modal}>
        <Pressable accessibilityRole="button" accessibilityLabel={t('common.cancel')} onPress={onClose} style={styles.backdrop} />
        {title ? (
          <Sheet key={`${title.mediaType}-${title.tmdbId}`} title={title} proposalId={proposalId} onClose={onClose} />
        ) : null}
      </View>
    </Modal>
  );
}

function Sheet({ title, proposalId, onClose }: { title: Title; proposalId?: string; onClose: () => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const router = useRouter();
  const addByHand = useAddTitle();
  const confirm = useConfirmProposal();
  // A proposal is confirmed by its id alone: the server knows which title it names.
  const add = proposalId ? confirm : addByHand;
  const submit = () =>
    proposalId
      ? confirm.mutate(proposalId, { onSuccess: onClose })
      : addByHand.mutate({ mediaType: title.mediaType, tmdbId: title.tmdbId }, { onSuccess: onClose });
  const service = serviceFor(title.mediaType);
  const serviceName = t(`services.${service}`);
  const series = title.mediaType === 'tv';

  const fix = () => {
    onClose();
    router.push({ pathname: '/connection/[service]', params: { service } });
  };

  return (
    <View
      accessibilityViewIsModal
      style={[styles.sheet, { backgroundColor: colors.surface, paddingBottom: insets.bottom + spacing.l }]}
    >
      <View style={[styles.handle, { backgroundColor: colors.border }]} />
      <Text accessibilityRole="header" style={[styles.heading, { color: colors.text }]}>
        {t(series ? 'add.seriesTitle' : 'add.movieTitle')}
      </Text>
      <Text style={[styles.body, { color: colors.muted }]}>
        {t(series ? 'add.seriesBody' : 'add.movieBody', { service: serviceName, title: title.title })}
      </Text>
      <View style={[styles.facts, { borderColor: colors.border }]}>
        <Fact label={t('add.service')} value={serviceName} first />
        <Fact label={t('add.type')} value={t(series && title.isAnime ? 'media.anime' : `media.${title.mediaType}`)} />
        {series && title.episodes ? <Fact label={t('add.episodes')} value={String(title.episodes)} /> : null}
      </View>
      {add.isError ? <AddFailure error={add.error} service={service} onFix={fix} /> : null}
      <View style={styles.actions}>
        <ButtonRow>
          <Button
            title={t('library.add')}
            loading={add.isPending}
            onPress={submit}
          />
        </ButtonRow>
        <ButtonRow>
          <Button title={t('common.cancel')} variant="ghost" onPress={onClose} />
        </ButtonRow>
      </View>
    </View>
  );
}

function Fact({ label, value, first = false }: { label: string; value: string; first?: boolean }) {
  const colors = useColors();
  return (
    <View style={[styles.fact, !first && { borderTopWidth: 1, borderTopColor: colors.divider }]}>
      <Text style={[styles.factLabel, { color: colors.muted }]}>{label}</Text>
      <Text style={[styles.factValue, { color: colors.text }]}>{value}</Text>
    </View>
  );
}

/** Why the server refused. A missing setting comes with the way to fix it. */
function AddFailure({ error, service, onFix }: { error: unknown; service: ArrService; onFix: () => void }) {
  const { t } = useTranslation();
  const serviceName = t(`services.${service}`);
  if (error instanceof ApiError && error.code === 'setting_missing') {
    return (
      <>
        <Notice tone="warning">{t('add.settingMissing', { service: serviceName })}</Notice>
        <ButtonRow>
          <Button title={t('add.fix', { service: serviceName })} variant="secondary" onPress={onFix} />
        </ButtonRow>
      </>
    );
  }
  if (error instanceof ApiError && error.code === 'not_enough_disk_space') {
    const { freeSpaceGb, minFreeSpaceGb } = error.details as { freeSpaceGb?: unknown; minFreeSpaceGb?: unknown };
    if (typeof freeSpaceGb === 'number' && typeof minFreeSpaceGb === 'number') {
      return (
        <Notice tone="error">
          {t('add.notEnoughSpace', { free: Math.floor(freeSpaceGb), min: Math.floor(minFreeSpaceGb) })}
        </Notice>
      );
    }
  }
  return <Notice tone="error">{errorText(t, error)}</Notice>;
}

const styles = StyleSheet.create({
  modal: { flex: 1, justifyContent: 'flex-end' },
  backdrop: { position: 'absolute', top: 0, right: 0, bottom: 0, left: 0, backgroundColor: 'rgba(20, 12, 24, 0.5)' },
  sheet: {
    borderTopLeftRadius: 20,
    borderTopRightRadius: 20,
    paddingTop: 10,
    paddingHorizontal: spacing.l,
    gap: spacing.l,
  },
  handle: { alignSelf: 'center', width: 40, height: 4, borderRadius: 2 },
  heading: { fontFamily: fonts.title, fontSize: 22, lineHeight: 28, letterSpacing: -0.3 },
  body: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 22 },
  facts: { borderWidth: 1, borderRadius: radius.card, paddingHorizontal: 14 },
  fact: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', minHeight: 44, gap: spacing.m },
  factLabel: { fontFamily: fonts.regular, fontSize: 14 },
  factValue: { fontFamily: fonts.semibold, fontSize: 15 },
  actions: { gap: spacing.s },
});
