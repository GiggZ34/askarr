import { useTranslation } from 'react-i18next';
import { Image, ScrollView, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Icon } from '@/components/icons';
import { fonts, spacing, useColors } from '@/theme';

const PHOTO = 72;

/** The cast of a title: a portrait, a name and a role each. The row runs to the edges of the screen. */
export function CastStrip({ cast }: { cast: Schemas['CastMember'][] }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} style={styles.strip} contentContainerStyle={styles.content}>
      {cast.map((member, index) => (
        <View key={`${member.name}-${index}`} style={styles.member}>
          {member.photoUrl ? (
            <Image
              source={{ uri: member.photoUrl }}
              accessibilityLabel={t('media.portrait', { name: member.name })}
              resizeMode="cover"
              style={[styles.photo, { backgroundColor: colors.divider }]}
            />
          ) : (
            <View style={[styles.photo, styles.empty, { backgroundColor: colors.divider }]}>
              <Icon name="person" color={colors.faint} size={30} strokeWidth={1.8} />
            </View>
          )}
          <Text numberOfLines={2} style={[styles.name, { color: colors.text }]}>
            {member.name}
          </Text>
          {member.character ? (
            <Text numberOfLines={2} style={[styles.role, { color: colors.muted }]}>
              {member.character}
            </Text>
          ) : null}
        </View>
      ))}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  strip: { marginHorizontal: -spacing.l },
  content: { paddingHorizontal: spacing.l, gap: 14 },
  member: { width: 84, alignItems: 'center', gap: 6 },
  photo: { width: PHOTO, height: PHOTO, borderRadius: PHOTO / 2 },
  empty: { alignItems: 'center', justifyContent: 'center' },
  name: { fontFamily: fonts.semibold, fontSize: 13, lineHeight: 17, textAlign: 'center' },
  role: { fontFamily: fonts.regular, fontSize: 12, lineHeight: 16, textAlign: 'center' },
});
