import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useState } from 'react';

import { useApiCall } from '@/session/session';

import type { Schemas } from './client';

export type Service = 'tmdb' | 'radarr' | 'sonarr' | 'jellyfin';
export type ArrService = 'radarr' | 'sonarr';
/** A service the server works without: it is offered in the settings, never by the assistant. */
export type OptionalService = 'prowlarr' | 'qbittorrent' | 'dispatcharr';
export type AnyService = Service | OptionalService;
export const OPTIONAL_SERVICES: readonly OptionalService[] = ['prowlarr', 'qbittorrent', 'dispatcharr'];
export type SettingsSection =
  | 'general'
  | 'tmdb'
  | 'radarr'
  | 'sonarr'
  | 'jellyfin'
  | 'prowlarr'
  | 'qbittorrent'
  | 'dispatcharr'
  | 'agent'
  | 'claude'
  | 'openai'
  | 'openrouter';
export type ProviderId = Schemas['ProviderId'];
/** What a search looks at: films, series, or both. */
export type SearchScope = 'all' | Schemas['MediaType'];

/** The services the assistant goes through, in its order. */
export const SERVICES: readonly Service[] = ['tmdb', 'radarr', 'sonarr', 'jellyfin'];
/** Of those, the ones Askarr cannot work without: TMDB finds the titles. */
export const REQUIRED_SERVICES: readonly Service[] = ['tmdb'];
/** In the order the server tries them when no default is set. */
export const PROVIDERS: readonly ProviderId[] = ['claude', 'openai', 'openrouter'];

/** Whether the app knows this provider, named by a server that may know more. */
export function isProvider(value: string): value is ProviderId {
  return (PROVIDERS as readonly string[]).includes(value);
}

/** How often a list is read again while one of its titles is waiting for or receiving its files. */
const MOVING_REFRESH_MS = 20_000;
/** How often a season with an episode asked for, and no download yet, is read again. */
const REQUESTED_REFRESH_MS = 30_000;
/** How often a conversation shared with other people is read again while it is shown. */
const SHARED_REFRESH_MS = 8000;
/** How often a conversation is read again while an answer is written without this phone listening. */
const ANSWER_REFRESH_MS = 2_000;
/** How often a sign-in is read again while the owner enters the code on the provider's site. */
const LOGIN_REFRESH_MS = 2_000;
/** The models of a provider change with its versions, not within a session. */
const MODELS_FRESH_MS = 10 * 60_000;
/** A search of the indexers takes seconds: what it found is shown again for a while. */
const SOURCES_FRESH_MS = 5 * 60_000;
/** These lists change by the day: they are not asked again at each visit of the tab. */
const SHELF_FRESH_MS = 10 * 60_000;
/** The countries and their platforms change by the month. */
const STREAMING_LISTS_FRESH_MS = 60 * 60_000;
/** What a platform offers changes by the day. */
const WATCH_FRESH_MS = 10 * 60_000;

export const conversationKeys = {
  all: ['conversations'] as const,
  list: ['conversations', 'list'] as const,
  one: (id: string) => ['conversations', 'one', id] as const,
};

