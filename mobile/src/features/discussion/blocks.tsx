import { useTranslation } from 'react-i18next';
import { ActivityIndicator, StyleSheet, Text, View } from 'react-native';

import { ApiError, type Schemas } from '@/api/client';
import { Button, ButtonRow, Notice } from '@/components/ui';
import { profileName } from '@/features/profiles/name';
import { errorCodeText, errorText } from '@/i18n';
import { fonts, spacing, useColors } from '@/theme';

import type { Named } from './mentions';
import { Activity, AssistantText, OtherBubble, UserBubble } from './messages';
import { ProposalCard } from './proposal-card';
import type { LiveTurn } from './use-turn';

type Message = Schemas['Message'];
type Proposal = Schemas['Proposal'];

/** What every block of the conversation is shown with. */
export type BlockShared = {
  /** Everyone whose name may follow an "@" in a message. */
  people: Named[];
  forPeople: number;
  onOpen: (proposal: Proposal) => void;
  /** Absent: the proposals are read, not added. */
  onAdd?: (proposal: Proposal) => void;
};

function Proposals({ proposals, shared }: { proposals: Proposal[]; shared: BlockShared }) {
  if (proposals.length === 0) return null;
  return (
    <View style={styles.cards}>
      {proposals.map((proposal) => (
        <ProposalCard
          key={proposal.id}
          proposal={proposal}
          forPeople={shared.forPeople}
          onOpen={() => shared.onOpen(proposal)}
          onAdd={shared.onAdd ? () => shared.onAdd?.(proposal) : undefined}
        />
      ))}
    </View>
  );
}

/** The answer while it is written: what the person asked, what the agent is doing and saying. */
export function LiveBlock({ live, shared }: { live: LiveTurn; shared: BlockShared }) {
  return (
    <View style={styles.block}>
      <UserBubble text={live.userText} people={shared.people} />
      <Activity tools={live.tools} />
      <Proposals proposals={live.proposals} shared={shared} />
      {live.text === '' ? null : <AssistantText text={live.text} />}
    </View>
  );
}

export function MessageBlock({
  message,
  myId,
  shared,
  onFix,
}: {
  message: Message;
  /** The profile of this phone: what someone else wrote is shown apart. */
  myId: string | undefined;
  shared: BlockShared;
  onFix: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  if (message.role === 'user') {
    const author = message.author;
    return author && myId !== undefined && author.id !== myId ? (
      <OtherBubble name={profileName(t, author)} text={message.text} people={shared.people} />
    ) : (
      <UserBubble text={message.text} people={shared.people} />
    );
  }
  return (
    <View style={styles.block}>
      <Proposals proposals={message.proposals} shared={shared} />
      {message.text === '' ? null : <AssistantText text={message.text} />}
      {message.status === 'streaming' ? (
        <View style={styles.pending}>
          <ActivityIndicator size="small" color={colors.accentText} />
          <Text style={[styles.pendingText, { color: colors.muted }]}>{t('discussion.answering')}</Text>
        </View>
      ) : null}
      {message.status === 'cancelled' ? (
        <Text style={[styles.pendingText, { color: colors.muted }]}>{t('discussion.cancelled')}</Text>
      ) : null}
      {message.status === 'error' ? (
        <View style={styles.notice}>
          <Notice tone="error">{errorCodeText(t, message.errorCode ?? 'unknown_failure')}</Notice>
          {message.errorCode === 'provider_not_connected' ? (
            <ButtonRow>
              <Button title={t('discussion.connectProvider')} variant="secondary" onPress={onFix} />
            </ButtonRow>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}

/** Why the server did not take the message. A missing provider comes with the way to connect it. */
export function Refusal({ error, onFix, onClose }: { error: unknown; onFix?: () => void; onClose: () => void }) {
  const { t } = useTranslation();
  const missing = error instanceof ApiError && error.code === 'setting_missing';
  return (
    <View style={styles.notice}>
      <Notice tone="error">{missing ? t('discussion.noProvider') : errorText(t, error)}</Notice>
      <ButtonRow>
        {missing && onFix ? (
          <Button title={t('discussion.connectProvider')} variant="secondary" onPress={onFix} />
        ) : null}
        <Button title={t('common.close')} variant="ghost" onPress={onClose} />
      </ButtonRow>
    </View>
  );
}

const styles = StyleSheet.create({
  block: { gap: 18 },
  cards: { gap: spacing.m },
  pending: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  pendingText: { fontFamily: fonts.regular, fontSize: 14 },
  notice: { gap: spacing.m },
});
