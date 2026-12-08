import { Pressable, StyleSheet, Text, View } from 'react-native';

import { Icon } from '@/components/icons';
import { fonts, spacing, useColors } from '@/theme';

import { PlatformLogo } from './platform-logo';

/** A platform to subscribe to, or to stop: its logo, its name, and a box to tick. */
export function PlatformRow({
  name,
  logoUrl,
  detail,
  checked,
  onPress,
}: {
  name: string;
  logoUrl: string | null | undefined;
  detail?: string;
  checked: boolean;
  onPress: () => void;
}) {
  const colors = useColors();
  return (
    <Pressable
      accessibilityRole="checkbox"
      accessibilityState={{ checked }}
      accessibilityLabel={detail ? `${name}, ${detail}` : name}
      onPress={onPress}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      <PlatformLogo name={name} logoUrl={logoUrl} />
      <View style={styles.text}>
        <Text style={[styles.name, { color: colors.text }]}>{name}</Text>
        {detail ? <Text style={[styles.detail, { color: colors.muted }]}>{detail}</Text> : null}
      </View>
      {checked ? (
        <View style={[styles.box, { backgroundColor: colors.accent, borderColor: colors.accent }]}>
          <Icon name="tick" color={colors.onAccent} size={16} strokeWidth={3} />
        </View>
      ) : (
        <View style={[styles.box, { borderColor: colors.border }]} />
      )}
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 56, paddingVertical: 6 },
  pressed: { opacity: 0.55 },
  text: { flex: 1, gap: 2 },
  name: { fontFamily: fonts.regular, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13 },
  box: { width: 24, height: 24, borderRadius: 7, borderWidth: 2, alignItems: 'center', justifyContent: 'center' },
});
