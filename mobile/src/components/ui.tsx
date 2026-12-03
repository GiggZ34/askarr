import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ActivityIndicator,
  Pressable,
  RefreshControl,
  ScrollView,
  StyleSheet,
  Switch,
  Text,
  TextInput,
  type TextInputProps,
  View,
} from 'react-native';

import { errorText } from '@/i18n';
import { radius, spacing, useColors } from '@/theme';

type Tone = 'info' | 'success' | 'error' | 'warning';

/** Scrolling page with the standard margins. */
export function Screen({
  children,
  refreshing,
  onRefresh,
}: {
  children: ReactNode;
  refreshing?: boolean;
  onRefresh?: () => void;
}) {
  const colors = useColors();
  return (
    <ScrollView
      style={{ backgroundColor: colors.background }}
      contentContainerStyle={styles.screen}
      contentInsetAdjustmentBehavior="automatic"
      keyboardShouldPersistTaps="handled"
      refreshControl={onRefresh ? <RefreshControl refreshing={refreshing ?? false} onRefresh={onRefresh} /> : undefined}
    >
      {children}
    </ScrollView>
  );
}

/** Titled group of rows or fields on a card. */
export function Section({ title, footer, children }: { title?: string; footer?: string; children: ReactNode }) {
  const colors = useColors();
  return (
    <View style={styles.section}>
      {title ? <Text style={[styles.sectionTitle, { color: colors.textSecondary }]}>{title.toUpperCase()}</Text> : null}
      <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>{children}</View>
      {footer ? <Text style={[styles.footer, { color: colors.textSecondary }]}>{footer}</Text> : null}
    </View>
  );
}

/** One line of a section: a label, an optional value, and a tap target when `onPress` is given. */
export function Row({
  label,
  value,
  detail,
  tone,
  onPress,
}: {
  label: string;
  value?: string;
  detail?: string;
  tone?: Tone;
  onPress?: () => void;
}) {
  const colors = useColors();
  const valueColor = tone ? toneColor(colors, tone) : colors.textSecondary;
  const content = (
    <View style={styles.row}>
      <View style={styles.rowText}>
        <Text style={[styles.rowLabel, { color: colors.text }]}>{label}</Text>
        {detail ? <Text style={[styles.rowDetail, { color: colors.textSecondary }]}>{detail}</Text> : null}
      </View>
      {value ? <Text style={[styles.rowValue, { color: valueColor }]}>{value}</Text> : null}
      {onPress ? <Text style={[styles.chevron, { color: colors.textSecondary }]}>›</Text> : null}
    </View>
  );
  if (!onPress) return content;
  return (
    <Pressable accessibilityRole="button" onPress={onPress} style={({ pressed }) => (pressed ? styles.pressed : null)}>
      {content}
    </Pressable>
  );
}

export function Divider() {
  const colors = useColors();
  return <View style={[styles.divider, { backgroundColor: colors.border }]} />;
}

export function Field({
  label,
  hint,
  error,
  ...input
}: TextInputProps & { label: string; hint?: string; error?: string }) {
  const colors = useColors();
  return (
    <View style={styles.field}>
      <Text style={[styles.fieldLabel, { color: colors.textSecondary }]}>{label}</Text>
      <TextInput
        accessibilityLabel={label}
        autoCapitalize="none"
        autoCorrect={false}
        placeholderTextColor={colors.textSecondary}
        {...input}
        style={[
          styles.input,
          { backgroundColor: colors.field, borderColor: error ? colors.danger : colors.border, color: colors.text },
        ]}
      />
      {error ? <Text style={[styles.hint, { color: colors.danger }]}>{error}</Text> : null}
      {hint && !error ? <Text style={[styles.hint, { color: colors.textSecondary }]}>{hint}</Text> : null}
    </View>
  );
}

export function Button({
  title,
  onPress,
  variant = 'primary',
  loading = false,
  disabled = false,
}: {
  title: string;
  onPress: () => void;
  variant?: 'primary' | 'secondary' | 'danger';
  loading?: boolean;
  disabled?: boolean;
}) {
  const colors = useColors();
  const inactive = disabled || loading;
  const background = variant === 'primary' ? colors.accent : 'transparent';
  const foreground = variant === 'primary' ? colors.onAccent : variant === 'danger' ? colors.danger : colors.accent;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled: inactive, busy: loading }}
      disabled={inactive}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        { backgroundColor: background, borderColor: variant === 'primary' ? colors.accent : colors.border },
        (pressed || inactive) && styles.pressed,
      ]}
    >
      {loading ? <ActivityIndicator color={foreground} /> : <Text style={[styles.buttonText, { color: foreground }]}>{title}</Text>}
    </Pressable>
  );
}

/** Buttons side by side, sharing the width. */
export function ButtonRow({ children }: { children: ReactNode }) {
  return <View style={styles.buttonRow}>{children}</View>;
}

function toneColor(colors: ReturnType<typeof useColors>, tone: Tone): string {
  return { info: colors.textSecondary, success: colors.success, error: colors.danger, warning: colors.warning }[tone];
}

