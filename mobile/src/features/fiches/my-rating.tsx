import { useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Alert, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { useDeleteFiche, useFiche, useSaveFiche } from '@/api/hooks';
import { Button, ButtonRow, Failure, Notice } from '@/components/ui';
import { useProviders } from '@/features/providers/models';
import { fonts, radius, spacing, useColors } from '@/theme';

import { handOpening } from './interview-opening';
import { type Rating, RatingWheel } from './rating-wheel';
import { ReviewField } from './review-field';

type Fiche = Schemas['Fiche'];

const MAX_REVIEW_CHARS = 5000;

/**
 * The rating and the review the person gives a title. `summary` is the record the title
 * carries, if it has one; its review is read from the server before the form shows.
 */
export function MyRating({
  mediaType,
  tmdbId,
  name,
  summary,
}: {
  mediaType: Schemas['MediaType'];
  tmdbId: number;
  /** Name of the title, shown by the review interview. */
  name: string;
  summary: Schemas['FicheSummary'] | null | undefined;
}) {
  const colors = useColors();
  // The title is read again after a change; until then these two say what just happened.
  const [written, setWritten] = useState<Fiche | null>(null);
  const [deletedId, setDeletedId] = useState<string | null>(null);
  const [justSaved, setJustSaved] = useState(false);

  const knownId = summary && summary.id !== deletedId ? summary.id : null;
  const id = written?.id ?? knownId;
  const stored = useFiche(id);
  const fiche = stored.data ?? written;

  if (id !== null && !fiche) {
    return (
      <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
        {stored.isError ? (
          <Failure error={stored.error} onRetry={() => void stored.refetch()} />
        ) : (
          <ActivityIndicator color={colors.muted} />
        )}
      </View>
    );
  }
  return (
    <RatingForm
      // A new record or another one starts the form again from what is stored.
      key={id ?? 'new'}
      mediaType={mediaType}
      tmdbId={tmdbId}
      name={name}
      fiche={fiche ?? null}
      justSaved={justSaved}
      onSaved={(saved) => {
        setWritten(saved);
        setDeletedId(null);
        setJustSaved(true);
      }}
      onDeleted={(removed) => {
        setWritten(null);
        setDeletedId(removed);
        setJustSaved(false);
      }}
    />
  );
}

function RatingForm({
  mediaType,
  tmdbId,
  name,
  fiche,
  justSaved,
  onSaved,
  onDeleted,
}: {
  mediaType: Schemas['MediaType'];
  tmdbId: number;
  name: string;
  fiche: Fiche | null;
  justSaved: boolean;
  onSaved: (fiche: Fiche) => void;
  onDeleted: (id: string) => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const save = useSaveFiche(mediaType, tmdbId);
  const remove = useDeleteFiche();
  const router = useRouter();
  // The agent helps with the review when a model can answer this profile.
  const { fallback } = useProviders();
  const [rating, setRating] = useState<Rating>(fiche?.rating ?? null);
  const [review, setReview] = useState(fiche?.review ?? '');
  // A review saved from the interview with the agent replaces what the field shows.
  const storedReview = fiche?.review ?? '';
  const [shownStored, setShownStored] = useState(storedReview);
  if (shownStored !== storedReview) {
    setShownStored(storedReview);
    setReview(storedReview);
  }
  const deepen = () => {
    handOpening(mediaType, tmdbId, review.trim());
    router.push({
      pathname: '/review-interview',
      params: {
        mediaType,
        tmdbId: String(tmdbId),
        name,
        rating: rating === null ? '' : String(rating),
        watchedAt: fiche?.watchedAt ?? '',
      },
    });
  };

  const dirty = rating !== (fiche?.rating ?? null) || review.trim() !== (fiche?.review ?? '');
  const submit = () =>
    save.mutate(
      // Every field replaces the stored one: the viewing date is sent back as it was.
      { rating, review: review.trim() || null, watchedAt: fiche?.watchedAt ?? null },
      {
        onSuccess: (saved) => {
          setReview(saved.review ?? '');
          onSaved(saved);
        },
      },
    );
  const confirmDelete = (id: string) =>
    Alert.alert(t('fiche.deleteTitle'), t('fiche.deleteBody'), [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('fiche.delete'),
        style: 'destructive',
        onPress: () => remove.mutate(id, { onSuccess: () => onDeleted(id) }),
      },
    ]);

  return (
    <View style={styles.block}>
      <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
        <RatingWheel value={rating} onChange={setRating} />
        <View style={styles.caption}>
          <Text style={[styles.name, { color: colors.text }]}>
            {rating === null ? t('fiche.unrated') : t(`fiche.scale.n${rating}.name`)}
          </Text>
          <Text style={[styles.meaning, { color: colors.muted }]}>
            {rating === null ? t('fiche.unratedHint') : t(`fiche.scale.n${rating}.meaning`)}
          </Text>
        </View>
        <Text nativeID="review-label" style={[styles.label, { color: colors.muted }]}>
          {t('fiche.review')}
        </Text>
        <ReviewField
          value={review}
          onChange={setReview}
          maxLength={MAX_REVIEW_CHARS}
          onDeepen={fallback ? deepen : undefined}
        />
        {save.isError ? <Failure error={save.error} onRetry={submit} /> : null}
        {justSaved && !dirty && !save.isError ? <Notice tone="success">{t('common.saved')}</Notice> : null}
        <ButtonRow>
          <Button title={t('common.save')} onPress={submit} loading={save.isPending} disabled={!dirty} />
        </ButtonRow>
      </View>
      {fiche ? (
        <>
          {remove.isError ? <Failure error={remove.error} onRetry={() => confirmDelete(fiche.id)} /> : null}
          <ButtonRow>
            <Button
              title={t('fiche.delete')}
              variant="dangerGhost"
              loading={remove.isPending}
              onPress={() => confirmDelete(fiche.id)}
            />
          </ButtonRow>
        </>
      ) : null}
    </View>
  );
}

const styles = StyleSheet.create({
  block: { gap: spacing.s },
  card: { borderWidth: 1, borderRadius: radius.card, padding: spacing.l, gap: 14 },
  caption: { alignItems: 'center', gap: 2 },
  name: { fontFamily: fonts.title, fontSize: 18, lineHeight: 24, textAlign: 'center' },
  meaning: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20, textAlign: 'center' },
  label: { fontFamily: fonts.semibold, fontSize: 13 },
});
