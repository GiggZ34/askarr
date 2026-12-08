import { useLocalSearchParams, useRouter } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { useStreamingCountries } from '@/api/hooks';
import { Field, ListScreen, LoadError, Loading, Row } from '@/components/ui';
import { matching } from '@/features/streaming/choice';
import { handCountry } from '@/features/streaming/country-pick';

/**
 * A country, for where the person watches from (`home`) or for a subscription of
 * another country (`browse`). The choice goes back to the subscriptions.
 */
export default function StreamingCountryScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const params = useLocalSearchParams<{ mode?: string; current?: string }>();
  const countries = useStreamingCountries();
  const [query, setQuery] = useState('');
  if (countries.isPending) return <Loading />;
  if (countries.isError) return <LoadError error={countries.error} onRetry={() => void countries.refetch()} />;

  const pick = (code: string) => {
    handCountry({ mode: params.mode === 'home' ? 'home' : 'browse', code });
    router.back();
  };
  const shown = matching(countries.data, query);

  return (
    <ListScreen
      data={shown}
      keyOf={(country) => country.code}
      renderRow={(country) => (
        <Row
          label={country.name}
          value={country.code === params.current ? t('streaming.current') : undefined}
          onPress={() => pick(country.code)}
        />
      )}
      header={
        <Field
          label={t('streaming.countrySearch')}
          value={query}
          onChangeText={setQuery}
          placeholder={t('streaming.countryPlaceholder')}
          returnKeyType="search"
        />
      }
    />
  );
}