const keys = {
  settings: ['settings'] as const,
  status: ['status'] as const,
  devices: ['devices'] as const,
  me: ['me'] as const,
  people: ['people'] as const,
  preferences: ['preferences'] as const,
  streaming: ['streaming'] as const,
  streamingCountries: ['streaming', 'countries'] as const,
  streamingPlatforms: (country: string) => ['streaming', 'platforms', country] as const,
  watchAll: ['titles', 'watch'] as const,
  watchlist: ['watchlist'] as const,
  letterboxd: ['letterboxd'] as const,
  invitations: ['invitations'] as const,
  watch: (mediaType: Schemas['MediaType'], tmdbId: number) => ['titles', 'watch', mediaType, tmdbId] as const,
  profiles: ['profiles'] as const,
  models: (provider: ProviderId) => ['providers', provider, 'models'] as const,
  catalogue: (provider: ProviderId) => ['providers', provider, 'catalogue'] as const,
  login: (provider: ProviderId) => ['providers', provider, 'login'] as const,
  allOptions: ['options'] as const,
  options: (service: ArrService) => ['options', service] as const,
  titles: ['titles'] as const,
  search: (query: string, scope: SearchScope) => ['titles', 'search', query, scope] as const,
  shelves: ['titles', 'shelf'] as const,
  shelf: (shelf: string, type: string | undefined) => ['titles', 'shelf', shelf, type ?? 'all'] as const,
  title: (mediaType: Schemas['MediaType'], tmdbId: number) => ['titles', 'detail', mediaType, tmdbId] as const,
  season: (tmdbId: number, season: number) => ['titles', 'season', tmdbId, season] as const,
  additions: ['additions'] as const,
  fiches: ['fiches'] as const,
  fiche: (id: string) => ['fiches', 'one', id] as const,
  // Under `titles`: an addition or a rating changes these lists too.
  library: (mediaType: Schemas['MediaType'], filter: LibraryFilter) => ['titles', 'library', mediaType, filter] as const,
  elsewhere: (mediaType: Schemas['MediaType']) => ['titles', 'elsewhere', mediaType] as const,
  sources: (mediaType: Schemas['MediaType'], tmdbId: number) => ['titles', 'sources', mediaType, tmdbId] as const,
  sharing: ['sharing'] as const,
};

function isMoving(title: Schemas['Title']): boolean {
  return title.library.status === 'wanted' || title.library.status === 'downloading';
}

/** The page after the last one read, if the server has more. */
function nextPage(last: { page: number; totalPages: number }): number | undefined {
  return last.page < last.totalPages ? last.page + 1 : undefined;
}

/** For `refreshWhileMoving`, when the items of a list are the titles themselves. */
function itself(title: Schemas['Title']): Schemas['Title'] {
  return title;
}

/** Interval for a paged list: read again while one of its titles is moving. */
function refreshWhileMoving<Item>(titleOf: (item: Item) => Schemas['Title']) {
  return (current: { state: { data?: { pages: { items: Item[] }[] } } }) =>
    current.state.data?.pages.some((page) => page.items.some((item) => isMoving(titleOf(item))))
      ? MOVING_REFRESH_MS
      : false;
}

/**
 * State for pull-to-refresh: true only while a refresh the person asked for runs, not
 * during the ones made in the background.
 */
export function useManualRefresh(refetch: () => Promise<unknown>) {
  const [refreshing, setRefreshing] = useState(false);
  const refresh = useCallback(() => {
    setRefreshing(true);
    void refetch().finally(() => setRefreshing(false));
  }, [refetch]);
  return { refreshing, refresh };
}

export function useSettings() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.settings, queryFn: () => call((api) => api.GET('/api/v1/settings')) });
}

/** Changes one section. Fields left out keep their value; the answer is every setting. */
export function usePatchSettings(section: SettingsSection) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['SettingsPatch']) =>
      call((api) => api.PATCH('/api/v1/settings/{section}', { params: { path: { section } }, body })),
    onSuccess: (settings) => {
      queryClient.setQueryData(keys.settings, settings);
      void queryClient.invalidateQueries({ queryKey: keys.status });
      void queryClient.invalidateQueries({ queryKey: keys.allOptions });
      // The models a provider offers follow its settings.
      void queryClient.invalidateQueries({
        predicate: (query) => query.queryKey[0] === 'providers' && query.queryKey[2] === 'models',
      });
    },
    // A size limit the service did not take fails the call, but the other fields are saved.
    onError: () => void queryClient.invalidateQueries({ queryKey: keys.settings }),
  });
}

/** Tries a connection with the values given or, where one is left out, the stored one. */
export function useTestConnection(service: AnyService) {
  const call = useApiCall();
  return useMutation({
    mutationFn: (body: Schemas['ConnectionTestRequest']) =>
      call((api) => api.POST('/api/v1/connections/{service}/test', { params: { path: { service } }, body })),
  });
}

