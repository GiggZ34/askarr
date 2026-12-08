import { useState } from 'react';
import { Image, StyleSheet, Text, View } from 'react-native';

import { fonts, useColors } from '@/theme';

/** The logo TMDB gives for a platform, or its initials when there is none. */
export function PlatformLogo({ name, logoUrl, size = 36 }: { name: string; logoUrl: string | null | undefined; size?: number }) {
  const colors = useColors();
  const [broken, setBroken] = useState(false);
  const frame = { width: size, height: size, borderRadius: Math.round(size / 4) };
  if (logoUrl && !broken) {
    return (
      <Image
        source={{ uri: logoUrl }}
        accessibilityIgnoresInvertColors
        onError={() => setBroken(true)}
        style={[frame, { backgroundColor: colors.divider }]}
      />
    );
  }
  const initials = name
    .replace(/\+/g, ' +')
    .split(/[\s.]+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => word[0])
    .join('');
  return (
    <View style={[frame, styles.empty, { backgroundColor: colors.divider, borderColor: colors.border }]}>
      <Text style={[styles.initials, { color: colors.text, fontSize: size >= 32 ? 13 : 10 }]}>{initials}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  empty: { borderWidth: 1, alignItems: 'center', justifyContent: 'center' },
  initials: { fontFamily: fonts.title },
});
