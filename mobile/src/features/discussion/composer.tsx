import { useTranslation } from 'react-i18next';
import { Pressable, StyleSheet, Text, TextInput, View } from 'react-native';

import { Icon } from '@/components/icons';
import { DictationProblemText, Listening, MicButton } from '@/features/dictation/mic';
import { useDictation } from '@/features/dictation/use-dictation';
import { fonts, useColors } from '@/theme';

import { matching, mentionQuery, type Named, withMention } from './mentions';
import { Initial } from './messages';

/** Longest message the server accepts. */
const MAX_MESSAGE_CHARS = 4000;

/**
 * Where the person writes: one rounded block, the text on top, the model, the microphone
 * and the send button under it. While an answer is being written, the field gives way to
 * the button that stops it.
 */
export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  answering,
  placeholder,
  model,
  onPickModel,
  people,
}: {
  value: string;
  onChange: (value: string) => void;
  onSend: () => void;
  onStop: () => void;
  answering: boolean;
  placeholder: string;
  /** Name of the model that answers, when it is known. */
  model?: string;
  /** Opens the choice of the model. Absent once the conversation has started: it keeps its model. */
  onPickModel?: () => void;
  /** The people an `@` can mention. Absent where nobody can be invited. */
  people?: Named[];
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const empty = value.trim() === '';
  const dictation = useDictation({ value, onChange, maxLength: MAX_MESSAGE_CHARS });
  const { listening } = dictation;
  // What is typed after an "@" picks among the people of the household.
  const typed = people && !answering && !listening ? mentionQuery(value) : null;
  const offered = typed === null || !people ? [] : matching(people, typed);
  return (
    <View style={styles.whole}>
      {offered.length > 0 ? (
        <View
          accessibilityLabel={t('discussion.mentionList')}
          style={[styles.people, { backgroundColor: colors.surface, borderColor: colors.border }]}
        >
          {offered.map((person, index) => (
            <Pressable
              key={person.id}
              accessibilityRole="button"
              accessibilityLabel={t('discussion.mention', { name: person.name })}
              onPress={() => onChange(withMention(value, person.name))}
              style={({ pressed }) => [
                styles.person,
                index === 0 && { backgroundColor: colors.divider },
                pressed && styles.pressed,
              ]}
            >
              <Initial name={person.name} size={32} onTint={index === 0} />
              <Text style={[styles.personName, { color: colors.text }]}>{person.name}</Text>
            </Pressable>
          ))}
        </View>
      ) : null}
      <View style={[styles.box, { backgroundColor: colors.field, borderColor: colors.border }]}>
      {answering ? (
        <Text style={[styles.answering, { color: colors.faint }]}>{t('discussion.answering')}</Text>
      ) : (
        <TextInput
          accessibilityLabel={placeholder}
          placeholder={placeholder}
          placeholderTextColor={colors.faint}
          value={value}
          onChangeText={onChange}
          multiline
          maxLength={MAX_MESSAGE_CHARS}
          // What is heard is written here: typing at the same time would be lost.
          editable={!listening}
          style={[styles.input, { color: colors.text }]}
        />
      )}
      <DictationProblemText dictation={dictation} />
      <View style={styles.bar}>
        {model ? (
          <Pressable
            accessibilityRole={onPickModel ? 'button' : 'text'}
            accessibilityLabel={t(onPickModel ? 'discussion.modelChange' : 'discussion.modelFixed', { model })}
            disabled={!onPickModel}
            onPress={onPickModel}
            style={({ pressed }) => [styles.pill, { backgroundColor: colors.divider }, pressed && styles.pressed]}
          >
            <Text numberOfLines={1} style={[styles.pillText, { color: onPickModel ? colors.text : colors.muted }]}>
              {model}
            </Text>
          </Pressable>
        ) : null}
        <View style={styles.space} />
        {listening ? <Listening seconds={dictation.seconds} /> : null}
        {answering ? null : <MicButton dictation={dictation} />}
        {answering ? (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('discussion.stop')}
            onPress={onStop}
            style={({ pressed }) => [
              styles.button,
              styles.stop,
              { backgroundColor: colors.surface, borderColor: colors.border },
              pressed && styles.pressed,
            ]}
          >
            <View style={[styles.stopMark, { backgroundColor: colors.accentText }]} />
          </Pressable>
        ) : (
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('discussion.send')}
            accessibilityState={{ disabled: empty || listening }}
            disabled={empty || listening}
            onPress={onSend}
            style={({ pressed }) => [
              styles.button,
              { backgroundColor: colors.accent },
              (pressed || empty || listening) && styles.pressed,
            ]}
          >
            <Icon name="send" color={colors.onAccent} size={20} strokeWidth={2.4} />
          </Pressable>
        )}
      </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  whole: { gap: 8 },
  people: { borderWidth: 1, borderRadius: 16, padding: 6, gap: 2 },
  person: { flexDirection: 'row', alignItems: 'center', gap: 12, minHeight: 52, paddingHorizontal: 12, borderRadius: 10 },
  personName: { fontFamily: fonts.semibold, fontSize: 16 },
  box: { borderWidth: 1, borderRadius: 24, paddingTop: 6, paddingBottom: 8, paddingHorizontal: 8, gap: 4 },
  input: {
    minHeight: 44,
    maxHeight: 120,
    paddingTop: 10,
    paddingBottom: 6,
    paddingHorizontal: 10,
    fontFamily: fonts.regular,
    fontSize: 16,
    lineHeight: 22,
  },
  answering: { minHeight: 44, paddingTop: 10, paddingHorizontal: 10, fontFamily: fonts.regular, fontSize: 16, lineHeight: 22 },
  bar: { flexDirection: 'row', alignItems: 'center', gap: 8 },
  pill: { flexShrink: 1, height: 40, borderRadius: 20, paddingHorizontal: 16, justifyContent: 'center' },
  pillText: { fontFamily: fonts.semibold, fontSize: 15 },
  space: { flex: 1 },
  button: { width: 40, height: 40, borderRadius: 20, alignItems: 'center', justifyContent: 'center' },
  stop: { borderWidth: 1 },
  stopMark: { width: 12, height: 12, borderRadius: 2 },
  pressed: { opacity: 0.55 },
});
