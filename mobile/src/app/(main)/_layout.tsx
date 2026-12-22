import { Redirect, Stack } from 'expo-router';
import { useTranslation } from 'react-i18next';

import { ServerChanged } from '@/components/ui';
import { CurrentConversationProvider } from '@/features/discussion/current';
import { useSession } from '@/session/session';
import { fonts, useColors } from '@/theme';

export default function MainLayout() {
  const { t } = useTranslation();
  const colors = useColors();
  const { state } = useSession();

  // The paired address leads to another server: nothing more is asked of it.
  if (state.status === 'changed') return <ServerChanged />;
  // Removed from another device, or never paired: back to the welcome pages.
  if (state.status !== 'paired') return <Redirect href="/welcome" />;
  return (
    <CurrentConversationProvider>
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
      {/* The page of a title runs under the status bar and draws its own back button. */}
      <Stack.Screen name="title/[mediaType]/[tmdbId]" options={{ headerShown: false }} />
      {/* The review interview draws its own bar, like the discussion. */}
      <Stack.Screen name="review-interview" options={{ headerShown: false }} />
      <Stack.Screen name="season" options={{ title: '' }} />
      <Stack.Screen name="episode" options={{ title: '' }} />
      <Stack.Screen name="library/[type]" options={{ title: '' }} />
      <Stack.Screen name="shelf/[shelf]" options={{ title: '' }} />
      <Stack.Screen name="journal" options={{ title: t('journal.title') }} />
      <Stack.Screen name="sharing" options={{ title: t('sharing.title') }} />
      <Stack.Screen name="history" options={{ title: t('history.title') }} />
      <Stack.Screen name="models" options={{ title: t('models.title') }} />
      <Stack.Screen name="provider/claude" options={{ title: t('provider.claude') }} />
      <Stack.Screen name="provider/openai" options={{ title: t('provider.openai') }} />
      <Stack.Screen name="provider/openrouter" options={{ title: t('provider.openrouter') }} />
      <Stack.Screen name="provider/openrouter-models" options={{ title: t('openrouter.addTitle') }} />
      <Stack.Screen name="setup" options={{ title: '' }} />
      <Stack.Screen name="connection/[service]" options={{ title: t('settings.connections') }} />
      <Stack.Screen name="general" options={{ title: t('settings.general') }} />
      <Stack.Screen name="devices" options={{ title: t('settings.devices') }} />
      <Stack.Screen name="profiles" options={{ title: t('profiles.title') }} />
      <Stack.Screen name="name" options={{ title: t('profiles.nameTitle') }} />
      <Stack.Screen name="invite" options={{ title: t('profiles.add') }} />
      <Stack.Screen name="link-jellyfin" options={{ title: t('linkJellyfin.title') }} />
      <Stack.Screen name="preferences" options={{ title: t('preferences.title') }} />
      <Stack.Screen name="subscriptions" options={{ title: t('streaming.title') }} />
      <Stack.Screen name="letterboxd" options={{ title: t('letterboxd.title') }} />
      <Stack.Screen name="streaming-country" options={{ title: t('streaming.countryTitle') }} />
      <Stack.Screen name="server" options={{ title: t('settings.server') }} />
      <Stack.Screen name="address" options={{ title: t('address.title') }} />
      <Stack.Screen name="about" options={{ title: t('settings.about') }} />
    </Stack>
    </CurrentConversationProvider>
  );
}
