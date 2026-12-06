import { type ReactNode, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { usePreferences, useSavePreferences } from '@/api/hooks';
import { Button, ButtonRow, Failure, LoadError, Loading, Notice, Paragraph, Screen, Segmented } from '@/components/ui';
import { AboutField } from '@/features/preferences/about-field';
import { Chip } from '@/features/preferences/chip';
import {
  AUDIENCES,
  FILM_MINUTES,
  FROM_YEARS,
  GENRES,
  NOTHING,
  type Preferences,
  WATCHED,
  genreState,
  sameStated,
  withGenrePressed,
  withWatchedPressed,
} from '@/features/preferences/stated';
import { fonts, spacing, useColors } from '@/theme';

/** "No limit" in a choice of numbers. */
const ANY = 'any';

/**
 * What the person says of their own taste, beyond what their ratings show: the agent
 * receives it with every message. Everything is optional.
 */
export default function PreferencesScreen() {
  const stored = usePreferences();
  if (stored.isPending) return <Loading />;
  if (stored.isError) return <LoadError error={stored.error} onRetry={() => void stored.refetch()} />;
  return <PreferencesForm stored={{ ...NOTHING, ...stored.data }} />;
}

function PreferencesForm({ stored }: { stored: Preferences }) {
  const { t } = useTranslation();
  const save = useSavePreferences();
  const [stated, setStated] = useState<Preferences>(stored);
  const [justSaved, setJustSaved] = useState(false);
  const dirty = !sameStated(stated, stored);
  const change = (next: Preferences) => {
    setStated(next);
    setJustSaved(false);
  };
  const submit = () =>
    save.mutate(
      { ...stated, about: (stated.about ?? '').trim() },
      {
        onSuccess: (saved) => {
          setStated({ ...NOTHING, ...saved });
          setJustSaved(true);
        },
      },
    );
  const numbers = (values: number[], label: (value: number) => string) => [
    { value: ANY, label: t('preferences.any') },
    ...values.map((value) => ({ value: String(value), label: label(value) })),
  ];

  return (
    <Screen>
      <Group label={t('preferences.about')}>
        <AboutField value={stated.about ?? ''} onChange={(about) => change({ ...stated, about })} />
      </Group>

      <Group label={t('preferences.genres')} hint={t('preferences.genresHint')}>
        <View style={styles.chips}>
          {GENRES.map((genre) => {
            const state = genreState(stated, genre);
            const name = t(`preferences.genre.${genre}`);
            return (
              <Chip
                key={genre}
                label={name}
                state={state}
                accessibilityLabel={state === 'off' ? name : t(`preferences.${state}`, { name })}
                onPress={() => change(withGenrePressed(stated, genre))}
              />
            );
          })}
        </View>
      </Group>

      <Group label={t('preferences.watches')}>
        <View style={styles.chips}>
          {WATCHED.map((kind) => {
            const chosen = (stated.watches ?? []).includes(kind);
            const name = t(`preferences.watched.${kind}`);
            return (
              <Chip
                key={kind}
                label={name}
                state={chosen ? 'on' : 'off'}
                accessibilityLabel={chosen ? t('preferences.chosen', { name }) : name}
                onPress={() => change(withWatchedPressed(stated, kind))}
              />
            );
          })}
        </View>
      </Group>

      <Group label={t('preferences.audience')} hint={t('preferences.audienceHint')}>
        <Segmented
          label={t('preferences.audience')}
          options={AUDIENCES.map((audience) => ({ value: audience, label: t(`preferences.audiences.${audience}`) }))}
          selected={stated.audience ?? 'adults'}
          onSelect={(audience) => change({ ...stated, audience })}
        />
      </Group>

      <Group label={t('preferences.filmLength')}>
        <Segmented
          label={t('preferences.filmLength')}
          options={numbers(FILM_MINUTES, (minutes) => t(`preferences.under${minutes}`))}
          selected={stated.maxFilmMinutes == null ? ANY : String(stated.maxFilmMinutes)}
          onSelect={(value) => change({ ...stated, maxFilmMinutes: value === ANY ? null : Number(value) })}
        />
      </Group>

      <Group label={t('preferences.oldFilms')}>
        <Segmented
          label={t('preferences.oldFilms')}
          options={numbers(FROM_YEARS, (year) => t('preferences.since', { year }))}
          selected={stated.filmsFromYear == null ? ANY : String(stated.filmsFromYear)}
          onSelect={(value) => change({ ...stated, filmsFromYear: value === ANY ? null : Number(value) })}
        />
      </Group>

      {save.isError ? <Failure error={save.error} onRetry={submit} /> : null}
      {justSaved && !dirty && !save.isError ? <Notice tone="success">{t('common.saved')}</Notice> : null}
      <ButtonRow>
        <Button title={t('common.save')} onPress={submit} loading={save.isPending} disabled={!dirty} />
      </ButtonRow>
      <Paragraph center>{t('preferences.note')}</Paragraph>
    </Screen>
  );
}

/** One thing to state, under its name. */
function Group({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  const colors = useColors();
  return (
    <View style={styles.group}>
      <View style={styles.head}>
        <Text accessibilityRole="header" style={[styles.label, { color: colors.muted }]}>
          {label.toUpperCase()}
        </Text>
        {hint ? <Text style={[styles.hint, { color: colors.muted }]}>{hint}</Text> : null}
      </View>
      {children}
    </View>
  );
}

const styles = StyleSheet.create({
  group: { gap: 10 },
  head: { gap: 2, paddingHorizontal: 4 },
  label: { fontFamily: fonts.semibold, fontSize: 13, letterSpacing: 0.4 },
  hint: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  chips: { flexDirection: 'row', flexWrap: 'wrap', gap: spacing.s },
});
