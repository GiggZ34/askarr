import { useFocusEffect, useRouter } from 'expo-router';
import { useCallback, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ActivityIndicator, FlatList, Keyboard, KeyboardAvoidingView, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import type { Schemas } from '@/api/client';
import { useConversation, useMe, usePeople } from '@/api/hooks';
import { Button, ButtonRow, Failure, Notice } from '@/components/ui';
import { type BlockShared, LiveBlock, MessageBlock, Refusal } from '@/features/discussion/blocks';
import { Composer } from '@/features/discussion/composer';
import { useCurrentConversation } from '@/features/discussion/current';
import { DiscussionHeader, Participants } from '@/features/discussion/header';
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

/** One block of the conversation: a message kept by the server, or the answer being written. */
type Item = { key: string; message: Schemas['Message'] } | { key: 'live'; live: LiveTurn };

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

  const kept = (conversation.data?.messages ?? []).filter((message) => !live?.ids.includes(message.id));
  const last = kept[kept.length - 1];
  // An answer may be written without this phone listening, after a trip to the background.
  const answering = live !== null || last?.status === 'streaming';
  const started = id !== null || live !== null;
  const current = conversation.data;
  const { next, modelName, choose } = useNextModel(id, current, models);
  const items: Item[] = [
    ...kept.map((message) => ({ key: message.id, message })),
    ...(live ? [{ key: 'live' as const, live }] : []),
  ];
  const myId = me.data?.profile.id;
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
    onAdd: setAdding,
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
      {started && current && withPeople.length > 0 ? <Participants conversation={current} invited={invited} /> : null}

      {!started ? (
        <View style={styles.question}>
          <Text accessibilityRole="header" style={[styles.questionText, { color: colors.text }]}>
            {t('discussion.question')}
          </Text>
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
            ) : (
              <MessageBlock message={item.message} myId={myId} shared={shared} onFix={toProvider} />
            )
          }
          contentContainerStyle={styles.messages}
          keyboardShouldPersistTaps="handled"
          keyboardDismissMode="on-drag"
          onContentSizeChange={() => list.current?.scrollToEnd({ animated: true })}
        />
      )}

      <View style={styles.footer}>
        {refusal ? <Refusal error={refusal} onFix={owner ? toProvider : undefined} onClose={dismissRefusal} /> : null}
        {providerMissing ? (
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
  messages: { padding: spacing.l, gap: 18 },
  footer: { paddingHorizontal: spacing.l, paddingTop: spacing.s, paddingBottom: spacing.m, gap: spacing.m },
  notice: { gap: spacing.m },
});
