import { useRouter } from 'expo-router';
import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ActivityIndicator,
  FlatList,
  Keyboard,
  KeyboardAvoidingView,
  Pressable,
  StyleSheet,
  Text,
  View,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError, type Schemas } from '@/api/client';
import { isProvider, useConversation } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Failure, Notice, Title } from '@/components/ui';
import { Composer } from '@/features/discussion/composer';
import { useCurrentConversation } from '@/features/discussion/current';
import { Activity, AssistantText, UserBubble } from '@/features/discussion/messages';
import { ModelSheet } from '@/features/discussion/model-sheet';
import { ProposalCard } from '@/features/discussion/proposal-card';
import { type LiveTurn, useTurn } from '@/features/discussion/use-turn';
import { type ModelPick, pickName, shortModelName, useProviders } from '@/features/providers/models';
import { AddSheet } from '@/features/titles/add-sheet';
import { errorCodeText, errorText } from '@/i18n';
import { useIsOwner } from '@/session/session';
import { fonts, spacing, useColors } from '@/theme';

type Message = Schemas['Message'];
type Proposal = Schemas['Proposal'];

/** One block of the conversation: a message kept by the server, or the answer being written. */
type Item = { key: string; message: Message } | { key: 'live'; live: LiveTurn };

export default function DiscussionScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const { id, open } = useCurrentConversation();
  const conversation = useConversation(id);
  const { live, refusal, send, cancel, dismissRefusal } = useTurn();
  const [text, setText] = useState('');
  const [adding, setAdding] = useState<Proposal | null>(null);
  const { providers, fallback, ready } = useProviders();
  const owner = useIsOwner();
  /** The model picked for the conversation about to start. None: the default one. */
  const [pick, setPick] = useState<ModelPick | null>(null);
  const [picking, setPicking] = useState(false);
  const list = useRef<FlatList<Item>>(null);

  const kept = (conversation.data?.messages ?? []).filter((message) => !live?.ids.includes(message.id));
  const last = kept[kept.length - 1];
  // An answer may be written without this phone listening, after a trip to the background.
  const answering = live !== null || last?.status === 'streaming';
  const started = id !== null || live !== null;
  // A new conversation starts again from the default model.
  useEffect(() => {
    if (id === null) setPick(null);
  }, [id]);
  // What will answer: the model of the conversation once it exists, the choice before.
  const next: ModelPick | undefined = pick ?? (fallback ? { provider: fallback.provider } : undefined);
  const current = conversation.data;
  const answers: ModelPick | undefined =
    id === null
      ? next
      : current && isProvider(current.provider)
        ? { provider: current.provider, model: current.model || undefined }
        : undefined;
  const modelName = pickName(
    providers.find((provider) => provider.provider === answers?.provider),
    answers?.model,
  );
  const items: Item[] = [
    ...kept.map((message) => ({ key: message.id, message })),
    ...(live ? [{ key: 'live' as const, live }] : []),
  ];

  const submit = async () => {
    const message = text.trim();
    if (message === '' || answering) return;
    setText('');
    Keyboard.dismiss();
    // A message the server refused goes back in the field, to be sent again.
    if (!(await send(message, next ?? null))) setText(message);
  };
  const openTitle = (proposal: Proposal) =>
    router.push({
      pathname: '/title/[mediaType]/[tmdbId]',
      params: { mediaType: proposal.title.mediaType, tmdbId: String(proposal.title.tmdbId) },
    });
  const toProvider = () => router.push('/models');
  const providerMissing = ready && !fallback;

  return (
    <KeyboardAvoidingView
      // On Android too: the window no longer shrinks when the keyboard opens.
      behavior="padding"
      style={[styles.flex, { backgroundColor: colors.background, paddingTop: insets.top }]}
    >
      {started ? (
        <View style={styles.bar}>
          <HeaderButton icon="list" label={t('discussion.history')} onPress={() => router.push('/history')} />
          <Text accessibilityRole="header" style={[styles.barTitle, { color: colors.text }]}>
            {t('discussion.title')}
          </Text>
          <HeaderButton icon="add" label={t('discussion.newConversation')} onPress={() => open(null)} end />
        </View>
      ) : (
        <View style={styles.home}>
          <View style={styles.flex}>
            <Title size={34}>{t('discussion.title')}</Title>
          </View>
          <Pressable
            accessibilityRole="button"
            onPress={() => router.push('/history')}
            style={({ pressed }) => [styles.historyLink, pressed && styles.pressed]}
          >
            <Icon name="list" color={colors.accentText} strokeWidth={2.2} />
            <Text style={[styles.historyText, { color: colors.accentText }]}>{t('discussion.history')}</Text>
          </Pressable>
        </View>
      )}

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
              <LiveBlock live={item.live} onOpen={openTitle} onAdd={setAdding} />
            ) : (
              <MessageBlock message={item.message} onOpen={openTitle} onAdd={setAdding} onFix={toProvider} />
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
          setPick(chosen);
          setPicking(false);
        }}
        onClose={() => setPicking(false)}
      />
    </KeyboardAvoidingView>
  );
}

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

