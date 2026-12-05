import type { TFunction } from 'i18next';

import type { Schemas } from '@/api/client';
import { PROVIDERS, type ProviderId, useMe, useProviderModels, useServerStatus, useSettings } from '@/api/hooks';
import { useIsOwner } from '@/session/session';

export type Model = Schemas['ModelChoice'];
/** A model picked for one conversation. Without `model`, the provider's default one. */
export type ModelPick = { provider: ProviderId; model?: string };

/** The models Askarr describes itself, in the app's language. */
const OWN_DETAILS: Record<string, string> = {
  'claude-opus-5-5': 'models.capable',
  'claude-sonnet-5-5': 'models.balanced',
  'claude-haiku-5-5': 'models.fast',
};

/** OpenRouter names its models "Google: Gemini 3 Flash". */
export function splitMaker(name: string): { maker?: string; name: string } {
  const at = name.indexOf(': ');
  return at > 0 ? { maker: name.slice(0, at), name: name.slice(at + 2) } : { name };
}

/** "Claude Opus 5.5" and "Anthropic: Claude Opus 5.5" read "Opus 5.5" where there is little room. */
export function shortModelName(name: string): string {
  return splitMaker(name).name.replace(/^Claude\s+/, '');
}

/** The models whose name or identifier holds every word typed, in the order given. */
export function searchModels(models: Model[], query: string): Model[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return models;
  return models.filter((model) => {
    const text = `${model.name} ${model.id}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

/** A price in dollars, with the decimal mark of the language: 0.3 reads "0,30", 15 reads "15". */
export function formatPrice(value: number, language: string): string {
  const digits = Number.isInteger(value) ? 0 : value < 0.1 ? 3 : 2;
  const fixed = value.toFixed(digits);
  const text = digits === 3 ? fixed.replace(/0$/, '') : fixed;
  return language.startsWith('fr') ? text.replace('.', ',') : text;
}

/** What a million tokens cost, read then written, for a model billed by use. */
export function priceText(t: TFunction, model: Model, language: string): string | undefined {
  const { inputPricePerMillion: input, outputPricePerMillion: output } = model;
  if (input == null || output == null) return undefined;
  if (input === 0 && output === 0) return t('models.free');
  return t('models.price', { input: formatPrice(input, language), output: formatPrice(output, language) });
}

/**
 * The line under a model's name: Askarr's own words for the models it describes, the
 * price for a model billed by use. What a provider's program says of its own models is
 * not shown: it is in English, and written for programming.
 */
export function modelDetail(t: TFunction, model: Model, language = 'fr'): string | undefined {
  const own = OWN_DETAILS[model.id];
  return own ? t(own) : priceText(t, model, language);
}

/** The model with this id or, without an id, the one the provider picks itself. */
export function findModel(models: Model[] | undefined, id: string | null | undefined): Model | undefined {
  if (!models) return undefined;
  return id ? models.find((model) => model.id === id) : models.find((model) => model.isDefault);
}

export type ProviderModels = {
  provider: ProviderId;
  connected: boolean;
  /**
   * Connected with the owner's subscription, which only its holder may use: shown to
   * the other profiles, never offered to them.
   */
  reserved: boolean;
  /** Id of the model of the conversations that do not name one. Empty: the program's own pick. */
  defaultModel: string;
  models: Model[] | undefined;
};

/**
 * What the app knows of each provider, and the one a new conversation uses when the
 * person picks nothing: the default one if they may use it, otherwise the first they may.
 */
export function useProviders(): { providers: ProviderModels[]; fallback: ProviderModels | undefined; ready: boolean } {
  const status = useServerStatus();
  const settings = useSettings();
  const owner = useIsOwner();
  const me = useMe();
  // A subscription is its holder's: the owner, under this profile or another of theirs.
  const holder = owner || me.data?.profile.ownersOwn === true;
  const states = status.data?.providers;
  const claude = useProviderModels('claude', states?.claude.connected === true);
  const openai = useProviderModels('openai', states?.openai.connected === true);
  // A server older than the app does not know OpenRouter: it is then simply not connected.
  const openrouter = useProviderModels('openrouter', states?.openrouter?.connected === true);
  const lists = { claude: claude.data?.items, openai: openai.data?.items, openrouter: openrouter.data?.items };

  const providers = PROVIDERS.map((provider) => ({
    provider,
    connected: states?.[provider]?.connected === true,
    reserved: !holder && states?.[provider]?.mode === 'subscription',
    defaultModel: states?.[provider]?.defaultModel ?? '',
    models: lists[provider],
  }));
  const connected = providers.filter((provider) => provider.connected && !provider.reserved);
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
