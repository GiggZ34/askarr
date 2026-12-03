import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { Stack } from 'expo-router';
import { DarkTheme, DefaultTheme, ThemeProvider } from 'expo-router/react-navigation';
import { StatusBar } from 'expo-status-bar';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useColorScheme } from 'react-native';

import { restoreLanguage } from '@/i18n';
import { SessionProvider, useSession } from '@/session/session';

// A failed call is shown with a "try again" button rather than retried behind the person's back.
const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 15_000 } } });

export default function RootLayout() {
  const dark = useColorScheme() === 'dark';
  const [languageReady, setLanguageReady] = useState(false);

  useEffect(() => {
    restoreLanguage()
      .catch(() => undefined)
      .finally(() => setLanguageReady(true));
  }, []);

  if (!languageReady) return null;
  return (
    <QueryClientProvider client={queryClient}>
      <SessionProvider>
        <ThemeProvider value={dark ? DarkTheme : DefaultTheme}>
          <StatusBar style="auto" />
          <Navigation />
        </ThemeProvider>
      </SessionProvider>
    </QueryClientProvider>
  );
}

function Navigation() {
  const { t } = useTranslation();
  const { state } = useSession();
  const paired = state.status === 'paired';

  // Nothing read from one server may be shown once the phone is paired with another.
  useEffect(() => {
    if (state.status === 'unpaired') queryClient.clear();
  }, [state.status]);

  if (state.status === 'loading') return null;
  return (
    <Stack>
      <Stack.Protected guard={paired}>
        <Stack.Screen name="(main)" options={{ headerShown: false }} />
      </Stack.Protected>
      <Stack.Protected guard={!paired}>
        <Stack.Screen name="pair" options={{ title: t('pair.title') }} />
      </Stack.Protected>
    </Stack>
  );
}
