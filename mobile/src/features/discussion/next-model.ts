import { useState } from 'react';

import type { Schemas } from '@/api/client';
import { isProvider } from '@/api/hooks';
import { type ModelPick, pickName, type ProviderModels } from '@/features/providers/models';

/**
 * The model of the conversation shown: the one it was opened with once it exists, the
 * person's choice before. A new conversation starts again from the default model.
 */
export function useNextModel(
  id: string | null,
  conversation: Schemas['ConversationDetail'] | undefined,
  { providers, fallback }: { providers: ProviderModels[]; fallback: ProviderModels | undefined },
) {
  /** The model picked for the conversation about to start. None: the default one. */
  const [pick, setPick] = useState<ModelPick | null>(null);
  // Back on a new conversation: the choice made for the one before is dropped before
  // anything is shown, rather than in an effect after.
  const [shownId, setShownId] = useState(id);
  if (shownId !== id) {
    setShownId(id);
    if (id === null) setPick(null);
  }
  // What will answer: the model of the conversation once it exists, the choice before.
  const next: ModelPick | undefined = pick ?? (fallback ? { provider: fallback.provider } : undefined);
  const answers: ModelPick | undefined =
    id === null
      ? next
      : conversation && isProvider(conversation.provider)
        ? { provider: conversation.provider, model: conversation.model || undefined }
        : undefined;
  const modelName = pickName(
    providers.find((provider) => provider.provider === answers?.provider),
    answers?.model,
  );
  return { next, modelName, choose: setPick };
}
