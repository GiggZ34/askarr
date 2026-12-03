import { fetch as streamingFetch } from 'expo/fetch';

import { createEventParser } from '@/lib/sse';

import { ApiError, SERVER_UNREACHABLE, type Schemas, toApiError } from './client';

/** What the server sends while it answers a message (docs/conception/05-api.md, "Flux d'un tour"). */
export type TurnEvent =
  | { type: 'message.started'; userMessageId: string; assistantMessageId: string }
  | { type: 'text.delta'; text: string }
  | { type: 'tool.started'; callId: string; name: string }
  | { type: 'tool.finished'; callId: string; ok: boolean; summary: string | null }
  | { type: 'proposals'; items: Schemas['Proposal'][] }
  | { type: 'message.completed' }
  | { type: 'message.failed'; code: string; retryable: boolean };

const KNOWN: ReadonlySet<string> = new Set([
  'message.started',
  'text.delta',
  'tool.started',
  'tool.finished',
  'proposals',
  'message.completed',
  'message.failed',
]);

/**
 * Sends a message and reads the answer as it is written. Resolves when the stream ends,
 * which is not always the end of the turn: the server goes on if the connection drops,
 * and the conversation is then read again to get the result.
 *
 * Throws an `ApiError` when the server refuses the message before any answer.
 */
export async function streamTurn(options: {
  baseUrl: string;
  token: string;
  appVersion: string;
  conversationId: string;
  text: string;
  onEvent: (event: TurnEvent) => void;
}): Promise<void> {
  let response: Awaited<ReturnType<typeof streamingFetch>>;
  try {
    response = await streamingFetch(`${options.baseUrl}/api/v1/conversations/${options.conversationId}/messages`, {
      method: 'POST',
      headers: {
        Accept: 'text/event-stream',
        Authorization: `Bearer ${options.token}`,
        'Content-Type': 'application/json',
        'X-Askarr-App-Version': options.appVersion,
      },
      body: JSON.stringify({ text: options.text }),
    });
  } catch (cause) {
    throw new ApiError(0, SERVER_UNREACHABLE, cause instanceof Error ? cause.message : String(cause));
  }
  if (!response.ok) {
    throw toApiError(response.status, await response.json().catch(() => null));
  }

  const feed = createEventParser((name, data) => {
    // An event added by a later server is skipped by this app.
    if (KNOWN.has(name)) options.onEvent({ ...(data as object), type: name } as TurnEvent);
  });
  const reader = response.body?.getReader();
  if (!reader) return;
  const decoder = new TextDecoder();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return;
    feed(decoder.decode(value, { stream: true }));
  }
}