/** Quality profiles and root folders, read live from Radarr or Sonarr. */
export function useArrOptions(service: ArrService, enabled: boolean) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.options(service),
    queryFn: () => call((api) => api.GET('/api/v1/connections/{service}/options', { params: { path: { service } } })),
    enabled,
    retry: false,
  });
}

export function useJellyfinConnect() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['JellyfinConnectBody']) =>
      call((api) => api.POST('/api/v1/connections/jellyfin/connect', { body })),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.settings });
      void queryClient.invalidateQueries({ queryKey: keys.status });
    },
  });
}

export function useJellyfinDisconnect() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => call((api) => api.DELETE('/api/v1/connections/jellyfin')),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.settings });
      void queryClient.invalidateQueries({ queryKey: keys.status });
    },
  });
}

/** Imports the Jellyfin watch history now. The answer counts what the import did. */
export function useJellyfinSync() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => call((api) => api.POST('/api/v1/jellyfin/sync')),
    onSuccess: () => {
      // The settings and the status show when the last import ran; every list of
      // titles shows what was watched.
      void queryClient.invalidateQueries({ queryKey: keys.settings });
      void queryClient.invalidateQueries({ queryKey: keys.status });
      void queryClient.invalidateQueries({ queryKey: keys.titles });
      void queryClient.invalidateQueries({ queryKey: keys.fiches });
    },
  });
}

/** Computes the vector of every review again, on a server where the search in reviews is enabled. */
export function useReindexReviews() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => call((api) => api.POST('/api/v1/rag/reindex')),
    // The status shows how many reviews are indexed, and the provider's error.
    onSettled: () => queryClient.invalidateQueries({ queryKey: keys.status }),
  });
}

export function useServerStatus() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.status, queryFn: () => call((api) => api.GET('/api/v1/server/status')) });
}

/** Asks the server to check its services now instead of answering from the last minute. */
export function useRefreshServerStatus() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => call((api) => api.GET('/api/v1/server/status', { params: { query: { refresh: true } } })),
    onSuccess: (status) => {
      queryClient.setQueryData(keys.status, status);
      // What this profile may use can have changed too: the owner may have declared it theirs.
      void queryClient.invalidateQueries({ queryKey: keys.me });
    },
  });
}

/** The models a provider offers. Nothing is asked while `enabled` is false. */
export function useProviderModels(provider: ProviderId, enabled = true) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.models(provider),
    queryFn: () =>
      call((api) => api.GET('/api/v1/providers/{provider}/models', { params: { path: { provider } } })),
    enabled,
    staleTime: MODELS_FRESH_MS,
  });
}

/** Every model of a provider that can be kept: for OpenRouter, hundreds, with their prices. */
export function useProviderCatalogue(provider: ProviderId, enabled = true) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.catalogue(provider),
    queryFn: () =>
      call((api) => api.GET('/api/v1/providers/{provider}/catalogue', { params: { path: { provider } } })),
    enabled,
    staleTime: MODELS_FRESH_MS,
  });
}

/**
 * Where the sign-in started from the app stands, read again while it waits. Once it is
 * over, the status of the server says whether the provider is connected.
 */
export function useProviderLogin(provider: ProviderId, enabled = true) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: keys.login(provider),
    queryFn: async () => {
      const login = await call((api) =>
        api.GET('/api/v1/providers/{provider}/login', { params: { path: { provider } } }),
      );
      if (login.status !== 'pending') void queryClient.invalidateQueries({ queryKey: keys.status });
      return login;
    },
    enabled,
    refetchInterval: (current) => (current.state.data?.status === 'pending' ? LOGIN_REFRESH_MS : false),
  });
}

/** Asks for a code to enter on the provider's site. */
export function useStartProviderLogin(provider: ProviderId) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () =>
      call((api) => api.POST('/api/v1/providers/{provider}/login', { params: { path: { provider } } })),
    onSuccess: (login) => queryClient.setQueryData(keys.login(provider), login),
  });
}

