import { AppState, Platform } from 'react-native';

import { type ApiClient, ApiError, SERVER_UNREACHABLE, unwrap } from '@/api/client';

const wait = (milliseconds: number) => new Promise<void>((resolve) => setTimeout(resolve, milliseconds));

/** Resolves when the app is in the foreground again, or after a while if it never left. */
async function backInForeground(): Promise<void> {
  await wait(700);
  if (AppState.currentState === 'active') return;
  await new Promise<void>((resolve) => {
    const timeout = setTimeout(done, 60_000);
    const subscription = AppState.addEventListener('change', (state) => {
      if (state === 'active') done();
    });
    function done() {
      clearTimeout(timeout);
      subscription.remove();
      resolve();
    }
  });
  await wait(300);
}

/**
 * Checks that the address is an Askarr server.
 *
 * On iOS the very first request to the local network fails while the system asks the
 * person for permission; it is tried once more when they have answered.
 */
export async function reachServer(api: ApiClient) {
  try {
    return await unwrap(api.GET('/api/v1/server'));
  } catch (error) {
    if (Platform.OS !== 'ios' || !(error instanceof ApiError) || error.code !== SERVER_UNREACHABLE) throw error;
    await backInForeground();
    return await unwrap(api.GET('/api/v1/server'));
  }
}
