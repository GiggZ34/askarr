import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { useStreamingCountries, useTitleWatch } from '@/api/hooks';
import { Button, ButtonRow, Divider } from '@/components/ui';
import { openWebPage } from '@/lib/links';
import { fonts, radius, spacing, useColors } from '@/theme';

import { type Offer, countryName } from './choice';
import { PlatformLogo } from './platform-logo';

/** The offers shown before the link to all of them. */
const SHOWN = 6;

/**
 * Where the person can watch a title: their subscriptions first, those of other countries
 * included, then the other offers of their country. Nothing when no platform has it.
 */
export function WhereToWatch({
  mediaType,
  tmdbId,
  heading,
}: {
  mediaType: 'movie' | 'tv';
  tmdbId: number;
  heading: (text: string) => React.ReactNode;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const watch = useTitleWatch(mediaType, tmdbId);
  const countries = useStreamingCountries();
  const options = watch.data;
  if (!options || options.offers.length === 0) return null;
  const name = (code: string) => countryName(countries.data, code);

  const status = (offer: Offer) => {
    if (offer.mine) {
      return offer.country === options.country
        ? t('streaming.kind.mine')
        : t('streaming.kind.mineAbroad', { country: name(offer.country) });
    }
    return t(`streaming.kind.${offer.kind}`);
  };

  return (
    <View style={styles.section}>
      {heading(t('streaming.where'))}
      <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
        {options.offers.slice(0, SHOWN).map((offer, index) => (
          <View key={`${offer.country}:${offer.providerId}`}>
            {index > 0 ? <Divider /> : null}
            <View style={styles.row} accessible accessibilityLabel={`${offer.name}, ${status(offer)}`}>
              <PlatformLogo name={offer.name} logoUrl={offer.logoUrl} />
              <View style={styles.text}>
                <Text style={[styles.name, { color: colors.text }]}>{offer.name}</Text>
                <Text style={[styles.status, { color: offer.mine ? colors.success : colors.muted }]}>
                  {status(offer)}
                </Text>
              </View>
            </View>
          </View>
        ))}
      </View>
      {options.link ? (
        <ButtonRow>
          <Button
            title={t('streaming.openWhere')}
            variant="secondary"
            onPress={() => openWebPage(options.link ?? '')}
          />
        </ButtonRow>
      ) : null}
      <Text style={[styles.source, { color: colors.faint }]}>
        {t('streaming.whereSource', { country: name(options.country) })}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  section: { gap: 10 },
  card: { borderRadius: radius.card, borderWidth: 1, paddingHorizontal: spacing.l },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 56, paddingVertical: 6 },
  text: { flex: 1, gap: 2 },
  name: { fontFamily: fonts.regular, fontSize: 16 },
  status: { fontFamily: fonts.regular, fontSize: 13 },
  source: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18, paddingHorizontal: 4 },
});
