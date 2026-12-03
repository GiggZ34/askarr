import { StyleSheet, Text, View } from 'react-native';
import Svg, { Circle, Path } from 'react-native-svg';

import { fonts, useColors } from '@/theme';

/** The Askarr mark: a speech bubble holding a spark and two signal arcs. */
export function Logo({ size = 72 }: { size?: number }) {
  const colors = useColors();
  return (
    <Svg width={size} height={size} viewBox="0 0 120 120" accessibilityRole="image" accessibilityLabel="Askarr">
      <Circle cx={60} cy={56} r={44} fill={colors.logo} />
      <Path d="M22 108 L27 78 L50 98 Z" fill={colors.logo} stroke={colors.logo} strokeWidth={4} strokeLinejoin="round" />
      <Path
        d="M57.2 34.5 A30 30 0 0 1 81.5 58.8"
        fill="none"
        stroke={colors.onLogo}
        strokeWidth={5}
        strokeLinecap="round"
        opacity={0.55}
      />
      <Path d="M55.1 46.3 A18 18 0 0 1 69.7 60.9" fill="none" stroke={colors.onLogo} strokeWidth={5} strokeLinecap="round" />
      <Path d="M52 53 Q53.5 62.5 63 64 Q53.5 65.5 52 75 Q50.5 65.5 41 64 Q50.5 62.5 52 53 Z" fill={colors.onLogo} />
    </Svg>
  );
}

/** The mark next to the name, as on the pairing screen of the art direction. */
export function LogoWithName() {
  const colors = useColors();
  return (
    <View style={styles.row}>
      <Logo size={36} />
      <Text style={[styles.name, { color: colors.text }]}>
        ask<Text style={{ color: colors.accentText }}>arr</Text>
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  name: { fontFamily: fonts.titleSemibold, fontSize: 22, letterSpacing: -0.6 },
});
