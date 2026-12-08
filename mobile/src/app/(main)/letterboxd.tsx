import { Fragment, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import { useFollowLetterboxd, useLetterboxd } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Divider, LoadError, Loading, Notice, Screen, Section } from '@/components/ui';
import { errorText } from '@/i18n';
import { fonts, radius, spacing, useColors } from '@/theme';

/**
 * The Letterboxd accounts this profile follows. The server reads their public feeds;
 * the agent reads their reviews of a film. Nothing is written to Letterboxd.
 */
export default function LetterboxdScreen() {
  const { t } = useTranslation();
  const colors = useColors();
  const followed = useLetterboxd();
  const change = useFollowLetterboxd();
  const [username, setUsername] = useState('');
  const [leaving, setLeaving] = useState<string | null>(null);

  if (followed.isPending) return <Loading />;
  if (followed.isError) return <LoadError error={followed.error} onRetry={() => void followed.refetch()} />;

  const follow = () => {
    const name = username.trim();
    if (name === '') return;
    change.mutate({ username: name, follow: true }, { onSuccess: () => setUsername('') });
  };
  const unfollow = (name: string) => {
    setLeaving(name);
    change.mutate({ username: name, follow: false }, { onSettled: () => setLeaving(null) });
  };
  const items = followed.data.items;

  return (
    <Screen inset refreshing={followed.isRefetching} onRefresh={() => void followed.refetch()}>
      {items.length > 0 ? (
        <Section title={t('letterboxd.followed')} rows>
          {items.map((item, index) => (
            <Fragment key={item.username}>
              {index > 0 ? <Divider /> : null}
              <View style={styles.row}>
                <View style={styles.rowText}>
                  <Text style={[styles.name, { color: colors.text }]}>{item.username}</Text>
                  <Text style={[styles.detail, { color: colors.muted }]}>
                    {t('letterboxd.reviews', { count: item.reviews })}
                  </Text>
                </View>
                {leaving === item.username ? (
                  <ActivityIndicator color={colors.muted} style={styles.remove} />
                ) : (
                  <Pressable
                    accessibilityRole="button"
                    accessibilityLabel={t('letterboxd.unfollow', { name: item.username })}
                    onPress={() => unfollow(item.username)}
                    hitSlop={8}
                    style={({ pressed }) => [styles.remove, pressed && styles.pressed]}
                  >
                    <Icon name="cross" color={colors.faint} size={16} strokeWidth={2.4} />
                  </Pressable>
                )}
              </View>
            </Fragment>
          ))}
        </Section>
      ) : null}
      <View style={styles.add}>
        <TextInput
          accessibilityLabel={t('letterboxd.username')}
          placeholder={t('letterboxd.username')}
          placeholderTextColor={colors.faint}
          value={username}
          onChangeText={setUsername}
          onSubmitEditing={follow}
          autoCapitalize="none"
          autoCorrect={false}
          returnKeyType="done"
          style={[styles.input, { backgroundColor: colors.field, borderColor: colors.border, color: colors.text }]}
        />
        <Pressable
          accessibilityRole="button"
          accessibilityState={{ disabled: username.trim() === '' || change.isPending }}
          disabled={username.trim() === '' || change.isPending}
          onPress={follow}
          style={({ pressed }) => [
            styles.follow,
            { backgroundColor: colors.accent },
            (username.trim() === '' || pressed) && styles.pressed,
          ]}
        >
          {change.isPending && leaving === null ? (
            <ActivityIndicator color={colors.onAccent} />
          ) : (
            <Text style={[styles.followText, { color: colors.onAccent }]}>{t('letterboxd.follow')}</Text>
          )}
        </Pressable>
      </View>
      {change.isError ? <Notice tone="error">{errorText(t, change.error)}</Notice> : null}
    </Screen>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', minHeight: 60, gap: spacing.s },
  rowText: { flex: 1, gap: 2 },
  name: { fontFamily: fonts.regular, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13 },
  remove: { width: 44, height: 44, alignItems: 'center', justifyContent: 'center' },
  pressed: { opacity: 0.6 },
  add: { flexDirection: 'row', alignItems: 'center', gap: spacing.s },
  follow: { height: 48, paddingHorizontal: 18, borderRadius: radius.control, alignItems: 'center', justifyContent: 'center' },
  followText: { fontFamily: fonts.semibold, fontSize: 16 },
  input: {
    flex: 1,
    height: 48,
    borderWidth: 1,
    borderRadius: radius.control,
    paddingHorizontal: spacing.m,
    fontFamily: fonts.regular,
    fontSize: 16,
  },
});
