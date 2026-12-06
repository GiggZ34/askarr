import { Stack, useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert, Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { useConversations, useDeleteConversation, useManualRefresh, useMe } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Divider, LoadError, Loading, Notice, Paragraph, Screen, Section } from '@/components/ui';
import { useCurrentConversation } from '@/features/discussion/current';
import { profileName } from '@/features/profiles/name';
import { currentLanguage, errorText } from '@/i18n';
import { fonts, useColors } from '@/theme';

type Summary = Schemas['ConversationSummary'];
type Period = 'today' | 'thisWeek' | 'earlier';

const DAY_MS = 24 * 60 * 60 * 1000;

function periodOf(date: Date, now: Date): Period {
  if (date.toDateString() === now.toDateString()) return 'today';
  return now.getTime() - date.getTime() < 7 * DAY_MS ? 'thisWeek' : 'earlier';
}

/** Every conversation, the most recently active first: the way back to a past proposal. */
export default function HistoryScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const { id: current, open } = useCurrentConversation();
  const conversations = useConversations();
  const remove = useDeleteConversation();
  const me = useMe();
  const { refreshing, refresh } = useManualRefresh(conversations.refetch);

  const show = (id: string | null) => {
    open(id);
    router.back();
  };
  const newButton = () => (
    <Pressable accessibilityRole="button" accessibilityLabel={t('discussion.newConversation')} hitSlop={12} onPress={() => show(null)}>
      <Icon name="add" color={colors.accentText} size={22} strokeWidth={2.2} />
    </Pressable>
  );

  if (conversations.isPending) return <Loading />;
  if (conversations.isError) return <LoadError error={conversations.error} onRetry={() => void conversations.refetch()} />;

  const now = new Date();
  // A conversation never written in is not worth a line.
  const items = conversations.data.pages.flatMap((page) => page.items).filter((item) => item.title !== '');
  const periods: Period[] = ['today', 'thisWeek', 'earlier'];
  const confirmRemoval = (item: Summary) =>
    Alert.alert(t('history.deleteTitle'), t('history.deleteBody'), [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('history.delete'),
        style: 'destructive',
        onPress: () =>
          remove.mutate(item.id, {
            onSuccess: () => {
              if (item.id === current) open(null);
            },
          }),
      },
    ]);

  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      <Stack.Screen options={{ headerRight: newButton }} />
      {items.length === 0 ? <Paragraph>{t('history.empty')}</Paragraph> : null}
      {periods.map((period) => {
        const group = items.filter((item) => periodOf(new Date(item.updatedAt), now) === period);
        if (group.length === 0) return null;
        return (
          <Section key={period} title={t(`history.${period}`)} rows>
            {group.map((item, index) => (
              <Fragment key={item.id}>
                {index > 0 ? <Divider /> : null}
                <ConversationRow
                  item={item}
                  period={period}
                  // Only the person who opened a conversation deletes it.
                  mine={item.openedBy.id === me.data?.profile.id}
                  onPress={() => show(item.id)}
                  onLongPress={() => confirmRemoval(item)}
                />
              </Fragment>
            ))}
          </Section>
        );
      })}
      {remove.isError ? <Notice tone="error">{errorText(t, remove.error)}</Notice> : null}
      {conversations.hasNextPage ? (
        <ButtonRow>
          <Button
            title={t('journal.more')}
            variant="secondary"
            loading={conversations.isFetchingNextPage}
            onPress={() => void conversations.fetchNextPage()}
          />
        </ButtonRow>
      ) : null}
    </Screen>
  );
}

function ConversationRow({
  item,
  period,
  mine,
  onPress,
  onLongPress,
}: {
  item: Summary;
  period: Period;
  mine: boolean;
  onPress: () => void;
  onLongPress: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const language = currentLanguage();
  const date = new Date(item.updatedAt);
  const when =
    period === 'today'
      ? date.toLocaleTimeString(language, { hour: '2-digit', minute: '2-digit' })
      : period === 'thisWeek'
        ? date.toLocaleDateString(language, { weekday: 'long' })
        : date.toLocaleDateString(language, { day: 'numeric', month: 'short' });
  const { count, added, titles } = item.proposals;
  const counted = (key: 'proposals' | 'added', n: number) => t(`history.${key}${n > 1 ? 'Many' : 'One'}`, { n });
  // A conversation for several people says with whom, or who shared it. A server one
  // version behind does not send the people: the conversation is then the person's own.
  const participants = item.participants ?? [];
  const shared =
    participants.length === 0
      ? null
      : mine
        ? t('history.with', { names: participants.map((person) => profileName(t, person)).join(', ') })
        : t('history.sharedBy', { name: profileName(t, item.openedBy) });

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityHint={mine ? t('history.deleteHint') : undefined}
      onPress={onPress}
      onLongPress={mine ? onLongPress : undefined}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      <View style={styles.text}>
        <Text numberOfLines={1} style={[styles.title, { color: colors.text }]}>
          {item.title}
        </Text>
        {shared ? (
          <View style={styles.shared}>
            <Icon name="people" color={colors.accentText} size={14} strokeWidth={2.2} />
            <Text numberOfLines={1} style={[styles.sharedText, { color: colors.accentText }]}>
              {shared}
            </Text>
          </View>
        ) : null}
        {count === 0 ? (
          <Text style={[styles.detail, { color: colors.muted }]}>{t('history.none')}</Text>
        ) : (
          <Text numberOfLines={1} style={[styles.detail, { color: colors.muted }]}>
            {counted('proposals', count)}
            {added > 0 ? <Text style={{ color: colors.success }}> · {counted('added', added)}</Text> : null}
            {titles.length > 0 ? ` · ${titles.join(', ')}` : ''}
          </Text>
        )}
      </View>
      <Text style={[styles.when, { color: colors.muted }]}>{when}</Text>
      <Icon name="chevronRight" color={colors.faint} size={16} strokeWidth={2.4} />
    </Pressable>
  );
}

const styles = StyleSheet.create({
  row: { flexDirection: 'row', alignItems: 'center', gap: 10, minHeight: 68, paddingVertical: 10 },
  text: { flex: 1, gap: 2 },
  title: { fontFamily: fonts.regular, fontSize: 16 },
  detail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  shared: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  sharedText: { flexShrink: 1, fontFamily: fonts.semibold, fontSize: 13, lineHeight: 18 },
  when: { fontFamily: fonts.regular, fontSize: 13 },
  pressed: { opacity: 0.55 },
});