/** Ends a sign-in with the code the provider's site showed. */
export function useFinishProviderLogin(provider: ProviderId) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (code: string) =>
      call((api) =>
        api.POST('/api/v1/providers/{provider}/login/code', { params: { path: { provider } }, body: { code } }),
      ),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.login(provider) });
      void queryClient.invalidateQueries({ queryKey: keys.settings });
      void queryClient.invalidateQueries({ queryKey: keys.status });
    },
  });
}

export function useCancelProviderLogin(provider: ProviderId) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () =>
      call((api) => api.DELETE('/api/v1/providers/{provider}/login', { params: { path: { provider } } })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.login(provider) }),
  });
}

export function useProviderLogout(provider: ProviderId) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () =>
      call((api) => api.POST('/api/v1/providers/{provider}/logout', { params: { path: { provider } } })),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.status });
      // A provider signed in to with a key shows in the settings whether it holds one.
      void queryClient.invalidateQueries({ queryKey: keys.settings });
    },
  });
}

/** The profile and the device of this phone. */
export function useMe() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.me, queryFn: () => call((api) => api.GET('/api/v1/me')) });
}

/** What the profile of this phone stated of its own taste. */
export function usePreferences() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.preferences, queryFn: () => call((api) => api.GET('/api/v1/me/preferences')) });
}

/** Replaces what the profile of this phone stated of its own taste. */
export function useSavePreferences() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['Preferences']) => call((api) => api.PUT('/api/v1/me/preferences', { body })),
    onSuccess: (saved) => queryClient.setQueryData(keys.preferences, saved),
  });
}

/** The streaming platforms the profile of this phone subscribes to, and its country. */
export function useStreaming() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.streaming, queryFn: () => call((api) => api.GET('/api/v1/me/streaming')) });
}

/** Replaces the subscriptions of the profile of this phone. Saves one after the other. */
export function useSaveStreaming() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    scope: { id: 'streaming' },
    mutationFn: (body: Schemas['StreamingChoice']) => call((api) => api.PUT('/api/v1/me/streaming', { body })),
    onSuccess: (saved) => {
      queryClient.setQueryData(keys.streaming, saved);
      // Where a title can be watched depends on them.
      void queryClient.invalidateQueries({ queryKey: keys.watchAll });
    },
  });
}

/** The countries TMDB knows the platforms of: they change rarely. */
export function useStreamingCountries() {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.streamingCountries,
    queryFn: () => call((api) => api.GET('/api/v1/streaming/countries')),
    staleTime: STREAMING_LISTS_FRESH_MS,
  });
}

/** The platforms of a country, the most watched first. */
export function useStreamingPlatforms(country: string | undefined) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.streamingPlatforms(country ?? ''),
    queryFn: () => call((api) => api.GET('/api/v1/streaming/platforms', { params: { query: { country: country ?? '' } } })),
    enabled: !!country,
    staleTime: STREAMING_LISTS_FRESH_MS,
  });
}

/** Where the profile of this phone can watch a title. */
export function useTitleWatch(mediaType: Schemas['MediaType'], tmdbId: number, enabled = true) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.watch(mediaType, tmdbId),
    queryFn: () =>
      call((api) => api.GET('/api/v1/titles/{mediaType}/{tmdbId}/watch', { params: { path: { mediaType, tmdbId } } })),
    enabled,
    staleTime: WATCH_FRESH_MS,
  });
}

/** Pre-orders a season still to come of a series Sonarr holds. */
export function usePreorderSeason() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ tmdbId, season }: { tmdbId: number; season: number }) =>
      call((api) => api.POST('/api/v1/library/seasons', { body: { tmdbId, season } })),
    onSuccess: (_, { tmdbId }) => queryClient.invalidateQueries({ queryKey: keys.title('tv', tmdbId) }),
  });
}

