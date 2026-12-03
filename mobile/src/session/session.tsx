import Constants from 'expo-constants';
import * as SecureStore from 'expo-secure-store';
import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useState } from 'react';

import { type ApiClient, ApiError, createApiClient, unwrap } from '@/api/client';

/** What the phone keeps about the server it is paired with. Nothing else is stored. */
export type Session = {
  serverUrl: string;
  /** Identity of the installation, to notice that an address now leads elsewhere. */
  serverId: string;
  token: string;
  deviceId: string;
};

type SessionState =
  | { status: 'loading' }
  | { status: 'unpaired' }
  /** `fresh`: paired during this run, so the connection assistant is still to be shown. */
  | { status: 'paired'; session: Session; fresh: boolean };

type SessionContextValue = {
  state: SessionState;
  pair: (session: Session) => Promise<void>;
  unpair: () => Promise<void>;
  /** Called once the connection assistant has been shown. */
  acknowledgePairing: () => void;
};

const STORE_KEY = 'askarr.session';
const STORE_OPTIONS = { keychainAccessible: SecureStore.AFTER_FIRST_UNLOCK };

export const APP_VERSION = Constants.expoConfig?.version ?? '0.0.0';

const SessionContext = createContext<SessionContextValue | null>(null);

function isSession(value: unknown): value is Session {
  const candidate = value as Partial<Session> | null;
  return (
    typeof candidate?.serverUrl === 'string' &&
    typeof candidate.serverId === 'string' &&
    typeof candidate.token === 'string' &&
    typeof candidate.deviceId === 'string'
  );
}

export function SessionProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<SessionState>({ status: 'loading' });

  useEffect(() => {
    let cancelled = false;
    (async () => {
      let stored: unknown = null;
      try {
        stored = JSON.parse((await SecureStore.getItemAsync(STORE_KEY)) ?? 'null');
      } catch {
        // An unreadable entry is the same as no entry: the phone pairs again.
      }
      if (cancelled) return;
      setState(isSession(stored) ? { status: 'paired', session: stored, fresh: false } : { status: 'unpaired' });
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const pair = useCallback(async (session: Session) => {
    await SecureStore.setItemAsync(STORE_KEY, JSON.stringify(session), STORE_OPTIONS);
    setState({ status: 'paired', session, fresh: true });
  }, []);

  const unpair = useCallback(async () => {
    await SecureStore.deleteItemAsync(STORE_KEY);
    setState({ status: 'unpaired' });
  }, []);

  const acknowledgePairing = useCallback(() => {
    setState((current) => (current.status === 'paired' && current.fresh ? { ...current, fresh: false } : current));
  }, []);

  const value = useMemo(
    () => ({ state, pair, unpair, acknowledgePairing }),
    [state, pair, unpair, acknowledgePairing],
  );
  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}

export function useSession(): SessionContextValue {
  const context = useContext(SessionContext);
  if (!context) throw new Error('useSession must be used inside SessionProvider');
  return context;
}

/** The paired session. Only for screens that are shown to a paired phone. */
export function usePairedSession(): Session {
  const { state } = useSession();
  if (state.status !== 'paired') throw new Error('This screen needs a paired phone');
  return state.session;
}

type Call = <T>(run: (api: ApiClient) => Promise<{ data?: T; error?: unknown; response: Response }>) => Promise<T>;

/**
 * Calls the paired server. When the server no longer knows this phone (removed from
 * another device), the session is dropped and the app returns to pairing.
 */
export function useApiCall(): Call {
  const { state, unpair } = useSession();
  const session = state.status === 'paired' ? state.session : null;
  const api = useMemo(
    () => (session ? createApiClient({ baseUrl: session.serverUrl, appVersion: APP_VERSION, token: session.token }) : null),
    [session],
  );
  return useCallback(
    async (run) => {
      if (!api) throw new ApiError(401, 'unauthorized', 'This phone is not paired.');
      try {
        return await unwrap(run(api));
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) await unpair();
        throw error;
      }
    },
    [api, unpair],
  );
}
