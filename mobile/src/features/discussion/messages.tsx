import { useTranslation } from 'react-i18next';
import { ActivityIndicator, StyleSheet, Text, View } from 'react-native';

import { Icon } from '@/components/icons';
import { fonts, useColors } from '@/theme';

import { type Named, splitMentions } from './mentions';
import { toolLines } from './tool-lines';
import type { ToolActivity } from './use-turn';

/** The first letter of a name in a disc: who someone is, at a glance. */
export function Initial({ name, size, onTint = false }: { name: string; size: number; onTint?: boolean }) {
  const colors = useColors();
  return (
    <View
      aria-hidden
      style={[
        styles.initial,
        // On a tinted row or chip, the disc takes the colour of the card to stay visible.
        { width: size, height: size, borderRadius: size / 2, backgroundColor: onTint ? colors.surface : colors.divider },
      ]}
    >
      <Text style={[styles.initialText, { color: colors.accentText, fontSize: size / 2 - 2 }]}>
        {name.trim().charAt(0).toUpperCase()}
      </Text>
    </View>
  );
}

/** A message with the people it mentions set apart. */
function Mentions({ text, people }: { text: string; people: Named[] }) {
  return splitMentions(text, people).map((part, index) =>
    part.mention ? (
      <Text key={index} style={styles.strong}>
        {part.text}
      </Text>
    ) : (
      part.text
    ),
  );
}

/** What the person wrote. */
export function UserBubble({ text, people = [] }: { text: string; people?: Named[] }) {
  const colors = useColors();
  return (
    <View style={[styles.bubble, styles.mine, { backgroundColor: colors.accent }]}>
      <Text style={[styles.text, { color: colors.onAccent }]}>
        <Mentions text={text} people={people} />
      </Text>
    </View>
  );
}

/** What someone else wrote in a conversation shared with them. */
export function OtherBubble({ name, text, people = [] }: { name: string; text: string; people?: Named[] }) {
  const colors = useColors();
  return (
    <View style={styles.other}>
      <View style={styles.author}>
        <Initial name={name} size={20} />
        <Text style={[styles.authorName, { color: colors.muted }]}>{name}</Text>
      </View>
      <View style={[styles.bubble, styles.theirs, { backgroundColor: colors.surface, borderColor: colors.border }]}>
        <Text style={[styles.text, { color: colors.text }]}>
          <Mentions text={text} people={people} />
        </Text>
      </View>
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
  'get_season',
  'check_library',
  'get_taste_profile',
  'get_watch_history',
  'get_followed_reviews',
  'search_reviews',
  'propose_titles',
];

/** What the agent is doing: one line per tool it used so far, with how many times. */
export function Activity({ tools }: { tools: ToolActivity[] }) {
  const { t } = useTranslation();
  const colors = useColors();
  if (tools.length === 0) return null;
  return (
    <View accessibilityLiveRegion="polite" style={styles.activity}>
      {toolLines(tools).map((line) => {
        const name = t(`discussion.tools.${KNOWN_TOOLS.includes(line.name) ? line.name : 'other'}`);
        const label = line.count > 1 ? t('discussion.toolCount', { name, count: line.count }) : name;
        const running = line.state === 'running';
        return (
          <View key={line.key} style={styles.activityLine}>
            {running ? (
              <ActivityIndicator size="small" color={colors.accentText} style={styles.spinner} />
            ) : (
              <Icon
                name={line.state === 'done' ? 'tick' : 'cross'}
                color={line.state === 'done' ? colors.success : colors.muted}
                size={18}
                strokeWidth={2.4}
              />
            )}
            <Text style={[running ? styles.activityRunning : styles.activityDone, { color: running ? colors.text : colors.muted }]}>
              {running ? `${label}…` : label}
            </Text>
          </View>
        );
      })}
    </View>
  );
}

const styles = StyleSheet.create({
  bubble: { maxWidth: '85%', paddingVertical: 12, paddingHorizontal: 14, borderRadius: 16 },
  mine: { alignSelf: 'flex-end', borderBottomRightRadius: 4 },
  theirs: { alignSelf: 'flex-start', borderWidth: 1, borderBottomLeftRadius: 4 },
  other: { gap: 6 },
  author: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  authorName: { fontFamily: fonts.semibold, fontSize: 13 },
  initial: { alignItems: 'center', justifyContent: 'center' },
  initialText: { fontFamily: fonts.semibold },
  text: { fontFamily: fonts.regular, fontSize: 16, lineHeight: 22 },
  strong: { fontFamily: fonts.semibold },
  activity: { gap: 10 },
  activityLine: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  spinner: { width: 18, height: 18 },
  activityDone: { fontFamily: fonts.regular, fontSize: 14 },
  activityRunning: { fontFamily: fonts.semibold, fontSize: 14 },
});