/** The episodes of one season of a series, each with what Sonarr holds of it. */
export function useSeason(tmdbId: number, season: number) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.season(tmdbId, season),
    queryFn: () =>
      call((api) => api.GET('/api/v1/titles/tv/{tmdbId}/seasons/{season}', { params: { path: { tmdbId, season } } })),
    // A download moves by the minute; an episode asked for may start one at any time.
    refetchInterval: (current) => {
      const episodes = current.state.data?.episodes ?? [];
      if (episodes.some((episode) => episode.status === 'downloading')) return MOVING_REFRESH_MS;
      return episodes.some((episode) => episode.status === 'requested') ? REQUESTED_REFRESH_MS : false;
    },
  });
}

/** Asks Sonarr for one episode of a series, or for a whole season without `episode`. */
export function useTakeEpisodes() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['EpisodesRequest']) => call((api) => api.POST('/api/v1/library/episodes', { body })),
    // A refusal changes what is shown too: an episode refused as already there has a state to read again.
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: keys.titles });
      void queryClient.invalidateQueries({ queryKey: keys.additions });
    },
  });
}

/** The conversations this profile was invited to and has not answered yet. */
export function useInvitations() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.invitations, queryFn: () => call((api) => api.GET('/api/v1/me/invitations')) });
}

/** Accepts or refuses an invitation to a conversation. */
export function useAnswerInvitation() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ conversationId, accept }: { conversationId: string; accept: boolean }) =>
      call((api) =>
        api.POST('/api/v1/conversations/{id}/invitation', { params: { path: { id: conversationId } }, body: { accept } }),
      ),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.invitations });
      void queryClient.invalidateQueries({ queryKey: conversationKeys.all });
    },
  });
}

/** The titles the profile of this phone keeps to watch. */
export function useWatchlist() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.watchlist, queryFn: () => call((api) => api.GET('/api/v1/me/watchlist')) });
}

/** The Letterboxd accounts this profile follows. */
export function useLetterboxd() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.letterboxd, queryFn: () => call((api) => api.GET('/api/v1/me/letterboxd')) });
}

/** Follows a Letterboxd account, or stops following one. */
export function useFollowLetterboxd() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ username, follow }: { username: string; follow: boolean }) =>
      follow
        ? call((api) => api.POST('/api/v1/me/letterboxd', { body: { username } }))
        : call((api) => api.DELETE('/api/v1/me/letterboxd/{username}', { params: { path: { username } } })),
    onSuccess: (list) => queryClient.setQueryData(keys.letterboxd, list),
  });
}

/** Keeps a title to watch, or takes it off the list. */
export function useKeepToWatch() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ mediaType, tmdbId, keep }: { mediaType: Schemas['MediaType']; tmdbId: number; keep: boolean }) => {
      const path = { mediaType, tmdbId };
      if (keep) await call((api) => api.PUT('/api/v1/me/watchlist/{mediaType}/{tmdbId}', { params: { path } }));
      else await call((api) => api.DELETE('/api/v1/me/watchlist/{mediaType}/{tmdbId}', { params: { path } }));
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: keys.watchlist }),
  });
}

/** The other people of the household: those a conversation can be shared with. */
export function usePeople() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.people, queryFn: () => call((api) => api.GET('/api/v1/people')) });
}

/** The people of the installation. Owner only. */
export function useProfiles(enabled = true) {
  const call = useApiCall();
  return useQuery({ queryKey: keys.profiles, queryFn: () => call((api) => api.GET('/api/v1/profiles')), enabled });
}

/** Removes a member, or lets a removed one sign in again. */
export function useSetProfileRemoved() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, removed }: { id: string; removed: boolean }) =>
      removed
        ? call((api) => api.DELETE('/api/v1/profiles/{id}', { params: { path: { id } } }))
        : call((api) => api.POST('/api/v1/profiles/{id}/restore', { params: { path: { id } } })),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.profiles });
      void queryClient.invalidateQueries({ queryKey: keys.devices });
    },
  });
}

