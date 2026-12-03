import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { useApiCall } from '@/session/session';

import type { Schemas } from './client';

export type Service = 'tmdb' | 'radarr' | 'sonarr' | 'jellyfin';
export type ArrService = 'radarr' | 'sonarr';
export type SettingsSection = 'general' | 'tmdb' | 'radarr' | 'sonarr' | 'jellyfin' | 'agent';

export const SERVICES: readonly Service[] = ['tmdb', 'radarr', 'sonarr', 'jellyfin'];

const keys = {
  settings: ['settings'] as const,
  status: ['status'] as const,
  devices: ['devices'] as const,
  options: (service: ArrService) => ['options', service] as const,
};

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
      void queryClient.invalidateQueries({ queryKey: ['options'] });
    },
  });
}

/** Tries a connection with the values given or, where one is left out, the stored one. */
export function useTestConnection(service: Service) {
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
    onSuccess: (status) => queryClient.setQueryData(keys.status, status),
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

export function useCreatePairingCode() {
  const call = useApiCall();
  return useMutation({ mutationFn: () => call((api) => api.POST('/api/v1/pairing/codes')) });
}
