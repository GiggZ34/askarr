import { useRouter } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { Modal, Pressable, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError } from '@/api/client';
import { type ArrService, useAddTitle, useConfirmProposal, useSettings, useTitleSources } from '@/api/hooks';
import { Button, ButtonRow, Notice } from '@/components/ui';
import { currentLanguage, errorText } from '@/i18n';
import { formatSize } from '@/features/connections/size';
import { fonts, radius, spacing, useColors } from '@/theme';

import { addState } from './add-state';
import { serviceFor, type Title } from './media';

/** Refusals the sheet turns into a state of its own, with "add all the same". */
const REFUSALS_SHOWN_ABOVE = ['no_source', 'no_identified_source'];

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
  // With Prowlarr, the sheet says what the indexers have before anything is added.
  const settings = useSettings();
  const watched = Boolean(settings.data?.prowlarr?.url) && settings.data?.prowlarr?.apiKey.isSet === true;
  // A film is also asked whether another one has its name and its year.
  const sources = useTitleSources(title.mediaType, title.tmdbId, watched || title.mediaType === 'movie');
  const found = sources.data?.status === 'checked' ? sources.data : undefined;
  const state = addState(sources.data, add.error instanceof ApiError ? add.error.code : undefined);
  const nothing = state === 'nothing';
  const unsure = state === 'unsure';
  const namesake = sources.data?.namesake === true || unsure;
  // Added all the same: the server then leaves the choice of the release to the service.
  const force = state !== 'ready';
  const submit = () =>
    proposalId
      ? confirm.mutate({ id: proposalId, force }, { onSuccess: onClose })
      : addByHand.mutate({ mediaType: title.mediaType, tmdbId: title.tmdbId, force }, { onSuccess: onClose });
  const withYear = title.year != null;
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
        {nothing ? t('add.noneTitle') : unsure ? t('add.unsureTitle') : t(series ? 'add.seriesTitle' : 'add.movieTitle')}
      </Text>
      {unsure ? (
        <Notice tone="warning">{t(withYear ? 'add.unsure' : 'add.unsureSameYear', { year: title.year })}</Notice>
      ) : null}
      {namesake && state === 'ready' ? (
        <Notice>{t(withYear ? 'add.namesake' : 'add.namesakeSameYear', { year: title.year })}</Notice>
      ) : null}
      {nothing ? (
        <Notice tone="warning">
          {found?.underLimit === 0 && found.found > 0 && found.limitGb != null
            ? t('add.noneUnderLimit', { gb: formatSize(found.limitGb, currentLanguage()) })
            : t(series ? 'add.noneSeries' : 'add.noneMovie')}
        </Notice>
      ) : null}
      <View style={[styles.facts, { borderColor: colors.border }]}>
        <Fact label={t('add.service')} value={serviceName} first />
        <Fact label={t('add.type')} value={t(series && title.isAnime ? 'media.anime' : `media.${title.mediaType}`)} />
        {series && title.episodes ? <Fact label={t('add.episodes')} value={String(title.episodes)} /> : null}
        {watched && sources.isPending ? <Fact label={t('add.versions')} value={t('status.checking')} /> : null}
        {sources.data?.status === 'not_released' ? <Fact label={t('add.versions')} value={t('add.notReleased')} /> : null}
        {found ? (
          <>
            {found.limitGb != null && found.underLimit != null ? (
              <Fact
                label={t('add.versionsUnder', { gb: formatSize(found.limitGb, currentLanguage()) })}
                value={t('add.countOf', { count: found.underLimit, total: found.found })}
                tone={found.underLimit === 0 ? 'warning' : undefined}
              />
            ) : (
              <Fact label={t('add.versions')} value={String(found.found)} tone={found.found === 0 ? 'warning' : undefined} />
            )}
            {namesake && found.identified != null ? (
              <Fact
                label={t('add.identified')}
                value={String(found.identified)}
                tone={found.identified > 0 ? 'success' : 'warning'}
              />
            ) : null}
            {found.bestSeeders != null && state === 'ready' ? (
              <Fact
                label={t('add.sources')}
                value={t('add.upTo', { count: found.bestSeeders })}
                tone={found.bestSeeders > 0 ? 'success' : 'warning'}
              />
            ) : null}
          </>
        ) : null}
      </View>
      {add.isError && !(add.error instanceof ApiError && REFUSALS_SHOWN_ABOVE.includes(add.error.code)) ? (
        <AddFailure error={add.error} service={service} onFix={fix} />
      ) : null}
      <View style={styles.actions}>
        <ButtonRow>
          <Button
            title={t(force ? 'add.anyway' : title?.upcoming ? 'upcoming.preorder' : 'library.add')}
            variant={force ? 'secondary' : 'primary'}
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

function Fact({
  label,
  value,
  first = false,
  tone,
}: {
  label: string;
  value: string;
  first?: boolean;
  /** Colours the value: what is good news, or what is not. */
  tone?: 'success' | 'warning';
}) {
  const colors = useColors();
  const color = tone === 'success' ? colors.success : tone === 'warning' ? colors.warning : colors.text;
  return (
    <View style={[styles.fact, !first && { borderTopWidth: 1, borderTopColor: colors.divider }]}>
      <Text style={[styles.factLabel, { color: colors.muted }]}>{label}</Text>
      <Text style={[styles.factValue, { color }]}>{value}</Text>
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
  facts: { borderWidth: 1, borderRadius: radius.card, paddingHorizontal: 14 },
  fact: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', minHeight: 44, gap: spacing.m },
  factLabel: { fontFamily: fonts.regular, fontSize: 14 },
  factValue: { fontFamily: fonts.semibold, fontSize: 15 },
  actions: { gap: spacing.s },
});