/** Declares a member as another profile of the owner, or takes that back. */
export function useSetProfileOwnersOwn() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, ownersOwn }: { id: string; ownersOwn: boolean }) =>
      call((api) => api.PATCH('/api/v1/profiles/{id}', { params: { path: { id } }, body: { ownersOwn } })),
    onSettled: () => queryClient.invalidateQueries({ queryKey: keys.profiles }),
  });
}

export function useDevices() {
  const call = useApiCall();
  return useQuery({ queryKey: keys.devices, queryFn: () => call((api) => api.GET('/api/v1/devices')) });
}

export function useRenameDevice() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) =>
      call((api) => api.PATCH('/api/v1/devices/{id}', { params: { path: { id } }, body: { name } })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.devices }),
  });
}

export function useRevokeDevice() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => call((api) => api.DELETE('/api/v1/devices/{id}', { params: { path: { id } } })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.devices }),
  });
}

/** Erases the profile of this phone and all that is theirs, on the server. Members only. */
/** Renames the profile of this phone. */
export function useRenameMe() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => call((api) => api.PATCH('/api/v1/me', { body: { name } })),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.me });
      void queryClient.invalidateQueries({ queryKey: keys.profiles });
      void queryClient.invalidateQueries({ queryKey: keys.people });
    },
  });
}

/** Creates the profile of someone who joins with a code, and that code. Owner only. */
export function useInviteProfile() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => call((api) => api.POST('/api/v1/profiles', { body: { name } })),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: keys.profiles }),
  });
}

/** A new code that leads to a member's profile. Owner only. */
export function useNewInvitation() {
  const call = useApiCall();
  return useMutation({
    mutationFn: (id: string) =>
      call((api) => api.POST('/api/v1/profiles/{id}/invitation', { params: { path: { id } } })),
  });
}

/** Links the profile of this phone to a Jellyfin account; what it holds stays. */
export function useLinkJellyfin() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['JellyfinLinkBody']) => call((api) => api.POST('/api/v1/me/jellyfin', { body })),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: keys.me });
      void queryClient.invalidateQueries({ queryKey: ['titles'] });
    },
  });
}

export function useEraseAccount() {
  const call = useApiCall();
  return useMutation({ mutationFn: () => call((api) => api.DELETE('/api/v1/me')) });
}

export function useCreatePairingCode() {
  const call = useApiCall();
  return useMutation({ mutationFn: () => call((api) => api.POST('/api/v1/pairing/codes')) });
}

/** A ready-made list of titles: this week's, the most popular, the films about to be released. */
export type TitleShelf = 'trending' | 'popular' | 'upcoming';

/** One of the ready-made lists, page after page. */
export function useTitleShelf(shelf: TitleShelf, type: Schemas['MediaType'] | undefined) {
  const call = useApiCall();
  return useInfiniteQuery({
    queryKey: keys.shelf(shelf, type),
    queryFn: ({ pageParam }) =>
      call((api) =>
        api.GET('/api/v1/titles/shelves/{shelf}', { params: { path: { shelf }, query: { type, page: pageParam } } }),
      ),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    staleTime: SHELF_FRESH_MS,
    refetchInterval: refreshWhileMoving(itself),
  });
}

/** Reads every shelf of the Search tab again. */
export function useRefreshTitleShelves() {
  const queryClient = useQueryClient();
  return useCallback(() => queryClient.refetchQueries({ queryKey: keys.shelves }), [queryClient]);
}

/** TMDB search, page after page. Nothing is asked while `query` is empty. */
export function useTitleSearch(query: string, scope: SearchScope) {
  const call = useApiCall();
  return useInfiniteQuery({
    queryKey: keys.search(query, scope),
    queryFn: ({ pageParam }) =>
      call((api) =>
        api.GET('/api/v1/titles/search', {
          params: { query: { q: query, type: scope === 'all' ? undefined : scope, page: pageParam } },
        }),
      ),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    enabled: query !== '',
    refetchInterval: refreshWhileMoving(itself),
  });
}