/** Short message about what just happened or what is expected. */
export function Notice({ tone = 'info', children }: { tone?: Tone; children: string }) {
  const colors = useColors();
  return (
    <View
      accessibilityRole={tone === 'error' ? 'alert' : 'text'}
      style={[styles.notice, { borderColor: toneColor(colors, tone), backgroundColor: colors.surface }]}
    >
      <Text style={[styles.noticeText, { color: tone === 'info' ? colors.text : toneColor(colors, tone) }]}>{children}</Text>
    </View>
  );
}

export function Paragraph({ children }: { children: string }) {
  const colors = useColors();
  return <Text style={[styles.paragraph, { color: colors.textSecondary }]}>{children}</Text>;
}

export type ChoiceOption<T> = { value: T; label: string; detail?: string };

/** Pick one among a short list read from a service. */
export function Choice<T extends string | number>({
  label,
  options,
  selected,
  onSelect,
}: {
  label: string;
  options: ChoiceOption<T>[];
  selected: T | null | undefined;
  onSelect: (value: T) => void;
}) {
  const colors = useColors();
  return (
    <View style={styles.field} accessibilityRole="radiogroup" accessibilityLabel={label}>
      <Text style={[styles.fieldLabel, { color: colors.textSecondary }]}>{label}</Text>
      <View style={[styles.choices, { borderColor: colors.border }]}>
        {options.map((option, index) => {
          const checked = option.value === selected;
          return (
            <Pressable
              key={String(option.value)}
              accessibilityRole="radio"
              accessibilityState={{ checked }}
              onPress={() => onSelect(option.value)}
              style={({ pressed }) => [
                styles.choice,
                index > 0 && { borderTopWidth: StyleSheet.hairlineWidth, borderTopColor: colors.border },
                pressed && styles.pressed,
              ]}
            >
              <View style={styles.rowText}>
                <Text style={[styles.rowLabel, { color: colors.text }]}>{option.label}</Text>
                {option.detail ? <Text style={[styles.rowDetail, { color: colors.textSecondary }]}>{option.detail}</Text> : null}
              </View>
              <Text style={[styles.check, { color: colors.accent }]}>{checked ? '✓' : ''}</Text>
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

export function Toggle({ label, value, onChange }: { label: string; value: boolean; onChange: (value: boolean) => void }) {
  const colors = useColors();
  return (
    <View style={styles.row}>
      <Text style={[styles.rowLabel, styles.rowText, { color: colors.text }]}>{label}</Text>
      <Switch accessibilityLabel={label} value={value} onValueChange={onChange} />
    </View>
  );
}

/** Waiting state of a page. */
export function Loading() {
  return (
    <View style={styles.centered}>
      <ActivityIndicator />
    </View>
  );
}

/** Failure of a page to load, with a way to try again. */
export function LoadError({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <View style={styles.loadError}>
      <Notice tone="error">{errorText(t, error)}</Notice>
      <Button title={t('common.retry')} variant="secondary" onPress={onRetry} />
    </View>
  );
}

const styles = StyleSheet.create({
  screen: { padding: spacing.l, gap: spacing.l, paddingBottom: spacing.xl * 2 },
  section: { gap: spacing.s },
  sectionTitle: { fontSize: 12, fontWeight: '600', letterSpacing: 0.4, marginLeft: spacing.xs },
  card: { borderRadius: radius, borderWidth: StyleSheet.hairlineWidth, padding: spacing.l, gap: spacing.m },
  footer: { fontSize: 13, lineHeight: 18, marginHorizontal: spacing.xs },
  row: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 28 },
  rowText: { flex: 1, gap: 2 },
  rowLabel: { fontSize: 16 },
  rowDetail: { fontSize: 13, lineHeight: 18 },
  rowValue: { fontSize: 15, flexShrink: 1, textAlign: 'right' },
  chevron: { fontSize: 22, lineHeight: 24 },
  divider: { height: StyleSheet.hairlineWidth },
  field: { gap: spacing.xs },
  fieldLabel: { fontSize: 13, fontWeight: '500' },
  input: { borderWidth: 1, borderRadius: 10, paddingHorizontal: spacing.m, paddingVertical: 10, fontSize: 16 },
  hint: { fontSize: 13, lineHeight: 18 },
  button: {
    flexGrow: 1,
    flexBasis: 0,
    minHeight: 46,
    borderRadius: 10,
    borderWidth: 1,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: spacing.l,
  },
  buttonText: { fontSize: 16, fontWeight: '600' },
  buttonRow: { flexDirection: 'row', gap: spacing.m },
  pressed: { opacity: 0.55 },
  notice: { borderLeftWidth: 3, borderRadius: 8, padding: spacing.m },
  noticeText: { fontSize: 14, lineHeight: 20 },
  paragraph: { fontSize: 15, lineHeight: 21 },
  choices: { borderWidth: 1, borderRadius: 10, overflow: 'hidden' },
  choice: { flexDirection: 'row', alignItems: 'center', paddingHorizontal: spacing.m, paddingVertical: 10, gap: spacing.m },
  check: { fontSize: 17, width: 18, textAlign: 'center' },
  centered: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: spacing.xl },
  loadError: { padding: spacing.l, gap: spacing.m },
});
