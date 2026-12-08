import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import type { Schemas } from '@/api/client';
import { Icon } from '@/components/icons';
import { Button, ButtonRow } from '@/components/ui';
import { profileName } from '@/features/profiles/name';
import { fonts, radius, spacing, useColors } from '@/theme';

import type { InvitationNote } from './invitations';

/** Accept or refuse, side by side. */
function Answer({ onAnswer, busy }: { onAnswer: (accept: boolean) => void; busy: boolean }) {
  const { t } = useTranslation();
  return (
    <ButtonRow>
      <Button title={t('discussion.accept')} onPress={() => onAnswer(true)} loading={busy} />
      <Button title={t('discussion.refuse')} variant="secondary" onPress={() => onAnswer(false)} disabled={busy} />
    </ButtonRow>
  );
}

/** An invitation not answered yet, on the home of the discussion. */
export function InvitationCard({
  invitation,
  onAnswer,
  onOpen,
  busy,
}: {
  invitation: Schemas['PendingInvitation'];
  onAnswer: (accept: boolean) => void;
  /** Reads the conversation before answering. */
  onOpen: () => void;
  busy: boolean;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const name = profileName(t, invitation.invitedBy);
  return (
    <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      <View style={styles.head}>
        <Icon name="people" color={colors.accentText} size={18} strokeWidth={2} />
        <Text style={[styles.label, { color: colors.accentText }]}>{t('discussion.invitation')}</Text>
      </View>
      <Pressable
        accessibilityRole="button"
        accessibilityHint={t('discussion.readFirst')}
        onPress={onOpen}
        style={({ pressed }) => [styles.body, pressed && styles.pressed]}
      >
        <Text style={[styles.text, { color: colors.text }]}>
          {invitation.title
            ? t('discussion.invitedYou', { name, title: invitation.title })
            : t('discussion.invitedYouUntitled', { name })}
        </Text>
        <Text style={[styles.why, { color: colors.muted }]}>{t('discussion.invitationWhy')}</Text>
        <Text style={[styles.read, { color: colors.accentText }]}>{t('discussion.readFirst')}</Text>
      </Pressable>
      <Answer onAnswer={onAnswer} busy={busy} />
    </View>
  );
}

/** At the top of a conversation one was invited to and has not answered. */
export function InvitationBanner({
  by,
  onAnswer,
  busy,
}: {
  by: Schemas['Person'];
  onAnswer: (accept: boolean) => void;
  busy: boolean;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View style={[styles.banner, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      <Text style={[styles.bannerText, { color: colors.text }]}>
        {t('discussion.invitationBanner', { name: profileName(t, by) })}
      </Text>
      <Answer onAnswer={onAnswer} busy={busy} />
    </View>
  );
}

/** In place of the field, until the invitation is accepted. */
export function AcceptToWrite() {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View style={[styles.locked, { backgroundColor: colors.divider }]}>
      <Text style={[styles.lockedText, { color: colors.muted }]}>{t('discussion.acceptToWrite')}</Text>
    </View>
  );
}

/** A line between the messages: someone invited, or their answer. */
export function InvitationLine({ note }: { note: InvitationNote }) {
  const { t } = useTranslation();
  const colors = useColors();
  const text =
    note.kind === 'sent'
      ? t(note.pending ? 'discussion.invitationSentPending' : 'discussion.invitationSent', { name: note.name })
      : t(note.kind === 'accepted' ? 'discussion.invitationAccepted' : 'discussion.invitationRefused', { name: note.name });
  return (
    <View style={[styles.line, { backgroundColor: colors.divider }]}>
      <Text style={[styles.lineText, { color: note.kind === 'refused' ? colors.text : colors.muted }]}>{text}</Text>
    </View>
  );
}

const styles = StyleSheet.create({
  card: { borderWidth: 1, borderRadius: radius.card, padding: 14, gap: 10 },
  head: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  label: { fontFamily: fonts.semibold, fontSize: 13 },
  text: { fontFamily: fonts.regular, fontSize: 16, lineHeight: 22 },
  why: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
  body: { gap: 10 },
  read: { fontFamily: fonts.semibold, fontSize: 14 },
  pressed: { opacity: 0.55 },
  banner: {
    marginHorizontal: spacing.l,
    marginTop: spacing.s,
    borderWidth: 1,
    borderRadius: radius.card,
    padding: 12,
    gap: 10,
  },
  bannerText: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 21 },
  locked: { borderRadius: 14, padding: 14, alignItems: 'center' },
  lockedText: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20, textAlign: 'center' },
  line: { alignSelf: 'center', maxWidth: '90%', borderRadius: 12, paddingVertical: 6, paddingHorizontal: 12 },
  lineText: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18, textAlign: 'center' },
});
