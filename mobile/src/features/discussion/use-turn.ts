import { useQueryClient } from '@tanstack/react-query';
import { useCallback, useState } from 'react';

import type { Schemas } from '@/api/client';
import { conversationKeys, useCancelTurn, useCreateConversation } from '@/api/hooks';
import { streamTurn } from '@/api/turn-stream';
import { APP_VERSION, usePairedSession, useSession } from '@/session/session';

import { useCurrentConversation } from './current';

export type ToolActivity = { callId: string; name: string; done: boolean; ok: boolean };

/** The answer being written, as the stream describes it so far. */
export type LiveTurn = {
  /** The message of the person, shown at once. */
  userText: string;
  /** Ids of the two messages of the turn once the server has them: not to show them twice. */
  ids: string[];
  text: string;
  tools: ToolActivity[];
  proposals: Schemas['Proposal'][];
};

/**
 * Sends messages in the current conversation, creating it at the first one with the
 * provider and the model chosen then, and follows
 * the answer while it is written. Once the stream ends, the conversation is read again
 * from the server: what is shown afterwards is what the server kept.
 */
export function useTurn() {
  const session = usePairedSession();
  const { ensureServer } = useSession();
  const queryClient = useQueryClient();
  const { id, open } = useCurrentConversation();
  const create = useCreateConversation();
  const cancelTurn = useCancelTurn();
  const [live, setLive] = useState<LiveTurn | null>(null);
  /** Why the server refused the last message before answering. */
  const [refusal, setRefusal] = useState<unknown>(null);

  const send = useCallback(
    async (
      text: string,
      choice: Schemas['NewConversation'] | null = null,
      /** The profiles the message invites to the conversation. */
      mentions: string[] = [],
    ): Promise<boolean> => {
      setRefusal(null);
      setLive({ userText: text, ids: [], text: '', tools: [], proposals: [] });
      let conversationId = id;
      // Whether the server took the message: after that, a failure is not a refusal.
      let started = false;
      try {
        if (!conversationId) {
          conversationId = (await create.mutateAsync(choice)).id;
          open(conversationId);
        }
        // The stream carries the token itself: same check as every other call.
        await ensureServer();
        await streamTurn({
          baseUrl: session.serverUrl,
          token: session.token,
          appVersion: APP_VERSION,
          conversationId,
          text,
          mentions,
          onEvent: (event) => {
            started = true;
            setLive((turn) => {
              if (!turn) return turn;
              switch (event.type) {
                case 'message.started':
                  return {
                    ...turn,
                    ids: [event.userMessageId, event.assistantMessageId].filter((id) => id !== null),
                  };
                case 'text.delta':
                  return { ...turn, text: turn.text + event.text };
                case 'tool.started':
                  return {
                    ...turn,
                    tools: [...turn.tools, { callId: event.callId, name: event.name, done: false, ok: true }],
                  };
                case 'tool.finished':
                  return {
                    ...turn,
                    tools: turn.tools.map((tool) =>
                      tool.callId === event.callId ? { ...tool, done: true, ok: event.ok } : tool,
                    ),
                  };
                case 'proposals':
                  return { ...turn, proposals: event.items };
                default:
                  return turn;
              }
            });
          },
        });
      } catch (error) {
        if (started) {
          // Cut on the way: the server goes on, and the conversation says where it is.
          await queryClient.invalidateQueries({ queryKey: conversationKeys.all });
          setLive(null);
          return true;
        }
        setLive(null);
        setRefusal(error);
        return false;
      }
      // The server's version replaces the live one, without a blank in between.
      await queryClient.invalidateQueries({ queryKey: conversationKeys.all });
      void queryClient.invalidateQueries({ queryKey: ['status'] });
      setLive(null);
      return true;
    },
    [create, ensureServer, id, open, queryClient, session],
  );

  const cancel = useCallback(() => {
    if (id) cancelTurn.mutate(id);
  }, [cancelTurn, id]);

  return { live, refusal, send, cancel, dismissRefusal: () => setRefusal(null) };
}
