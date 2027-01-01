import { useFocusEffect, useRouter } from 'expo-router';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, FlatList, Keyboard, KeyboardAvoidingView, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import type { Schemas } from '@/api/client';
import { useAnswerInvitation, useConversation, useInvitations, useMe, usePeople } from '@/api/hooks';
import { Button, ButtonRow, Failure, Notice } from '@/components/ui';
import { type BlockShared, LiveBlock, MessageBlock, Refusal } from '@/features/discussion/blocks';
import { Composer } from '@/features/discussion/composer';
import { useCurrentConversation } from '@/features/discussion/current';
import { useStaysAtEnd } from '@/lib/stays-at-end';
import { DiscussionHeader, Participants } from '@/features/discussion/header';
import { AcceptToWrite, InvitationBanner, InvitationCard, InvitationLine } from '@/features/discussion/invitation-views';
import { type InvitationNote, inOrder, invitationNotes, myPendingInvitation } from '@/features/discussion/invitations';
import { mentioned, type Named } from '@/features/discussion/mentions';
import { ModelSheet } from '@/features/discussion/model-sheet';
import { useNextModel } from '@/features/discussion/next-model';
import { type LiveTurn, useTurn } from '@/features/discussion/use-turn';
import { profileName } from '@/features/profiles/name';
import { shortModelName, useProviders } from '@/features/providers/models';
import { AddSheet } from '@/features/titles/add-sheet';
import { useOpenTitle } from '@/features/titles/open-title';
import { useIsOwner } from '@/session/session';
import { fonts, spacing, useColors } from '@/theme';

type Proposal = Schemas['Proposal'];

/**
 * One block of the conversation: a message kept by the server, a line about an
 * invitation, or the answer being written.
 */
type Item =
  | { key: string; message: Schemas['Message'] }
  | { key: string; note: InvitationNote }
  | { key: 'live'; live: LiveTurn };

