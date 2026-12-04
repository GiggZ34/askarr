import type { TFunction } from 'i18next';

import { profileName } from './name';

const t = ((key: string) => key) as unknown as TFunction;

describe('profileName', () => {
  it('shows the name of the Jellyfin account', () => {
    expect(profileName(t, { name: 'Camille' })).toBe('Camille');
  });

  it('reads "Owner" for an owner who linked no Jellyfin account', () => {
    expect(profileName(t, { name: '' })).toBe('profiles.owner');
    expect(profileName(t, { name: '  ' })).toBe('profiles.owner');
  });
});
