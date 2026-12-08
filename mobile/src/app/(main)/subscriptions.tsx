import { useFocusEffect, useRouter } from 'expo-router';
import { useCallback, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, StyleSheet, Text, View } from 'react-native';

import { useSaveStreaming, useStreaming, useStreamingCountries, useStreamingPlatforms } from '@/api/hooks';
import { Divider, Failure, Field, ListScreen, LoadError, Loading, Paragraph, Row, Section, Toggle } from '@/components/ui';
import {
  type StreamingChoice,
  type StreamingView,
  byName,
  countryName,
  isSubscribed,
  matching,
  toChoice,
  withToggled,
} from '@/features/streaming/choice';
import { takeCountry } from '@/features/streaming/country-pick';
import { PlatformRow } from '@/features/streaming/platform-row';
import { fonts, spacing, useColors } from '@/theme';

type Named = { name: string; logoUrl?: string | null };

const key = (providerId: number, country: string) => `${country}:${providerId}`;

/**
 * The streaming platforms of the profile, each in its country. Every change is saved at
 * once. The country chosen on the list of countries comes back in memory: where the
 * person watches from, or another country to browse; `browse` lists that country's
 * platforms, for a subscription watched from abroad.
 */
export default function SubscriptionsScreen() {
  const stored = useStreaming();
  if (stored.isPending) return <Loading />;
  if (stored.isError) return <LoadError error={stored.error} onRetry={() => void stored.refetch()} />;
  return <Subscriptions stored={stored.data} />;
}

function Subscriptions({ stored }: { stored: StreamingView }) {
  const { t } = useTranslation();
  const colors = useColors();
  const router = useRouter();
  const save = useSaveStreaming();
  const countries = useStreamingCountries();
  const [choice, setChoice] = useState<StreamingChoice>(() => toChoice(stored));
  const [names, setNames] = useState(
    () => new Map<string, Named>(stored.subscriptions.map((sub) => [key(sub.providerId, sub.country), sub])),
  );
  const [query, setQuery] = useState('');
  // Without a choice, the person watches from the server's country.
  const home = choice.country ?? stored.country;
  const [browsed, setBrowsed] = useState<string | null>(null);
  const browse = browsed ?? home;
  const platforms = useStreamingPlatforms(browse);

  const change = (next: StreamingChoice) => {
    setChoice(next);
    save.mutate(next);
  };

  // The country chosen on the list of countries, back on this screen.
  useFocusEffect(
    useCallback(() => {
      const pick = takeCountry();
      if (!pick) return;
      if (pick.mode === 'browse') setBrowsed(pick.code);
      else if (pick.code !== choice.country) change({ ...choice, country: pick.code });
      // With the choice of now: the subscriptions ticked since the screen opened stay.
      // `change` follows `choice`.
      // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [choice]),
  );

  const toggle = (providerId: number, country: string, named: Named) => {
    setNames((known) => new Map(known).set(key(providerId, country), named));
    change(withToggled(choice, providerId, country));
  };

  const mine = (choice.subscriptions ?? []).map((sub) => ({
    ...sub,
    ...(names.get(key(sub.providerId, sub.country)) ?? { name: `#${sub.providerId}`, logoUrl: null }),
  }));
  const shownMine = byName(matching(mine, query));
  const others = byName(
    matching(
      (platforms.data ?? []).filter((platform) => !isSubscribed(choice, platform.id, browse)),
      query,
    ),
  );
  const name = (code: string) => countryName(countries.data, code);

  return (
    <ListScreen
      data={others}
      keyOf={(platform) => String(platform.id)}
      renderRow={(platform) => (
        <PlatformRow
          name={platform.name}
          logoUrl={platform.logoUrl}
          checked={false}
          onPress={() => toggle(platform.id, browse, platform)}
        />
      )}
      header={
        <>
          <Paragraph>{t('streaming.intro')}</Paragraph>

          <Section rows>
            <Row
              label={t('streaming.country')}
              value={name(home)}
              onPress={() => router.push({ pathname: '/streaming-country', params: { mode: 'home', current: home } })}
            />
          </Section>

          <Field
            label={t('streaming.search')}
            value={query}
            onChangeText={setQuery}
            placeholder={t('streaming.searchPlaceholder')}
            returnKeyType="search"
          />

          <Section title={t('streaming.mine', { count: mine.length })} rows>
            {shownMine.map((sub, index) => (
              <View key={key(sub.providerId, sub.country)}>
                {index > 0 ? <Divider /> : null}
                <PlatformRow
                  name={sub.name}
                  logoUrl={sub.logoUrl}
                  detail={name(sub.country)}
                  checked
                  onPress={() => toggle(sub.providerId, sub.country, sub)}
                />
              </View>
            ))}
            {mine.length === 0 ? <Text style={[styles.empty, { color: colors.muted }]}>{t('streaming.none')}</Text> : null}
            {shownMine.length > 0 || mine.length === 0 ? <Divider /> : null}
            <Row
              icon="add"
              label={t('streaming.otherCountry')}
              onPress={() => router.push({ pathname: '/streaming-country', params: { mode: 'browse', current: browse } })}
            />
          </Section>
        </>
      }
      title={t('streaming.all', { country: name(browse) })}
      empty={
        platforms.isPending ? (
          <ActivityIndicator style={styles.loading} color={colors.muted} />
        ) : platforms.isError ? (
          <Failure error={platforms.error} onRetry={() => void platforms.refetch()} />
        ) : (
          <Text style={[styles.empty, { color: colors.muted }]}>{t('streaming.nothingFound')}</Text>
        )
      }
      footer={
        <>
          {browse !== home ? (
            <Section rows>
              <Row label={t('streaming.backHome', { country: name(home) })} onPress={() => setBrowsed(null)} />
            </Section>
          ) : null}
          <Section footer={t('streaming.onlyMineHint')}>
            <Toggle
              label={t('streaming.onlyMine')}
              value={choice.onlyMine ?? false}
              onChange={(onlyMine) => change({ ...choice, onlyMine })}
            />
          </Section>
          {save.isError ? <Failure error={save.error} onRetry={() => save.mutate(choice)} /> : null}
          <Paragraph center>{t('streaming.source')}</Paragraph>
        </>
      }
    />
  );
}

const styles = StyleSheet.create({
  empty: { fontFamily: fonts.regular, fontSize: 15, paddingVertical: spacing.m },
  loading: { paddingVertical: spacing.l },
});