export function useTitle(mediaType: Schemas['MediaType'], tmdbId: number) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.title(mediaType, tmdbId),
    queryFn: () =>
      call((api) => api.GET('/api/v1/titles/{mediaType}/{tmdbId}', { params: { path: { mediaType, tmdbId } } })),
    refetchInterval: (current) => (current.state.data && isMoving(current.state.data) ? MOVING_REFRESH_MS : false),
  });
}

/** The record of a title with its review. Nothing is asked while `id` is null. */
export function useFiche(id: string | null) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.fiche(id ?? ''),
    queryFn: () => call((api) => api.GET('/api/v1/fiches/{id}', { params: { path: { id: id ?? '' } } })),
    enabled: id !== null,
  });
}

/** Writes the rating and the review of a title. Every field replaces the stored one. */
export function useSaveFiche(mediaType: Schemas['MediaType'], tmdbId: number) {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['FicheBody']) =>
      call((api) => api.PUT('/api/v1/titles/{mediaType}/{tmdbId}/fiche', { params: { path: { mediaType, tmdbId } }, body })),
    onSuccess: (fiche) => {
      queryClient.setQueryData(keys.fiche(fiche.id), fiche);
      // Every list of titles shows the rating.
      void queryClient.invalidateQueries({ queryKey: keys.titles });
    },
  });
}

export function useDeleteFiche() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => call((api) => api.DELETE('/api/v1/fiches/{id}', { params: { path: { id } } })),
    onSuccess: (_, id) => {
      queryClient.removeQueries({ queryKey: keys.fiche(id) });
      void queryClient.invalidateQueries({ queryKey: keys.titles });
    },
  });
}

/** How the library is narrowed: everything, not watched yet, watched, or watched without a rating. */
export type LibraryFilter = 'all' | 'unwatched' | 'watched' | 'unrated';

const LIBRARY_QUERY: Record<LibraryFilter, { watch?: string; rated?: boolean }> = {
  all: {},
  unwatched: { watch: 'unwatched' },
  watched: { watch: 'watched' },
  unrated: { watch: 'watched', rated: false },
};

/** The films or the series Radarr and Sonarr hold, the last added first, page after page. */
export function useLibrary(mediaType: Schemas['MediaType'], filter: LibraryFilter, enabled = true) {
  const call = useApiCall();
  return useInfiniteQuery({
    queryKey: keys.library(mediaType, filter),
    queryFn: ({ pageParam }) =>
      call((api) =>
        api.GET('/api/v1/library', { params: { query: { type: mediaType, ...LIBRARY_QUERY[filter], page: pageParam } } }),
      ),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    enabled,
    refetchInterval: refreshWhileMoving(itself),
  });
}

/** The films or the series rated or watched that the library does not hold, page after page. */
export function useElsewhere(mediaType: Schemas['MediaType'], enabled = true) {
  const call = useApiCall();
  return useInfiniteQuery({
    queryKey: keys.elsewhere(mediaType),
    queryFn: ({ pageParam }) =>
      call((api) => api.GET('/api/v1/fiches', { params: { query: { type: mediaType, owned: false, page: pageParam } } })),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    enabled,
  });
}

/** Journal of the additions, newest first, page after page. */
export function useAdditions() {
  const call = useApiCall();
  return useInfiniteQuery({
    queryKey: keys.additions,
    queryFn: ({ pageParam }) =>
      call((api) => api.GET('/api/v1/library/additions', { params: { query: { page: pageParam } } })),
    initialPageParam: 1,
    getNextPageParam: nextPage,
    refetchInterval: refreshWhileMoving((addition: Schemas['Addition']) => addition.title),
  });
}

/** History of the conversations, the most recently active first, page after page. */
export function useConversations() {
  const call = useApiCall();
  return useInfiniteQuery({
    queryKey: conversationKeys.list,
    queryFn: ({ pageParam }) => call((api) => api.GET('/api/v1/conversations', { params: { query: { page: pageParam } } })),
    initialPageParam: 1,
    getNextPageParam: nextPage,
  });
}

