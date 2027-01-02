import type { AnyService } from '@/api/hooks';

import { ArrForm } from './arr-form';
import { DispatcharrForm } from './dispatcharr-form';
import { JellyfinForm } from './jellyfin-form';
import { ProwlarrForm } from './prowlarr-form';
import { QbittorrentForm } from './qbittorrent-form';
import { TmdbForm } from './tmdb-form';

/** The form of one service, shared by the connection assistant and the settings. */
export function ServiceForm({ service }: { service: AnyService }) {
  switch (service) {
    case 'tmdb':
      return <TmdbForm />;
    case 'radarr':
    case 'sonarr':
      return <ArrForm service={service} />;
    case 'jellyfin':
      return <JellyfinForm />;
    case 'prowlarr':
      return <ProwlarrForm />;
    case 'qbittorrent':
      return <QbittorrentForm />;
    case 'dispatcharr':
      return <DispatcharrForm />;
  }
}
