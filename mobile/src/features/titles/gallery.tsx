import { useTranslation } from 'react-i18next';
import { Image, Pressable, ScrollView, StyleSheet, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Icon } from '@/components/icons';
import { radius, spacing, useColors } from '@/theme';

const WIDTH = 250;
const HEIGHT = 141;

/** The trailer and the pictures of a title, side by side. The row runs to the edges of the screen. */
export function Gallery({
  title,
  trailer,
  images,
  onPlay,
}: {
  title: string;
  trailer: Schemas['Trailer'] | null | undefined;
  images: string[];
  onPlay: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <ScrollView horizontal showsHorizontalScrollIndicator={false} style={styles.strip} contentContainerStyle={styles.content}>
      {trailer ? (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('media.watchTrailer')}
          onPress={onPlay}
          style={({ pressed }) => [styles.tile, { backgroundColor: colors.divider }, pressed && styles.pressed]}
        >
          <Image source={{ uri: trailer.thumbnailUrl }} resizeMode="cover" style={styles.picture} />
          <View style={styles.playLayer}>
            <View style={[styles.play, { backgroundColor: colors.surface }]}>
              <Icon name="play" color={colors.accentText} size={22} strokeWidth={2.4} />
            </View>
          </View>
        </Pressable>
      ) : null}
      {images.map((url, index) => (
        <Image
          key={url}
          source={{ uri: url }}
          accessibilityLabel={t('media.picture', { title, n: index + 1 })}
          resizeMode="cover"
          style={[styles.tile, { backgroundColor: colors.divider }]}
        />
      ))}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  strip: { marginHorizontal: -spacing.l },
  content: { paddingHorizontal: spacing.l, gap: 10 },
  tile: { width: WIDTH, height: HEIGHT, borderRadius: radius.card, overflow: 'hidden' },
  picture: { width: WIDTH, height: HEIGHT },
  playLayer: { position: 'absolute', left: 0, right: 0, top: 0, bottom: 0, alignItems: 'center', justifyContent: 'center' },
  play: { width: 48, height: 48, borderRadius: 24, alignItems: 'center', justifyContent: 'center' },
  pressed: { opacity: 0.7 },
});
