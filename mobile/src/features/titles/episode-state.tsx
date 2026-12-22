import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { fonts, useColors } from '@/theme';

import type { Episode } from './episodes';

/** Where an episode is, in a word: its file is there, it downloads, it was asked for, it is to come. */
export function EpisodeState({ episode }: { episode: Pick<Episode, 'status' | 'percent'> }) {
  const { t } = useTranslation();
  const colors = useColors();
  const { status } = episode;
  const color = status === 'available' ? colors.success : status === 'downloading' ? colors.accentText : colors.muted;
  const text =
    status === 'downloading' && episode.percent != null ? `${episode.percent} %` : t(`episodes.status.${status}`);
  return (
    <View accessible accessibilityLabel={t(`episodes.status.${status}`)} style={styles.state}>
      {/* The dot goes with the word: the state is not told by colour alone. */}
      {status === 'available' ? <View style={[styles.dot, { backgroundColor: color }]} /> : null}
      <Text style={[status === 'downloading' ? styles.strong : styles.text, { color }]}>{text}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  state: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  text: { fontFamily: fonts.regular, fontSize: 13 },
  strong: { fontFamily: fonts.semibold, fontSize: 13 },
});
