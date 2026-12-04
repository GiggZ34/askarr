import type { TFunction } from 'i18next';

import { findModel, type Model, modelDetail, pickName, type ProviderModels, shortModelName } from './models';

const t = ((key: string) => key) as unknown as TFunction;

const opus: Model = { id: 'claude-opus-5-5', name: 'Claude Opus 5.5', description: 'The most capable', isDefault: true };
const haiku: Model = { id: 'claude-haiku-5-5', name: 'Claude Haiku 5.5', description: 'Fast', isDefault: false };
const sol: Model = { id: 'gpt-6.2-sol', name: 'GPT-6.2-Sol', description: 'Fast, for every day', isDefault: true };

describe('shortModelName', () => {
  it('drops the name of Claude and leaves the others whole', () => {
    expect(shortModelName('Claude Opus 5.5')).toBe('Opus 5.5');
    expect(shortModelName('GPT-6.2-Sol')).toBe('GPT-6.2-Sol');
  });
});

describe('findModel', () => {
  it('finds a model by its id', () => {
    expect(findModel([opus, haiku], 'claude-haiku-5-5')).toBe(haiku);
  });

  it("takes the provider's own pick when no id is given", () => {
    expect(findModel([haiku, opus], '')).toBe(opus);
    expect(findModel([haiku, opus], undefined)).toBe(opus);
  });

  it('finds nothing in a list not read yet, or for an unknown id', () => {
    expect(findModel(undefined, 'claude-opus-5-5')).toBeUndefined();
    expect(findModel([opus], 'gone')).toBeUndefined();
  });
});

describe('modelDetail', () => {
  it("says Claude's models in the app's words and OpenAI's as its program wrote them", () => {
    expect(modelDetail(t, opus)).toBe('models.capable');
    expect(modelDetail(t, sol)).toBe('Fast, for every day');
    expect(modelDetail(t, { ...sol, description: null })).toBeUndefined();
  });
});

describe('pickName', () => {
  const openai: ProviderModels = { provider: 'openai', connected: true, defaultModel: '', models: [sol] };

  it('names the default model of the provider when none is picked', () => {
    expect(pickName(openai, undefined)).toBe('GPT-6.2-Sol');
  });

  it('falls back on the id while the list is not read', () => {
    expect(pickName({ ...openai, models: undefined }, 'gpt-6-luna')).toBe('gpt-6-luna');
    expect(pickName({ ...openai, models: undefined }, undefined)).toBeUndefined();
    expect(pickName(undefined, 'gpt-6-luna')).toBeUndefined();
  });
});