export default function DiscussionScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const { id, open } = useCurrentConversation();
  const conversation = useConversation(id);
  const { live, refusal, send, cancel, dismissRefusal } = useTurn();
  // Back on this screen, or on another conversation: what the server kept is read
  // again. Someone else may have written in it.
  const { refetch } = conversation;
  useFocusEffect(
    useCallback(() => {
      if (id !== null) void refetch();
    }, [id, refetch]),
  );
  const [text, setText] = useState('');
  const [adding, setAdding] = useState<Proposal | null>(null);
  const models = useProviders();
  const { providers, fallback, ready } = models;
  const owner = useIsOwner();
  const me = useMe();
  const household = usePeople();
  const [picking, setPicking] = useState(false);
  const list = useRef<FlatList<Item>>(null);
  // The scroll view's own end, from its real height: the list's is worked out from the
  // heights it guesses for its rows, and stops short when a message holds several cards.
  const end = useStaysAtEnd(() => list.current?.getScrollResponder()?.scrollToEnd({ animated: false }));
  // Another conversation opens on its last message, wherever the previous one was left.
  const { follow } = end;
  useEffect(follow, [id, follow]);

  const kept = (conversation.data?.messages ?? []).filter((message) => !live?.ids.includes(message.id));
  const last = kept[kept.length - 1];
  // An answer may be written without this phone listening, after a trip to the background.
  const answering = live !== null || last?.status === 'streaming';
  const started = id !== null || live !== null;
  const current = conversation.data;
  const { next, modelName, choose } = useNextModel(id, current, models);
  const myId = me.data?.profile.id;
  const notes = invitationNotes(current?.invitations ?? [], (person) => profileName(t, person));
  const items: Item[] = [
    ...inOrder(kept, notes).map((item): Item =>
      'message' in item ? { key: item.message.id, message: item.message } : { key: item.note.key, note: item.note },
    ),
    ...(live ? [{ key: 'live' as const, live }] : []),
  ];
  // Invited, not answered yet: this person reads, and answers before writing.
  const myInvitation = myPendingInvitation(current?.invitations, myId);
  const invitations = useInvitations();
  const answer = useAnswerInvitation();
  const answerTo = (conversationId: string, accept: boolean) =>
    answer.mutate(
      { conversationId, accept },
      { onSuccess: () => (accept ? open(conversationId) : conversationId === id ? open(null) : undefined) },
    );
  // Opened by someone else, who invited this person: they read it and write in it.
  const invited = current !== undefined && myId !== undefined && current.openedBy.id !== myId;
  const others: Named[] = (household.data?.items ?? []).map((person) => ({
    id: person.id,
    name: profileName(t, person),
  }));
  // Everyone whose name may follow an "@" in a message shown here.
  const everyone: Named[] = me.data ? [...others, { id: me.data.profile.id, name: profileName(t, me.data.profile) }] : others;
  const withPeople = current?.participants ?? [];
  const forPeople = withPeople.length + 1;

  const submit = async () => {
    const message = text.trim();
    if (message === '' || answering) return;
    setText('');
    Keyboard.dismiss();
    follow();
    // Only the person who opened the conversation invites.
    const mentions = invited ? [] : mentioned(message, others);
    // A message the server refused goes back in the field, to be sent again.
    if (!(await send(message, next ?? null, mentions))) setText(message);
  };
  const openPage = useOpenTitle();
  const shared: BlockShared = {
    people: everyone,
    forPeople,
    onOpen: (proposal) => openPage(proposal.title),
    // Nothing is added before the invitation is accepted.
    onAdd: myInvitation ? undefined : setAdding,
  };
  const toProvider = () => router.push('/models');
  // Someone invited writes with the provider the conversation was opened with.
  const providerMissing = ready && !fallback && !invited;

  return (
    <KeyboardAvoidingView
      // On Android too: the window no longer shrinks when the keyboard opens.
      behavior="padding"
      style={[styles.flex, { backgroundColor: colors.background, paddingTop: insets.top }]}
    >
      <DiscussionHeader started={started} onHistory={() => router.push('/history')} onNew={() => open(null)} />
      {started && current && (withPeople.length > 0 || current.invitations.some((one) => one.status === 'pending')) ? (
        <Participants conversation={current} invited={invited} />
      ) : null}
      {myInvitation && current ? (
        <InvitationBanner
          by={current.openedBy}
          busy={answer.isPending}
          onAnswer={(accept) => answerTo(current.id, accept)}
        />
      ) : null}

      {!started ? (
        <View style={styles.flex}>
          {(invitations.data ?? []).length > 0 ? (
            <View style={styles.invitations}>
              {(invitations.data ?? []).map((invitation) => (
                <InvitationCard
                  key={invitation.conversationId}
                  invitation={invitation}
                  busy={answer.isPending && answer.variables?.conversationId === invitation.conversationId}
                  onAnswer={(accept) => answerTo(invitation.conversationId, accept)}
                  onOpen={() => open(invitation.conversationId)}
                />
              ))}
            </View>
          ) : null}
          <View style={styles.question}>
            <Text accessibilityRole="header" style={[styles.questionText, { color: colors.text }]}>
              {t('discussion.question')}
            </Text>
          </View>
        </View>
      ) : conversation.isError && !live ? (
        <View style={styles.padded}>
          <Failure error={conversation.error} onRetry={() => void conversation.refetch()} />
        </View>
      ) : conversation.isPending && id !== null && !live ? (
        <ActivityIndicator color={colors.muted} style={styles.flex} />
      ) : (
        <FlatList
          ref={list}
          data={items}
          keyExtractor={(item) => item.key}
          renderItem={({ item }) =>
            'live' in item ? (
              <LiveBlock live={item.live} shared={shared} />
            ) : 'note' in item ? (
              <InvitationLine note={item.note} />
            ) : (
              <MessageBlock message={item.message} myId={myId} shared={shared} onFix={toProvider} />
            )
          }
          contentContainerStyle={styles.messages}
          keyboardShouldPersistTaps="handled"
          keyboardDismissMode="on-drag"
          {...end.handlers}
        />
      )}

      <View style={styles.footer}>
        {refusal ? <Refusal error={refusal} onFix={owner ? toProvider : undefined} onClose={dismissRefusal} /> : null}
        {answer.isError ? <Failure error={answer.error} onRetry={() => answer.reset()} /> : null}
        {myInvitation ? (
          <AcceptToWrite />
        ) : providerMissing ? (
          <View style={styles.notice}>
            <Notice tone="warning">{t(owner ? 'discussion.noProvider' : 'discussion.noProviderForMember')}</Notice>
            {owner ? (
              <ButtonRow>
                <Button title={t('discussion.connectProvider')} variant="secondary" onPress={toProvider} />
              </ButtonRow>
            ) : null}
          </View>
        ) : (
          <Composer
            value={text}
            onChange={setText}
            onSend={() => void submit()}
            onStop={cancel}
            answering={answering}
            placeholder={started ? t('discussion.refine') : t('discussion.placeholder')}
            model={modelName ? shortModelName(modelName) : undefined}
            onPickModel={started ? undefined : () => setPicking(true)}
            people={invited ? undefined : others}
          />
        )}
      </View>
      <AddSheet title={adding?.title ?? null} proposalId={adding?.id} onClose={() => setAdding(null)} />
      <ModelSheet
        visible={picking}
        providers={providers}
        selected={next}
        fallback={fallback}
        onPick={(chosen) => {
          choose(chosen);
          setPicking(false);
        }}
        onClose={() => setPicking(false)}
      />
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  question: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: spacing.xl },
  questionText: { fontFamily: fonts.title, fontSize: 28, lineHeight: 34, letterSpacing: -0.5, textAlign: 'center' },
  padded: { flex: 1, padding: spacing.l },
  invitations: { padding: spacing.l, gap: spacing.m },
  messages: { padding: spacing.l, gap: 18 },
  footer: { paddingHorizontal: spacing.l, paddingTop: spacing.s, paddingBottom: spacing.m, gap: spacing.m },
  notice: { gap: spacing.m },
});
