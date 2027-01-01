import { useLocalSearchParams, useRouter } from 'expo-router';
import { type ComponentRef, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ActivityIndicator,
  Keyboard,
  KeyboardAvoidingView,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TextInput,
  View,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError } from '@/api/client';
import { useRefreshServerStatus, useSaveFiche } from '@/api/hooks';
import { Icon } from '@/components/icons';
import { Button, ButtonRow, Failure, Notice } from '@/components/ui';
import { Composer } from '@/features/discussion/composer';
import { useStaysAtEnd } from '@/lib/stays-at-end';
import { AssistantText, UserBubble } from '@/features/discussion/messages';
import { takeOpening } from '@/features/fiches/interview-opening';
import { MAX_QUESTIONS, useReviewInterview } from '@/features/fiches/use-review-interview';
import { pickName, shortModelName, useProviders } from '@/features/providers/models';
import { errorText } from '@/i18n';
import { fonts, radius, spacing, useColors } from '@/theme';

const MAX_REVIEW_CHARS = 5000;

/**
 * The review of a title, written with the agent: the person says what they thought, the
 * agent asks up to five questions, then proposes a review to save, edit or adjust.
 */
export default function ReviewInterviewScreen() {
  const { t } = useTranslation();
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const router = useRouter();
  const params = useLocalSearchParams<{
    mediaType: string;
    tmdbId: string;
    name?: string;
    rating?: string;
    watchedAt?: string;
  }>();
  const mediaType = params.mediaType === 'tv' ? 'tv' : 'movie';
  const tmdbId = Number(params.tmdbId);
  const rating = params.rating ? Number(params.rating) : null;

  const interview = useReviewInterview(mediaType, tmdbId);
  const { exchanges, draft, live, failure, questions } = interview;
  const save = useSaveFiche(mediaType, tmdbId);
  const { providers } = useProviders();
  // The provider the app believed connected is not: the server says so when asked.
  const noProvider = failure instanceof ApiError && failure.code === 'setting_missing';
  const { mutate: readStatus } = useRefreshServerStatus();
  useEffect(() => {
    // Read again, so that the other screens stop offering an agent that cannot answer.
    if (noProvider) readStatus();
  }, [noProvider, readStatus]);
  const [message, setMessage] = useState('');
  /** The proposed review as the person changed it; null while they have not. */
  const [edited, setEdited] = useState<string | null>(null);
  // A review written again replaces what was being edited.
  const [shownDraft, setShownDraft] = useState(draft);
  if (shownDraft !== draft) {
    setShownDraft(draft);
    setEdited(null);
  }
  const page = useRef<ComponentRef<typeof ScrollView>>(null);
  const end = useStaysAtEnd(() => page.current?.scrollToEnd({ animated: false }));
  // The keyboard covers the bottom edge of the screen: its margin is not kept above it.
  const [keyboardUp, setKeyboardUp] = useState(false);
  useEffect(() => {
    const shown = Keyboard.addListener('keyboardWillShow', () => setKeyboardUp(true));
    const hidden = Keyboard.addListener('keyboardWillHide', () => setKeyboardUp(false));
    return () => {
      shown.remove();
      hidden.remove();
    };
  }, []);

  // What the review field already held opens the exchange.
  const opened = useRef(false);
  const { say } = interview;
  // Handed over by the page of the title, never read from the link.
  const [first] = useState(() => takeOpening(mediaType, tmdbId).trim());
  useEffect(() => {
    if (opened.current) return;
    opened.current = true;
    if (first !== '') void say(first);
  }, [first, say]);

  const answering = live !== null;
  const send = async () => {
    const text = message.trim();
    if (text === '' || answering) return;
    setMessage('');
    end.follow();
    // Refused before any answer: the message goes back to the field.
    if (!(await interview.say(text))) setMessage(text);
  };
  const review = (edited ?? draft ?? '').trim();
  const saveReview = () =>
    save.mutate(
      { rating, review: review === '' ? null : review, watchedAt: params.watchedAt || null },
      { onSuccess: () => router.back() },
    );

  const answeredBy = interview.answeredBy;
  const modelName = answeredBy
    ? pickName(
        providers.find((provider) => provider.provider === answeredBy.provider),
        answeredBy.model,
      )
    : undefined;
  const empty = exchanges.length === 0 && !answering && draft === null;

  return (
    <KeyboardAvoidingView
      // On Android too: the window no longer shrinks when the keyboard opens.
      behavior="padding"
      style={[styles.flex, { backgroundColor: colors.background, paddingTop: insets.top }]}
    >
      <View style={styles.bar}>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('common.close')}
          onPress={() => router.back()}
          style={({ pressed }) => [styles.barButton, pressed && styles.pressed]}
        >
          <Icon name="cross" color={colors.accentText} size={22} strokeWidth={2.2} />
        </Pressable>
        <Text accessibilityRole="header" style={[styles.barTitle, { color: colors.text }]}>
          {t('interview.title')}
        </Text>
        <View style={styles.barButton} />
      </View>

      <ScrollView
        ref={page}
        style={styles.flex}
        contentContainerStyle={styles.content}
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        {...end.handlers}
      >
        <View style={[styles.about, { borderBottomColor: colors.divider }]}>
          <Text numberOfLines={2} style={[styles.name, { color: colors.text }]}>
            {params.name ?? ''}
          </Text>
          <Text style={[styles.rated, { color: colors.muted }]}>
            {rating === null
              ? t('fiche.unrated')
              : t('interview.rated', { rating, name: t(`fiche.scale.n${rating}.name`) })}
          </Text>
        </View>

        {empty ? <Text style={[styles.hint, { color: colors.muted }]}>{t('interview.start')}</Text> : null}

        {exchanges.map((exchange) =>
          exchange.from === 'person' ? (
            <UserBubble key={exchange.key} text={exchange.text} />
          ) : (
            <AssistantText key={exchange.key} text={exchange.text} />
          ),
        )}

        {live && !live.draft ? (
          live.text === '' ? (
            <ActivityIndicator color={colors.muted} style={styles.waiting} />
          ) : (
            <AssistantText text={live.text} />
          )
        ) : null}

        {questions > 0 && draft === null && !answering ? (
          <View style={styles.progress}>
            <Text style={[styles.count, { color: colors.muted }]}>
              {t('interview.question', { n: questions, total: MAX_QUESTIONS })}
            </Text>
            <Pressable
              accessibilityRole="button"
              onPress={() => void interview.askForReview()}
              style={({ pressed }) => [styles.skip, pressed && styles.pressed]}
            >
              <Text style={[styles.skipText, { color: colors.accentText }]}>{t('interview.skip')}</Text>
            </Pressable>
          </View>
        ) : null}

        {live?.draft ? (
          <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
            <Text style={[styles.label, { color: colors.muted }]}>{t('interview.proposed')}</Text>
            {live.text === '' ? (
              <ActivityIndicator color={colors.muted} style={styles.waiting} />
            ) : (
              <Text style={[styles.review, { color: colors.text }]}>{live.text}</Text>
            )}
          </View>
        ) : draft !== null ? (
          <>
            <AssistantText text={t('interview.intro')} />
            <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>
              <Text nativeID="proposed-label" style={[styles.label, { color: colors.muted }]}>
                {t('interview.proposed')}
              </Text>
              {edited === null ? (
                <Text style={[styles.review, { color: colors.text }]}>{draft}</Text>
              ) : (
                <TextInput
                  accessibilityLabelledBy="proposed-label"
                  accessibilityLabel={t('interview.proposed')}
                  value={edited}
                  onChangeText={setEdited}
                  multiline
                  autoFocus
                  maxLength={MAX_REVIEW_CHARS}
                  style={[
                    styles.review,
                    styles.editing,
                    { color: colors.text, backgroundColor: colors.field, borderColor: colors.border },
                  ]}
                />
              )}
              {save.isError ? <Failure error={save.error} onRetry={saveReview} /> : null}
              <ButtonRow>
                <Button
                  title={t('interview.save')}
                  onPress={saveReview}
                  loading={save.isPending}
                  disabled={review === ''}
                />
              </ButtonRow>
              {edited === null ? (
                <ButtonRow>
                  <Button title={t('interview.edit')} variant="secondary" onPress={() => setEdited(draft)} />
                </ButtonRow>
              ) : null}
            </View>
          </>
        ) : null}
      </ScrollView>

      <View style={[styles.footer, { paddingBottom: (keyboardUp ? 0 : insets.bottom) + spacing.m }]}>
        {failure ? (
          <Notice tone="error">{noProvider ? t('discussion.noProvider') : errorText(t, failure)}</Notice>
        ) : null}
        <Composer
          value={message}
          onChange={setMessage}
          onSend={() => void send()}
          onStop={interview.stop}
          answering={answering}
          placeholder={t(draft !== null ? 'interview.adjust' : empty ? 'interview.first' : 'interview.answer')}
          model={modelName ? shortModelName(modelName) : undefined}
        />
      </View>
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  bar: { flexDirection: 'row', alignItems: 'center', height: 44, paddingHorizontal: spacing.l },
  barButton: { width: 44, height: 44, justifyContent: 'center' },
  barTitle: { flex: 1, textAlign: 'center', fontFamily: fonts.semibold, fontSize: 17 },
  content: { paddingHorizontal: spacing.l, paddingTop: spacing.m, paddingBottom: spacing.l, gap: spacing.l },
  about: { gap: 2, paddingBottom: 14, borderBottomWidth: 1 },
  name: { fontFamily: fonts.semibold, fontSize: 16, lineHeight: 22 },
  rated: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  hint: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 22 },
  waiting: { alignSelf: 'flex-start' },
  progress: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' },
  count: { fontFamily: fonts.regular, fontSize: 14 },
  skip: { minHeight: 44, justifyContent: 'center' },
  skipText: { fontFamily: fonts.semibold, fontSize: 14 },
  card: { borderWidth: 1, borderRadius: radius.card, padding: spacing.l, gap: 14 },
  label: { fontFamily: fonts.semibold, fontSize: 13 },
  review: { fontFamily: fonts.regular, fontSize: 16, lineHeight: 23 },
  editing: {
    minHeight: 132,
    borderWidth: 1,
    borderRadius: radius.control,
    paddingVertical: 10,
    paddingHorizontal: spacing.m,
    textAlignVertical: 'top',
  },
  footer: { paddingHorizontal: spacing.l, paddingTop: spacing.s, gap: spacing.s },
  pressed: { opacity: 0.55 },
});
