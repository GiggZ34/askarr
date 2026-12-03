import { Redirect } from 'expo-router';
import { Tabs } from 'expo-router/js-tabs';
import { useTranslation } from 'react-i18next';

import { Icon, type IconName } from '@/components/icons';
import { useSession } from '@/session/session';
import { fonts, useColors } from '@/theme';

export default function TabsLayout() {
  const { t } = useTranslation();
  const colors = useColors();
  const { state } = useSession();
  const tabIcon = (name: IconName) => {
    const TabIcon = ({ focused }: { focused: boolean }) => (
      <Icon name={name} color={focused ? colors.accentText : colors.muted} size={22} strokeWidth={focused ? 2.4 : 2} />
    );
    return TabIcon;
  };

  // Just paired: the connection assistant comes first.
  if (state.status === 'paired' && state.fresh) return <Redirect href="/setup" />;
  return (
    <Tabs
      screenOptions={{
        headerShown: false,
        tabBarActiveTintColor: colors.accentText,
        tabBarInactiveTintColor: colors.muted,
        tabBarStyle: { backgroundColor: colors.surface, borderTopColor: colors.border },
        tabBarLabelStyle: { fontFamily: fonts.semibold, fontSize: 11 },
        sceneStyle: { backgroundColor: colors.background },
      }}
    >
      <Tabs.Screen name="index" options={{ title: t('tabs.discussion'), tabBarIcon: tabIcon('chat') }} />
      <Tabs.Screen name="search" options={{ title: t('tabs.search'), tabBarIcon: tabIcon('search') }} />
      <Tabs.Screen name="library" options={{ title: t('tabs.library'), tabBarIcon: tabIcon('shelf') }} />
      <Tabs.Screen name="settings"options={{ title: t('tabs.settings'), tabBarIcon: tabIcon('sliders') }} />
    </Tabs>
  );
}
