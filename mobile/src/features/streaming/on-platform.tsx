import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { useStreaming, useTitleWatch } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { fonts, useColors } from '@/theme';

import { firstMine, platformLabel } from './choice';

/** "On Netflix" under a title included in one of the person's subscriptions. */
export function OnPlatform({ mediaType, tmdbId }: { mediaType: 'movie' | 'tv'; tmdbId: number }) {
  const streaming = useStreaming();
  // Nobody asks where a title is for a person who subscribes to nothing.
  const subscribed = (streaming.data?.subscriptions.length ?? 0) > 0;
  const watch = useTitleWatch(mediaType, tmdbId, subscribed);
  const mine = subscribed ? firstMine(watch.data?.offers) : undefined;
  if (!mine || !watch.data) return null;
  return <OnPlatformLine on={mine} home={watch.data.country} />;
}

/** "On Netflix", or "On Netflix US" for a subscription of another country. */
export function OnPlatformLine({ on, home }: { on: { name: string; country: string }; home: string }) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View style={styles.line}>
      <Icon name="tv" color={colors.success} size={14} strokeWidth={2.2} />
      <Text style={[styles.text, { color: colors.success }]}>{t('streaming.on', { platform: platformLabel(on, home) })}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  line: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  text: { fontFamily: fonts.semibold, fontSize: 13 },
});
