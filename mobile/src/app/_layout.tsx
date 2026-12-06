import { BricolageGrotesque_600SemiBold, BricolageGrotesque_700Bold } from '@expo-google-fonts/bricolage-grotesque';
import {
  InstrumentSans_400Regular,
  InstrumentSans_500Medium,
  InstrumentSans_600SemiBold,
  InstrumentSans_700Bold,
} from '@expo-google-fonts/instrument-sans';
import { JetBrainsMono_400Regular, JetBrainsMono_500Medium } from '@expo-google-fonts/jetbrains-mono';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { useFonts } from 'expo-font';
import { Stack } from 'expo-router';
import { DarkTheme, DefaultTheme, ThemeProvider } from 'expo-router/react-navigation';
import { StatusBar } from 'expo-status-bar';
import { useEffect, useMemo, useState } from 'react';
import { useColorScheme } from 'react-native';

import { ClosesKeyboardOnTap } from '@/components/ui';
import { restoreLanguage } from '@/i18n';
import { SessionProvider, useSession } from '@/session/session';
import { useColors } from '@/theme';

// A failed call is shown with a "try again" button rather than retried behind the person's back.
const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 15_000 } } });

export default function RootLayout() {
  const dark = useColorScheme() === 'dark';
  const colors = useColors();
  const [languageReady, setLanguageReady] = useState(false);
  // If the fonts cannot be loaded the app still works, in the system font.
  const [fontsLoaded, fontsError] = useFonts({
    BricolageGrotesque_600SemiBold,
    BricolageGrotesque_700Bold,
    InstrumentSans_400Regular,
    InstrumentSans_500Medium,
    InstrumentSans_600SemiBold,
    InstrumentSans_700Bold,
    JetBrainsMono_400Regular,
    JetBrainsMono_500Medium,
  });

  useEffect(() => {
    restoreLanguage()
      .catch(() => undefined)
      .finally(() => setLanguageReady(true));
  }, []);

  const theme = useMemo(() => {
    const base = dark ? DarkTheme : DefaultTheme;
    return {
      ...base,
      colors: {
        ...base.colors,
        primary: colors.accentText,
        background: colors.background,
        card: colors.background,
        text: colors.text,
        border: colors.border,
        notification: colors.accent,
      },
    };
  }, [dark, colors]);

  if (!languageReady || (!fontsLoaded && !fontsError)) return null;
  return (
    <QueryClientProvider client={queryClient}>
      <SessionProvider>
        <ThemeProvider value={theme}>
          <StatusBar style="auto" />
          <Navigation />
        </ThemeProvider>
      </SessionProvider>
    </QueryClientProvider>
  );
}

function Navigation() {
  const { state } = useSession();

  // Nothing read from one server may be shown once the phone is paired with another.
  useEffect(() => {
    if (state.status === 'unpaired' || state.status === 'changed') queryClient.clear();
  }, [state.status]);

  if (state.status === 'loading') return null;
  // Each group sends the phone to the other one when its pairing state does not match.
  return (
    <ClosesKeyboardOnTap>
      <Stack screenOptions={{ headerShown: false }} />
    </ClosesKeyboardOnTap>
  );
}
