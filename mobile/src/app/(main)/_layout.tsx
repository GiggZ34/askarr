import { Stack } from 'expo-router';
import { useTranslation } from 'react-i18next';

export default function MainLayout() {
  const { t } = useTranslation();
  return (
    <Stack screenOptions={{ headerBackButtonDisplayMode: 'minimal' }}>
      <Stack.Screen name="index" options={{ title: t('settings.title'), headerLargeTitleEnabled: true }} />
      <Stack.Screen name="setup" options={{ title: t('setup.title') }} />
      <Stack.Screen name="connection/[service]" options={{ title: t('settings.connections') }} />
      <Stack.Screen name="general" options={{ title: t('settings.general') }} />
      <Stack.Screen name="devices" options={{ title: t('settings.devices') }} />
      <Stack.Screen name="server" options={{ title: t('settings.server') }} />
      <Stack.Screen name="about" options={{ title: t('settings.about') }} />
    </Stack>
  );
}