function Proposals({
  proposals,
  onOpen,
  onAdd,
}: {
  proposals: Proposal[];
  onOpen: (proposal: Proposal) => void;
  onAdd: (proposal: Proposal) => void;
}) {
  if (proposals.length === 0) return null;
  return (
    <View style={styles.cards}>
      {proposals.map((proposal) => (
        <ProposalCard
          key={proposal.id}
          proposal={proposal}
          onOpen={() => onOpen(proposal)}
          onAdd={() => onAdd(proposal)}
        />
      ))}
    </View>
  );
}

/** The answer while it is written: what the person asked, what the agent is doing and saying. */
function LiveBlock({
  live,
  onOpen,
  onAdd,
}: {
  live: LiveTurn;
  onOpen: (proposal: Proposal) => void;
  onAdd: (proposal: Proposal) => void;
}) {
  return (
    <View style={styles.block}>
      <UserBubble text={live.userText} />
      <Activity tools={live.tools} />
      <Proposals proposals={live.proposals} onOpen={onOpen} onAdd={onAdd} />
      {live.text === '' ? null : <AssistantText text={live.text} />}
    </View>
  );
}

function MessageBlock({
  message,
  onOpen,
  onAdd,
  onFix,
}: {
  message: Message;
  onOpen: (proposal: Proposal) => void;
  onAdd: (proposal: Proposal) => void;
  onFix: () => void;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  if (message.role === 'user') return <UserBubble text={message.text} />;
  return (
    <View style={styles.block}>
      <Proposals proposals={message.proposals} onOpen={onOpen} onAdd={onAdd} />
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
function Refusal({ error, onFix, onClose }: { error: unknown; onFix?: () => void; onClose: () => void }) {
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
  flex: { flex: 1 },
  bar: { flexDirection: 'row', alignItems: 'center', height: 44, paddingHorizontal: spacing.l, marginTop: spacing.s },
  barTitle: { flex: 1, textAlign: 'center', fontFamily: fonts.titleSemibold, fontSize: 17 },
  barButton: { width: 44, height: 44, justifyContent: 'center' },
  barButtonEnd: { alignItems: 'flex-end' },
  home: { flexDirection: 'row', alignItems: 'center', gap: spacing.s, paddingHorizontal: spacing.l, paddingTop: spacing.xl },
  historyLink: { flexDirection: 'row', alignItems: 'center', gap: 6, minHeight: 44 },
  historyText: { fontFamily: fonts.semibold, fontSize: 15 },
  question: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: spacing.xl },
  questionText: { fontFamily: fonts.title, fontSize: 28, lineHeight: 34, letterSpacing: -0.5, textAlign: 'center' },
  padded: { flex: 1, padding: spacing.l },
  messages: { padding: spacing.l, gap: 18 },
  block: { gap: 18 },
  cards: { gap: spacing.m },
  pending: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  pendingText: { fontFamily: fonts.regular, fontSize: 14 },
  footer: { paddingHorizontal: spacing.l, paddingTop: spacing.s, paddingBottom: spacing.m, gap: spacing.m },
  notice: { gap: spacing.m },
  pressed: { opacity: 0.55 },
});
