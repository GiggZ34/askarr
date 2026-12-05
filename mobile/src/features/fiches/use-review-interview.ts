import { useCallback, useEffect, useRef, useState } from 'react';

import { ApiError, SERVER_UNREACHABLE, type Schemas } from '@/api/client';
import { useCancelTurn, useDeleteConversation, useStartReviewInterview } from '@/api/hooks';
import { streamTurn } from '@/api/turn-stream';
import { APP_VERSION, usePairedSession, useSession } from '@/session/session';

/** Questions the agent asks before it writes the review unasked. */
export const MAX_QUESTIONS = 3;

/** What the person said, or a question of the agent. */
export type Exchange = { key: string; from: 'person' | 'agent'; text: string };

/** The answer being written: a question, or the review itself. */
export type LiveAnswer = { text: string; draft: boolean };

/**
 * A review interview about one title: the person says what they thought, the agent asks
 * a few questions, then writes the review. The exchange lives on this screen only: the
 * server deletes it, and nothing is saved until the person saves the review.
 */
export function useReviewInterview(mediaType: Schemas['MediaType'], tmdbId: number) {
  const session = usePairedSession();
  const { ensureServer } = useSession();
  const start = useStartReviewInterview(mediaType, tmdbId);
  const cancelTurn = useCancelTurn();
  const remove = useDeleteConversation();
  const conversation = useRef<Schemas['Conversation'] | null>(null);
  const keys = useRef(0);
  const [answeredBy, setAnsweredBy] = useState<{ provider: string; model: string } | null>(null);
  const [exchanges, setExchanges] = useState<Exchange[]>([]);
  const [draft, setDraft] = useState<string | null>(null);
  const [live, setLive] = useState<LiveAnswer | null>(null);
  const [failure, setFailure] = useState<unknown>(null);

  /** Runs one turn: with what the person said, or without to ask for the review now. */
  const run = useCallback(
    async (text: string | null): Promise<boolean> => {
      setFailure(null);
      setLive({ text: '', draft: text === null });
      const key = `person-${keys.current++}`;
      if (text !== null) setExchanges((all) => [...all, { key, from: 'person', text }]);
      const turn = { started: false, done: false, draft: text === null, answer: '', failed: null as string | null };
      try {
        if (!conversation.current) {
          const created = await start.mutateAsync();
          conversation.current = created;
          setAnsweredBy({ provider: created.provider, model: created.model });
        }
        // The stream carries the token itself: same check as every other call.
        await ensureServer();
        await streamTurn({
          baseUrl: session.serverUrl,
          token: session.token,
          appVersion: APP_VERSION,
          conversationId: conversation.current.id,
          text,
          onEvent: (event) => {
            turn.started = true;
            switch (event.type) {
              case 'message.started':
                turn.draft = event.reviewDraft === true;
                setLive({ text: turn.answer, draft: turn.draft });
                break;
              case 'text.delta':
                turn.answer += event.text;
                setLive({ text: turn.answer, draft: turn.draft });
                break;
              case 'message.completed':
                turn.done = true;
                break;
              case 'message.failed':
                turn.failed = event.code;
                break;
              default:
                break;
            }
          },
        });
      } catch (error) {
        setLive(null);
        setFailure(error);
        if (turn.started) return true;
        // Refused before any answer: the message goes back to the field.
        setExchanges((all) => all.filter((exchange) => exchange.key !== key));
        return false;
      }
      setLive(null);
      const written = turn.answer.trim();
      if (turn.done && written !== '') {
        if (turn.draft) setDraft(written);
        else setExchanges((all) => [...all, { key: `agent-${keys.current++}`, from: 'agent', text: written }]);
      } else if (turn.failed !== null) {
        // Stopped by the person: nothing to report.
        if (turn.failed !== 'turn_cancelled') setFailure(new ApiError(0, turn.failed, turn.failed));
      } else {
        setFailure(new ApiError(0, SERVER_UNREACHABLE, 'the answer was cut'));
      }
      return true;
    },
    [ensureServer, session, start],
  );

  const stop = useCallback(() => {
    if (conversation.current) cancelTurn.mutate(conversation.current.id);
  }, [cancelTurn]);

  // Leaving the screen ends the interview: only a saved review is kept.
  const forget = useRef(remove.mutate);
  useEffect(() => {
    forget.current = remove.mutate;
  });
  useEffect(
    () => () => {
      if (conversation.current) forget.current(conversation.current.id);
    },
    [],
  );

  return {
    exchanges,
    draft,
    live,
    failure,
    answeredBy,
    /** Questions asked so far. */
    questions: exchanges.filter((exchange) => exchange.from === 'agent').length,
    say: (text: string) => run(text),
    askForReview: () => run(null),
    stop,
  };
}
