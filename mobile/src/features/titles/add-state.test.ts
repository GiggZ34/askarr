import type { Schemas } from '@/api/client';

import { addState } from './add-state';

const report = (changes: Partial<Schemas['SourcesReport']> = {}): Schemas['SourcesReport'] => ({
  status: 'checked',
  found: 57,
  underLimit: null,
  limitGb: null,
  bestSeeders: 37,
  releases: [],
  checkedAt: null,
  namesake: false,
  identified: 8,
  ...changes,
});

describe('addState', () => {
  it('is ready when the indexers have the title', () => {
    expect(addState(report())).toBe('ready');
    expect(addState(undefined)).toBe('ready');
    expect(addState(report({ status: 'not_configured', found: 0, identified: null }))).toBe('ready');
  });

  it('is ready for a film with a namesake when a release says which film it is', () => {
    expect(addState(report({ namesake: true, identified: 2 }))).toBe('ready');
  });

  it('has nothing when no release exists, or none under the size limit', () => {
    expect(addState(report({ found: 0, identified: 0 }))).toBe('nothing');
    expect(addState(report({ underLimit: 0, limitGb: 4 }))).toBe('nothing');
    expect(addState(undefined, 'no_source')).toBe('nothing');
  });

  it('is unsure for a film with a namesake when no release says which film it is', () => {
    expect(addState(report({ namesake: true, identified: 0 }))).toBe('unsure');
    expect(addState(report({ namesake: true, identified: 2 }), 'no_identified_source')).toBe('unsure');
    // Without a namesake, releases that carry no id are the usual case.
    expect(addState(report({ identified: 0 }))).toBe('ready');
  });
});
