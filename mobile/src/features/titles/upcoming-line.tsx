import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { Icon } from '@/components/icons';
import { currentLanguage } from '@/i18n';
import { fonts, useColors } from '@/theme';

import { type Upcoming, upcomingText } from './upcoming';

/** "Au cinéma le 16 déc." under a title still to come. */
export function UpcomingLine({ upcoming, large = false }: { upcoming: Upcoming; large?: boolean }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View style={styles.line}>
      <Icon name="calendar" color={colors.accentText} size={large ? 16 : 14} strokeWidth={2.2} />
      <Text style={[large ? styles.large : styles.text, { color: colors.accentText }]}>
        {upcomingText(t, upcoming, currentLanguage())}
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  line: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  text: { fontFamily: fonts.semibold, fontSize: 13 },
  large: { fontFamily: fonts.semibold, fontSize: 15 },
});
