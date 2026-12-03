import type { Service } from '@/api/hooks';

import { ArrForm } from './arr-form';
import { JellyfinForm } from './jellyfin-form';
import { TmdbForm } from './tmdb-form';

/** The form of one service, shared by the connection assistant and the settings. */
export function ServiceForm({ service }: { service: Service }) {
  switch (service) {
    case 'tmdb':
      return <TmdbForm />;
    case 'radarr':
    case 'sonarr':
      return <ArrForm service={service} />;
    case 'jellyfin':
      return <JellyfinForm />;
  }
}
