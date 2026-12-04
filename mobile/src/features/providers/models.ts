import type { TFunction } from 'i18next';

import type { Schemas } from '@/api/client';
import { PROVIDERS, type ProviderId, useProviderModels, useServerStatus, useSettings } from '@/api/hooks';

export type Model = Schemas['ModelChoice'];
/** A model picked for one conversation. Without `model`, the provider's default one. */
export type ModelPick = { provider: ProviderId; model?: string };

/** The models Askarr describes itself, in the app's language. */
const OWN_DETAILS: Record<string, string> = {
  'claude-opus-5-5': 'models.capable',
  'claude-sonnet-5-5': 'models.balanced',
  'claude-haiku-5-5': 'models.fast',
};

/** "Claude Opus 5.5" reads "Opus 5.5" where there is little room. */
export function shortModelName(name: string): string {
  return name.replace(/^Claude\s+/, '');
}

/**
 * The line under a model's name, for the models Askarr describes. What a provider's
 * program says of its own models is not shown: it is in English, and written for
 * programming.
 */
export function modelDetail(t: TFunction, model: Model): string | undefined {
  const own = OWN_DETAILS[model.id];
  return own ? t(own) : undefined;
}

/** The model with this id or, without an id, the one the provider picks itself. */
export function findModel(models: Model[] | undefined, id: string | null | undefined): Model | undefined {
  if (!models) return undefined;
  return id ? models.find((model) => model.id === id) : models.find((model) => model.isDefault);
}

export type ProviderModels = {
  provider: ProviderId;
  connected: boolean;
  /** Id of the model of the conversations that do not name one. Empty: the program's own pick. */
  defaultModel: string;
  models: Model[] | undefined;
};

/**
 * What the app knows of each provider, and the one a new conversation uses when the
 * person picks nothing: the default one if it is connected, otherwise the first connected.
 */
export function useProviders(): { providers: ProviderModels[]; fallback: ProviderModels | undefined; ready: boolean } {
  const status = useServerStatus();
  const settings = useSettings();
  const states = status.data?.providers;
  const claude = useProviderModels('claude', states?.claude.connected === true);
  const openai = useProviderModels('openai', states?.openai.connected === true);
  const lists = { claude: claude.data?.items, openai: openai.data?.items };

  const providers = PROVIDERS.map((provider) => ({
    provider,
    connected: states?.[provider].connected === true,
    defaultModel: states?.[provider].defaultModel ?? '',
    models: lists[provider],
  }));
  const connected = providers.filter((provider) => provider.connected);
  const chosen = settings.data?.agent.defaultProvider;
  const fallback = connected.find((provider) => provider.provider === chosen) ?? connected[0];
  return { providers, fallback, ready: status.data !== undefined };
}

/** Name of the model a pick stands for, as known so far. */
export function pickName(provider: ProviderModels | undefined, model: string | undefined): string | undefined {
  if (!provider) return undefined;
  const id = model ?? provider.defaultModel;
  return findModel(provider.models, id)?.name ?? (id || undefined);
}
