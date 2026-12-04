import type { TFunction } from 'i18next';

import {
  findModel,
  formatPrice,
  type Model,
  modelDetail,
  pickName,
  priceText,
  type ProviderModels,
  searchModels,
  shortModelName,
  splitMaker,
} from './models';

const t = ((key: string) => key) as unknown as TFunction;

const opus: Model = { id: 'claude-opus-5-5', name: 'Claude Opus 5.5', description: 'The most capable', isDefault: true };
const haiku: Model = { id: 'claude-haiku-5-5', name: 'Claude Haiku 5.5', description: 'Fast', isDefault: false };
const sol: Model = { id: 'gpt-6.2-sol', name: 'GPT-6.2-Sol', description: 'Fast, for every day', isDefault: true };

const gemini: Model = {
  id: 'google/gemini-3-flash',
  name: 'Google: Gemini 3 Flash',
  isDefault: false,
  inputPricePerMillion: 0.3,
  outputPricePerMillion: 2.5,
};
const free: Model = {
  id: 'deepseek/deepseek-v4:free',
  name: 'DeepSeek: DeepSeek V4 (free)',
  isDefault: false,
  inputPricePerMillion: 0,
  outputPricePerMillion: 0,
};

describe('shortModelName', () => {
  it('drops the name of Claude and leaves the others whole', () => {
    expect(shortModelName('Claude Opus 5.5')).toBe('Opus 5.5');
    expect(shortModelName('GPT-6.2-Sol')).toBe('GPT-6.2-Sol');
  });

  it("drops the maker OpenRouter puts in front of a model's name", () => {
    expect(shortModelName('Google: Gemini 3 Flash')).toBe('Gemini 3 Flash');
    expect(shortModelName('Anthropic: Claude Opus 5.5')).toBe('Opus 5.5');
  });
});

describe('splitMaker', () => {
  it('tells the maker from the model', () => {
    expect(splitMaker('Google: Gemini 3 Flash')).toEqual({ maker: 'Google', name: 'Gemini 3 Flash' });
    expect(splitMaker('Mistral Large')).toEqual({ name: 'Mistral Large' });
  });
});

describe('formatPrice', () => {
  it('writes cents with two digits and whole dollars with none', () => {
    expect(formatPrice(0.3, 'fr')).toBe('0,30');
    expect(formatPrice(2.5, 'en')).toBe('2.50');
    expect(formatPrice(15, 'fr')).toBe('15');
  });

  it('keeps a third digit for prices under ten cents', () => {
    expect(formatPrice(0.07, 'fr')).toBe('0,07');
    expect(formatPrice(0.075, 'en')).toBe('0.075');
  });
});

describe('priceText', () => {
  it('gives the price read then written, or says a model is free', () => {
    expect(priceText(t, gemini, 'fr')).toBe('models.price');
    expect(priceText(t, free, 'fr')).toBe('models.free');
  });

  it('says nothing of a model without prices', () => {
    expect(priceText(t, opus, 'fr')).toBeUndefined();
    expect(modelDetail(t, gemini, 'fr')).toBe('models.price');
  });
});

describe('searchModels', () => {
  it('keeps the models that hold every word typed, in their names or identifiers', () => {
    expect(searchModels([gemini, free], '')).toEqual([gemini, free]);
    expect(searchModels([gemini, free], 'gemini FLASH')).toEqual([gemini]);
    expect(searchModels([gemini, free], ':free')).toEqual([free]);
    expect(searchModels([gemini, free], 'gemini pro')).toEqual([]);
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
  it("says Claude's models in the app's words and leaves out what a program says of its own", () => {
    expect(modelDetail(t, opus)).toBe('models.capable');
    expect(modelDetail(t, sol)).toBeUndefined();
  });
});

describe('pickName', () => {
  const openai: ProviderModels = { provider: 'openai', connected: true, reserved: false, defaultModel: '', models: [sol] };

  it('names the default model of the provider when none is picked', () => {
    expect(pickName(openai, undefined)).toBe('GPT-6.2-Sol');
  });

  it('falls back on the id while the list is not read', () => {
    expect(pickName({ ...openai, models: undefined }, 'gpt-6-luna')).toBe('gpt-6-luna');
    expect(pickName({ ...openai, models: undefined }, undefined)).toBeUndefined();
    expect(pickName(undefined, 'gpt-6-luna')).toBeUndefined();
  });
});
