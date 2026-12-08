import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Icon } from '@/components/icons';
import { Title } from '@/components/ui';
import { profileName } from '@/features/profiles/name';
import { fonts, spacing, useColors } from '@/theme';

import { Initial } from './messages';

function HeaderButton({
  icon,
  label,
  onPress,
  end = false,
}: {
  icon: 'list' | 'add';
  label: string;
  onPress: () => void;
  end?: boolean;
}) {
  const colors = useColors();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      style={({ pressed }) => [styles.barButton, end && styles.barButtonEnd, pressed && styles.pressed]}
    >
      <Icon name={icon} color={colors.accentText} size={22} strokeWidth={2.2} />
    </Pressable>
  );
}

/** A bar once the conversation has started; before, the large title of the page. */
export function DiscussionHeader({
  started,
  onHistory,
  onNew,
}: {
  started: boolean;
  onHistory: () => void;
  onNew: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  return started ? (
    <View style={styles.bar}>
      <HeaderButton icon="list" label={t('discussion.history')} onPress={onHistory} />
      <Text accessibilityRole="header" style={[styles.barTitle, { color: colors.text }]}>
        {t('discussion.title')}
      </Text>
      <HeaderButton icon="add" label={t('discussion.newConversation')} onPress={onNew} end />
    </View>
  ) : (
    <View style={styles.home}>
      <View style={styles.flex}>
        <Title size={34}>{t('discussion.title')}</Title>
      </View>
      <Pressable
        accessibilityRole="button"
        onPress={onHistory}
        style={({ pressed }) => [styles.historyLink, pressed && styles.pressed]}
      >
        <Icon name="list" color={colors.accentText} strokeWidth={2.2} />
        <Text style={[styles.historyText, { color: colors.accentText }]}>{t('discussion.history')}</Text>
      </Pressable>
    </View>
  );
}

/** Who else is in the conversation: who opened it, for someone invited; who was invited, for the one who opened it. */
export function Participants({
  conversation,
  invited,
}: {
  conversation: Schemas['ConversationDetail'];
  invited: boolean;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  return invited ? (
    <View style={[styles.shared, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      <Icon name="people" color={colors.accentText} size={18} strokeWidth={2} />
      <Text style={[styles.sharedText, { color: colors.muted }]}>
        {t('discussion.openedBy', { name: profileName(t, conversation.openedBy) })}
      </Text>
    </View>
  ) : (
    <View style={styles.with}>
      <Icon name="people" color={colors.muted} size={16} strokeWidth={2} />
      <Text style={[styles.withText, { color: colors.muted }]}>{t('discussion.with')}</Text>
      {conversation.participants.map((person) => (
        <View key={person.id} style={[styles.chip, { backgroundColor: colors.divider }]}>
          <Initial name={profileName(t, person)} size={20} onTint />
          <Text style={[styles.chipText, { color: colors.text }]}>{profileName(t, person)}</Text>
        </View>
      ))}
      {conversation.invitations
        .filter((invitation) => invitation.status === 'pending')
        .map(({ person }) => (
          <View key={person.id} style={[styles.chip, styles.pending, { borderColor: colors.border }]}>
            <Icon name="clock" color={colors.muted} size={14} strokeWidth={2.2} />
            <Text style={[styles.chipText, { color: colors.muted }]}>
              {t('discussion.pending', { name: profileName(t, person) })}
            </Text>
          </View>
        ))}
    </View>
  );
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  bar: { flexDirection: 'row', alignItems: 'center', height: 44, paddingHorizontal: spacing.l, marginTop: spacing.s },
  barTitle: { flex: 1, textAlign: 'center', fontFamily: fonts.titleSemibold, fontSize: 17 },
  barButton: { width: 44, height: 44, justifyContent: 'center' },
  barButtonEnd: { alignItems: 'flex-end' },
  home: { flexDirection: 'row', alignItems: 'center', gap: spacing.s, paddingHorizontal: spacing.l, paddingTop: spacing.xl },
  historyLink: { flexDirection: 'row', alignItems: 'center', gap: 6, minHeight: 44 },
  historyText: { fontFamily: fonts.semibold, fontSize: 15 },
  with: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: 8, paddingHorizontal: spacing.l, paddingTop: spacing.s },
  withText: { fontFamily: fonts.regular, fontSize: 13 },
  chip: { flexDirection: 'row', alignItems: 'center', gap: 6, height: 28, paddingLeft: 4, paddingRight: 10, borderRadius: 14 },
  chipText: { fontFamily: fonts.semibold, fontSize: 13 },
  pending: { borderWidth: 1, borderStyle: 'dashed', paddingLeft: 8 },
  shared: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 10,
    marginHorizontal: spacing.l,
    marginTop: spacing.s,
    paddingVertical: 10,
    paddingHorizontal: 12,
    borderWidth: 1,
    borderRadius: 12,
  },
  sharedText: { flex: 1, fontFamily: fonts.regular, fontSize: 14 },
  pressed: { opacity: 0.55 },
});