/** One conversation with its messages and proposals. Nothing is asked while `id` is null. */
export function useConversation(id: string | null) {
  const call = useApiCall();
  return useQuery({
    queryKey: conversationKeys.one(id ?? ''),
    queryFn: () => call((api) => api.GET('/api/v1/conversations/{id}', { params: { path: { id: id ?? '' } } })),
    enabled: id !== null,
    refetchInterval: (current) => {
      const messages = current.state.data?.messages ?? [];
      if (messages[messages.length - 1]?.status === 'streaming') return ANSWER_REFRESH_MS;
      // Someone else may write in a conversation for several people: nothing tells this phone.
      if ((current.state.data?.participants?.length ?? 0) > 0) return SHARED_REFRESH_MS;
      const moving = messages.some((message) => message.proposals.some((proposal) => isMoving(proposal.title)));
      return moving ? MOVING_REFRESH_MS : false;
    },
  });
}

/** Without a choice, the server takes its default provider and that provider's default model. */
export function useCreateConversation() {
  const call = useApiCall();
  return useMutation({
    mutationFn: (choice: Schemas['NewConversation'] | null) =>
      call((api) => api.POST('/api/v1/conversations', { body: choice })),
  });
}

/** Starts a review interview about a title, with the default provider and model. */
export function useStartReviewInterview(mediaType: Schemas['MediaType'], tmdbId: number) {
  const call = useApiCall();
  return useMutation({
    mutationFn: () =>
      call((api) =>
        api.POST('/api/v1/titles/{mediaType}/{tmdbId}/review-interview', {
          params: { path: { mediaType, tmdbId } },
          body: null,
        }),
      ),
  });
}

export function useDeleteConversation() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => call((api) => api.DELETE('/api/v1/conversations/{id}', { params: { path: { id } } })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: conversationKeys.list }),
  });
}

/** Stops the answer being written. What was already written and proposed is kept. */
export function useCancelTurn() {
  const call = useApiCall();
  return useMutation({
    mutationFn: (id: string) =>
      call((api) => api.POST('/api/v1/conversations/{id}/cancel', { params: { path: { id } } })),
  });
}

/** Adds the title of a proposal. Only called after the person confirmed. */
export function useConfirmProposal() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    // `force` adds the title even when the indexers have nothing for it.
    mutationFn: ({ id, force }: { id: string; force?: boolean }) =>
      call((api) =>
        api.POST('/api/v1/proposals/{id}/confirm', {
          params: { path: { id }, query: force ? { force: true } : {} },
        }),
      ),
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: conversationKeys.all });
      void queryClient.invalidateQueries({ queryKey: keys.titles });
      void queryClient.invalidateQueries({ queryKey: keys.additions });
    },
  });
}

/**
 * What the indexers have for a title, when the server is connected to Prowlarr. Asked
 * once the addition is being considered, never for a whole list.
 */
export function useTitleSources(mediaType: Schemas['MediaType'], tmdbId: number, enabled: boolean) {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.sources(mediaType, tmdbId),
    queryFn: () =>
      call((api) =>
        api.GET('/api/v1/titles/{mediaType}/{tmdbId}/sources', { params: { path: { mediaType, tmdbId } } }),
      ),
    enabled,
    staleTime: SOURCES_FRESH_MS,
    retry: false,
  });
}

/** What the server shares, read in qBittorrent, the files where sharing counts most first. */
export function useSharing() {
  const call = useApiCall();
  return useQuery({
    queryKey: keys.sharing,
    queryFn: () => call((api) => api.GET('/api/v1/sharing')),
    retry: false,
  });
}

/** Adds a film to Radarr or the first season of a series to Sonarr. Only called after the person confirmed. */
export function useAddTitle() {
  const call = useApiCall();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: Schemas['AdditionRequest']) => call((api) => api.POST('/api/v1/library/additions', { body })),
    // A refusal changes what is shown too: the journal keeps the failures, and a title
    // refused as already present has a state to read again.
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: keys.titles });
      void queryClient.invalidateQueries({ queryKey: keys.additions });
    },
  });
}
