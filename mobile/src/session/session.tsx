import Constants from 'expo-constants';
import * as SecureStore from 'expo-secure-store';
import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useState } from 'react';

import { type ApiClient, ApiError, createApiClient, unwrap } from '@/api/client';
import { SERVER_CHANGED, ensureSameServer } from '@/api/identity';

/** What the phone keeps about the server it is paired with. Nothing else is stored. */
export type Session = {
  serverUrl: string;
  /** Identity of the installation, to notice that an address now leads elsewhere. */
  serverId: string;
  token: string;
  deviceId: string;
  /**
   * Whose phone this is. Absent on a phone paired before profiles existed: pairing with
   * a code always made it the owner's.
   */
  role?: 'owner' | 'member';
  /**
   * The public key of the server, kept at pairing: it checks the server's proofs.
   * Absent on a phone paired before servers had one, until the first check.
   */
  identityKey?: string | null;
};

type SessionState =
  | { status: 'loading' }
  | { status: 'unpaired' }
  /** `fresh`: paired during this run, so the connection assistant is still to be shown. */
  | { status: 'paired'; session: Session; fresh: boolean }
  /** Another installation answers at the paired address: the token is no longer sent. */
  | { status: 'changed'; session: Session };

type SessionContextValue = {
  state: SessionState;
  /** Keeps the session. `fresh: false` skips the connection assistant, which is the owner's. */
  pair: (session: Session, options?: { fresh?: boolean }) => Promise<void>;
  unpair: () => Promise<void>;
  /** Checks that the paired address still leads to the paired server. Throws otherwise. */
  ensureServer: () => Promise<void>;
  /**
   * Keeps the pairing at a new address, once the paired server answers there.
   * Throws `server_changed` when another installation answers.
   */
  moveServer: (serverUrl: string) => Promise<void>;
  /** Called once the connection assistant has been shown. */
  acknowledgePairing: () => void;
};

/** Kept on this phone only: a backup restored on another phone does not carry it. */
const STORE_KEY = 'askarr.session.device';
const STORE_OPTIONS = { keychainAccessible: SecureStore.AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY };
/** Where versions up to 0.4 kept it, included in backups. */
const OLD_STORE_KEY = 'askarr.session';

/** The stored session, moved out of the old entry the first time. */
async function readStored(): Promise<string | null> {
  const current = await SecureStore.getItemAsync(STORE_KEY, STORE_OPTIONS);
  if (current !== null) return current;
  const old = await SecureStore.getItemAsync(OLD_STORE_KEY);
  if (old === null) return null;
  // Written in the new place first: a stop in between loses nothing.
  await SecureStore.setItemAsync(STORE_KEY, old, STORE_OPTIONS);
  await SecureStore.deleteItemAsync(OLD_STORE_KEY);
  return old;
}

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
        stored = JSON.parse((await readStored()) ?? 'null');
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

  const pair = useCallback(async (session: Session, options?: { fresh?: boolean }) => {
    await SecureStore.setItemAsync(STORE_KEY, JSON.stringify(session), STORE_OPTIONS);
    setState({ status: 'paired', session, fresh: options?.fresh ?? true });
  }, []);

  const unpair = useCallback(async () => {
    await SecureStore.deleteItemAsync(STORE_KEY, STORE_OPTIONS);
    await SecureStore.deleteItemAsync(OLD_STORE_KEY);
    setState({ status: 'unpaired' });
  }, []);

  const acknowledgePairing = useCallback(() => {
    setState((current) => (current.status === 'paired' && current.fresh ? { ...current, fresh: false } : current));
  }, []);

  const session = state.status === 'paired' ? state.session : null;
  const ensureServer = useCallback(async () => {
    if (!session) throw new ApiError(401, 'unauthorized', 'This phone is not paired.');
    let shown: string | null;
    try {
      shown = await ensureSameServer({
        baseUrl: session.serverUrl,
        serverId: session.serverId,
        appVersion: APP_VERSION,
        identityKey: session.identityKey,
      });
    } catch (error) {
      if (error instanceof ApiError && error.code === SERVER_CHANGED) setState({ status: 'changed', session });
      throw error;
    }
    // Paired before servers had a key: the same server showed its key, kept from now on.
    if (!session.identityKey && shown) await pair({ ...session, identityKey: shown }, { fresh: false });
  }, [session, pair]);

  const moveServer = useCallback(
    async (serverUrl: string) => {
      if (!session) throw new ApiError(401, 'unauthorized', 'This phone is not paired.');
      // Asked without the token: it goes only to the server it was given by.
      const shown = await ensureSameServer({
        baseUrl: serverUrl,
        serverId: session.serverId,
        appVersion: APP_VERSION,
        identityKey: session.identityKey,
      });
      await pair({ ...session, serverUrl, identityKey: session.identityKey ?? shown }, { fresh: false });
    },
    [session, pair],
  );

  const value = useMemo(
    () => ({ state, pair, unpair, ensureServer, moveServer, acknowledgePairing }),
    [state, pair, unpair, ensureServer, moveServer, acknowledgePairing],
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

/** Whether this phone is the owner's: the account (connections, models, profiles) is theirs alone. */
export function useIsOwner(): boolean {
  const { state } = useSession();
  return state.status === 'paired' && state.session.role !== 'member';
}

type Call = <T>(run: (api: ApiClient) => Promise<{ data?: T; error?: unknown; response: Response }>) => Promise<T>;

/**
 * Calls the paired server, once it is known to be the one this phone was paired with.
 * When the server no longer knows this phone (removed from another device), the session
 * is dropped and the app returns to pairing.
 */
export function useApiCall(): Call {
  const { state, unpair, ensureServer } = useSession();
  const session = state.status === 'paired' ? state.session : null;
  const api = useMemo(
    () => (session ? createApiClient({ baseUrl: session.serverUrl, appVersion: APP_VERSION, token: session.token }) : null),
    [session],
  );
  return useCallback(
    async (run) => {
      if (!api) throw new ApiError(401, 'unauthorized', 'This phone is not paired.');
      await ensureServer();
      try {
        return await unwrap(run(api));
      } catch (error) {
        if (error instanceof ApiError && error.status === 401) await unpair();
        throw error;
      }
    },
    [api, unpair, ensureServer],
  );
}
