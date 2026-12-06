import { useRouter } from 'expo-router';
import { useCallback } from 'react';

import type { Schemas } from '@/api/client';

/** Opens the page of a title. */
export function useOpenTitle() {
  const router = useRouter();
  return useCallback(
    ({ mediaType, tmdbId }: { mediaType: Schemas['MediaType']; tmdbId: number }) =>
      router.push({ pathname: '/title/[mediaType]/[tmdbId]', params: { mediaType, tmdbId: String(tmdbId) } }),
    [router],
  );
}
