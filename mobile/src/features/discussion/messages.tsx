import { useTranslation } from 'react-i18next';
import { ActivityIndicator, StyleSheet, Text, View } from 'react-native';

import { Icon } from '@/components/icons';
import { fonts, useColors } from '@/theme';

import type { ToolActivity } from './use-turn';

/** What the person wrote. */
export function UserBubble({ text }: { text: string }) {
  const colors = useColors();
  return (
    <View style={[styles.bubble, { backgroundColor: colors.accent }]}>
      <Text style={[styles.text, { color: colors.onAccent }]}>{text}</Text>
    </View>
  );
}

/** The answer of the agent. A model may mark a title with `**`: it is shown in bold. */
export function AssistantText({ text }: { text: string }) {
  const colors = useColors();
  const parts = text.split(/(\*\*[^*\n]+\*\*)/g);
  return (
    <Text style={[styles.text, { color: colors.text }]}>
      {parts.map((part, index) =>
        part.startsWith('**') && part.endsWith('**') && part.length > 4 ? (
          <Text key={index} style={styles.strong}>
            {part.slice(2, -2)}
          </Text>
        ) : (
          part
        ),
      )}
    </Text>
  );
}

const KNOWN_TOOLS = [
  'search_titles',
  'get_title',
  'check_library',
  'get_taste_profile',
  'get_watch_history',
  'propose_titles',
];

/** What the agent is doing, one line per tool it used so far. */
export function Activity({ tools }: { tools: ToolActivity[] }) {
  const { t } = useTranslation();
  const colors = useColors();
  if (tools.length === 0) return null;
  return (
    <View accessibilityLiveRegion="polite" style={styles.activity}>
      {tools.map((tool) => {
        const label = t(`discussion.tools.${KNOWN_TOOLS.includes(tool.name) ? tool.name : 'other'}`);
        return (
          <View key={tool.callId} style={styles.activityLine}>
            {tool.done ? (
              <Icon
                name={tool.ok ? 'tick' : 'cross'}
                color={tool.ok ? colors.success : colors.muted}
                size={18}
                strokeWidth={2.4}
              />
            ) : (
              <ActivityIndicator size="small" color={colors.accentText} style={styles.spinner} />
            )}
            <Text style={[tool.done ? styles.activityDone : styles.activityRunning, { color: tool.done ? colors.muted : colors.text }]}>
              {tool.done ? label : `${label}…`}
            </Text>
          </View>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  bubble: {
    alignSelf: 'flex-end',
    maxWidth: '85%',
    paddingVertical: 12,
    paddingHorizontal: 14,
    borderRadius: 16,
    borderBottomRightRadius: 4,
  },
  text: { fontFamily: fonts.regular, fontSize: 16, lineHeight: 22 },
  strong: { fontFamily: fonts.semibold },
  activity: { gap: 10 },
  activityLine: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  spinner: { width: 18, height: 18 },
  activityDone: { fontFamily: fonts.regular, fontSize: 14 },
  activityRunning: { fontFamily: fonts.semibold, fontSize: 14 },
});
