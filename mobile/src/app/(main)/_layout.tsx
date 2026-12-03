import { Redirect, Stack } from 'expo-router';
import { useTranslation } from 'react-i18next';

import { useSession } from '@/session/session';
import { fonts, useColors } from '@/theme';

export default function MainLayout() {
  const { t } = useTranslation();
  const colors = useColors();
  const { state } = useSession();

  // Removed from another device, or never paired: back to the welcome pages.
  if (state.status !== 'paired') return <Redirect href="/welcome" />;
  return (
    <Stack
      screenOptions={{
        headerStyle: { backgroundColor: colors.background },
        headerShadowVisible: false,
        headerTintColor: colors.accentText,
        headerTitleAlign: 'center',
        headerTitleStyle: { fontFamily: fonts.semibold, fontSize: 17, color: colors.text },
        headerBackButtonDisplayMode: 'minimal',
        contentStyle: { backgroundColor: colors.background },
      }}
    >
      <Stack.Screen name="(tabs)" options={{ headerShown: false }} />
      <Stack.Screen name="title/[mediaType]/[tmdbId]" options={{ title: '' }} />
      <Stack.Screen name="journal" options={{ title: t('journal.title') }} />
      <Stack.Screen name="setup" options={{ title: '' }} />
      <Stack.Screen name="connection/[service]" options={{ title: t('settings.connections') }} />
      <Stack.Screen name="general" options={{ title: t('settings.general') }} />
      <Stack.Screen name="devices" options={{ title: t('settings.devices') }} />
      <Stack.Screen name="server" options={{ title: t('settings.server') }} />
      <Stack.Screen name="about" options={{ title: t('settings.about') }} />
    </Stack>
  );
}
