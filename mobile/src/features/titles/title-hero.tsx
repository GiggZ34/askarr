import { useTranslation } from 'react-i18next';
import { Image, StyleSheet, View } from 'react-native';
import Svg, { Defs, LinearGradient, Rect, Stop } from 'react-native-svg';

import { useColors } from '@/theme';

export const HERO_HEIGHT = 300;
/** Without a picture the top of the page only leaves room for the back button. */
export const HERO_HEIGHT_EMPTY = 150;
const FADE = 120;

/** Wide picture at the top of the page of a title, fading into the page under it. */
export function TitleHero({ title, backdropUrl }: { title: string; backdropUrl: string | null | undefined }) {
  const { t } = useTranslation();
  const colors = useColors();
  if (!backdropUrl) return <View style={{ height: HERO_HEIGHT_EMPTY }} />;
  return (
    <View style={[styles.hero, { backgroundColor: colors.divider }]}>
      <Image
        source={{ uri: backdropUrl }}
        accessibilityLabel={t('media.backdrop', { title })}
        resizeMode="cover"
        style={styles.picture}
      />
      <Svg width="100%" height={FADE} style={styles.fade} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
        <Defs>
          <LinearGradient id="fade" x1="0" y1="0" x2="0" y2="1">
            <Stop offset="0" stopColor={colors.background} stopOpacity={0} />
            <Stop offset="1" stopColor={colors.background} stopOpacity={1} />
          </LinearGradient>
        </Defs>
        <Rect width="100%" height={FADE} fill="url(#fade)" />
      </Svg>
    </View>
  );
}

const styles = StyleSheet.create({
  hero: { height: HERO_HEIGHT },
  picture: { width: '100%', height: HERO_HEIGHT },
  fade: { position: 'absolute', left: 0, right: 0, bottom: 0 },
});
