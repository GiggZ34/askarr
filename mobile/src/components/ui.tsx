import { useRouter } from 'expo-router';
import { type ComponentRef, type ReactNode, type RefObject, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ActivityIndicator,
  FlatList,
  Keyboard,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  RefreshControl,
  ScrollView,
  type StyleProp,
  StyleSheet,
  Switch,
  Text,
  TextInput,
  type TextInputProps,
  View,
  type ViewStyle,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { ApiError, SERVER_UNREACHABLE } from '@/api/client';
import { usePairAgain } from '@/features/access/pair-again';
import { errorText } from '@/i18n';
import { useSession } from '@/session/session';
import { type Colors, fonts, radius, spacing, useColors } from '@/theme';

import { Icon, type IconName } from './icons';

export type Tone = 'info' | 'success' | 'warning' | 'error';

function toneColor(colors: Colors, tone: Tone): string {
  return { info: colors.muted, success: colors.success, warning: colors.warning, error: colors.danger }[tone];
}

/** Room left under the last thing of a page. */
const SCREEN_END = spacing.xl * 2;

/**
 * Scrolling page with the standard margins.
 *
 * `inset` is for pages without a navigation bar: it keeps the content below the status
 * bar. `footer` stays at the bottom of the screen while the rest scrolls.
 */
export function Screen({
  children,
  inset = false,
  footer,
  refreshing,
  onRefresh,
}: {
  children: ReactNode;
  inset?: boolean;
  footer?: ReactNode;
  refreshing?: boolean;
  onRefresh?: () => void;
}) {
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const scroll = useRef<Page>(null);
  const offset = useRef(0);
  useFocusedFieldInView(scroll, offset);
  const page = useRef<ComponentRef<typeof View>>(null);
  const keyboard = useKeyboardOver(page);
  return (
    <AboveKeyboard style={{ backgroundColor: colors.background }}>
      <View ref={page} style={styles.flex} collapsable={false}>
        <ScrollView
          ref={scroll}
          style={styles.flex}
          onScroll={(event) => {
            offset.current = event.nativeEvent.contentOffset.y;
          }}
          scrollEventThrottle={32}
          contentContainerStyle={[
            styles.screen,
            inset && { paddingTop: insets.top + spacing.xl },
            // Android draws the page under its navigation bar: the end of the page clears it.
            Platform.OS === 'android' && { paddingBottom: SCREEN_END + insets.bottom },
          ]}
          // With `inset` the top margin is set here; letting iOS add its own would double it.
          contentInsetAdjustmentBehavior={inset ? 'never' : 'automatic'}
          // iOS: the end of the page can be scrolled above the keyboard.
          automaticallyAdjustKeyboardInsets
          keyboardShouldPersistTaps="handled"
          refreshControl={
            onRefresh ? (
              <RefreshControl refreshing={refreshing ?? false} onRefresh={onRefresh} tintColor={colors.muted} />
            ) : undefined
          }
        >
          {children}
        </ScrollView>
        {footer ? (
          <View
            style={[styles.footerBar, { paddingBottom: keyboard > 0 ? keyboard + spacing.m : insets.bottom + spacing.l }]}
          >
            {footer}
          </View>
        ) : null}
      </View>
    </AboveKeyboard>
  );
}

type Page = ComponentRef<typeof ScrollView>;

/** Room kept between the field being typed in, with its hint, and the keyboard. */
const FIELD_ROOM = 48;

/**
 * Android: once the keyboard is open, brings the field being typed in wholly above it.
 * The page already ends above the keyboard, but nothing scrolls it to the field. iOS
 * does this itself.
 */
function useFocusedFieldInView(scroll: RefObject<Page | null>, offset: RefObject<number>) {
  useEffect(() => {
    if (Platform.OS !== 'android') return undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const shown = Keyboard.addListener('keyboardDidShow', () => {
      // After the page has taken its new height.
      timer = setTimeout(() => {
        const field = TextInput.State.currentlyFocusedInput();
        const page = scroll.current;
        if (!field || !page) return;
        page.measureInWindow((_x, pageTop, _width, pageHeight) => {
          field.measureInWindow((_fieldX, fieldTop, _fieldWidth, fieldHeight) => {
            const hidden = fieldTop + fieldHeight + FIELD_ROOM - (pageTop + pageHeight);
            if (hidden > 0) page.scrollTo({ y: offset.current + hidden, animated: true });
          });
        });
      }, 80);
    });
    return () => {
      shown.remove();
      clearTimeout(timer);
    };
  }, [scroll, offset]);
}

/**
 * iOS: how far the keyboard rises over the bottom of `page`, 0 while it is closed. A
 * scroll view makes room for the keyboard itself; what sits under it, such as the button
 * of a page, would stay hidden. Android: the page already ends above the keyboard.
 */
function useKeyboardOver(page: RefObject<ComponentRef<typeof View> | null>): number {
  const [over, setOver] = useState(0);
  useEffect(() => {
    if (Platform.OS !== 'ios') return undefined;
    const shown = Keyboard.addListener('keyboardWillShow', (event) => {
      page.current?.measureInWindow((_x, top, _width, height) => {
        Keyboard.scheduleLayoutAnimation(event);
        setOver(Math.max(0, top + height - event.endCoordinates.screenY));
      });
    });
    const hidden = Keyboard.addListener('keyboardWillHide', (event) => {
      Keyboard.scheduleLayoutAnimation(event);
      setOver(0);
    });
    return () => {
      shown.remove();
      hidden.remove();
    };
  }, [page]);
  return over;
}

/**
 * Closes the keyboard on a tap that nothing else takes: a title, a margin, the space
 * around a field. A list already closes it on a tap of its own background; outside of
 * the lists nothing did. Buttons, fields and lists take their taps first, so that
 * pressing one of them leaves the keyboard as it is.
 */
export function ClosesKeyboardOnTap({ children }: { children: ReactNode }) {
  return (
    <View
      style={styles.flex}
      // A field being typed in, whether the keyboard on screen or one plugged in.
      onStartShouldSetResponder={() => TextInput.State.currentlyFocusedInput() != null}
      onResponderRelease={() => Keyboard.dismiss()}
    >
      {children}
    </View>
  );
}

/**
 * Fills the screen and, on Android, ends above the keyboard: there the window no longer
 * shrinks when the keyboard opens, so what is at the bottom would stay under it. On iOS
 * the scroll views make room for the keyboard themselves.
 */
export function AboveKeyboard({ children, style }: { children: ReactNode; style?: StyleProp<ViewStyle> }) {
  return (
    <KeyboardAvoidingView style={[styles.flex, style]} behavior={Platform.OS === 'android' ? 'padding' : undefined}>
      {children}
    </KeyboardAvoidingView>
  );
}

/** Title of a page that has no navigation bar. */
export function Title({ children, size = 30 }: { children: string; size?: 28 | 30 | 34 }) {
  const colors = useColors();
  return (
    <Text accessibilityRole="header" style={[styles.title, { color: colors.text, fontSize: size, lineHeight: size + 6 }]}>
      {children}
    </Text>
  );
}

/**
 * A page whose middle is a long list of rows on one card, under `title`: only the rows
 * on screen are drawn, where a `Screen` would draw them all. `header` and `footer` hold
 * what comes before and after; `empty` takes the card's place when there is no row.
 */
export function ListScreen<T>({
  data,
  keyOf,
  renderRow,
  header,
  title,
  empty,
  footer,
}: {
  data: T[];
  keyOf: (item: T) => string;
  renderRow: (item: T) => ReactNode;
  header?: ReactNode;
  title?: string;
  empty?: ReactNode;
  footer?: ReactNode;
}) {
  const colors = useColors();
  const insets = useSafeAreaInsets();
  const last = data.length - 1;
  return (
    <AboveKeyboard style={{ backgroundColor: colors.background }}>
      <FlatList
        data={data}
        keyExtractor={keyOf}
        contentContainerStyle={[
          styles.listScreen,
          Platform.OS === 'android' && { paddingBottom: SCREEN_END + insets.bottom },
        ]}
        contentInsetAdjustmentBehavior="automatic"
        automaticallyAdjustKeyboardInsets
        keyboardShouldPersistTaps="handled"
        keyboardDismissMode="on-drag"
        ListHeaderComponent={
          <View style={styles.listHeader}>
            {header}
            <View style={styles.section}>
              {title ? <Text style={[styles.sectionTitle, { color: colors.muted }]}>{title.toUpperCase()}</Text> : null}
              {data.length === 0 && empty ? (
                <View style={[styles.card, styles.cardRows, { backgroundColor: colors.surface, borderColor: colors.border }]}>
                  {empty}
                </View>
              ) : null}
            </View>
          </View>
        }
        renderItem={({ item, index }) => (
          <View
            style={[
              styles.listRow,
              { backgroundColor: colors.surface, borderColor: colors.border },
              index === 0 && styles.listFirst,
              index === last && styles.listLast,
            ]}
          >
            {index > 0 ? <Divider /> : null}
            {renderRow(item)}
          </View>
        )}
        ListFooterComponent={footer ? <View style={styles.listFooter}>{footer}</View> : undefined}
      />
    </AboveKeyboard>
  );
}

/**
 * Titled group on a card. `rows` is for a list of `Row`s separated by `Divider`s;
 * without it the card holds a form, with its own padding and spacing.
 */
export function Section({
  title,
  footer,
  rows = false,
  children,
}: {
  title?: string;
  footer?: string;
  rows?: boolean;
  children: ReactNode;
}) {
  const colors = useColors();
  return (
    <View style={styles.section}>
      {title ? <Text style={[styles.sectionTitle, { color: colors.muted }]}>{title.toUpperCase()}</Text> : null}
      <View
        style={[styles.card, rows ? styles.cardRows : styles.cardForm, { backgroundColor: colors.surface, borderColor: colors.border }]}
      >
        {children}
      </View>
      {footer ? <Text style={[styles.hint, styles.sectionFooter, { color: colors.muted }]}>{footer}</Text> : null}
    </View>
  );
}

/** Marker in front of a status word, so the state is not told by colour alone. */
function StatusMark({ tone }: { tone: Tone }) {
  const colors = useColors();
  const color = toneColor(colors, tone);
  if (tone === 'error') return <Icon name="cross" color={color} size={14} strokeWidth={3} />;
  if (tone === 'warning') return <View style={[styles.statusRing, { borderColor: color }]} />;
  if (tone === 'success') return <View style={[styles.statusDot, { backgroundColor: color }]} />;
  return null;
}

/** One line of a list: a label, an optional value or status, and a tap target when `onPress` is given. */
export function Row({
  label,
  detail,
  value,
  status,
  icon,
  mono = false,
  tone,
  onPress,
}: {
  label: string;
  /** An action rather than a setting: the label in the accent colour, or in red. */
  tone?: 'accent' | 'danger';
  detail?: string;
  value?: string;
  /** Colours the value and puts a status marker in front of it. */
  status?: Tone;
  icon?: IconName;
  /** Shows the detail in the monospaced font: addresses, paths. */
  mono?: boolean;
  onPress?: () => void;
}) {
  const colors = useColors();
  const content = (
    <View style={styles.row}>
      {icon ? <Icon name={icon} color={colors.muted} size={22} /> : null}
      <View style={styles.rowText}>
        <Text
          style={[
            styles.rowLabel,
            tone ? styles.rowAction : null,
            { color: tone === 'danger' ? colors.danger : tone === 'accent' ? colors.accentText : colors.text },
          ]}
        >
          {label}
        </Text>
        {detail ? (
          <Text style={[mono ? styles.rowDetailMono : styles.rowDetail, { color: colors.muted }]}>{detail}</Text>
        ) : null}
      </View>
      {status ? <StatusMark tone={status} /> : null}
      {value ? (
        <Text style={[styles.rowValue, { color: status ? toneColor(colors, status) : colors.muted }]}>{value}</Text>
      ) : null}
      {onPress && !tone ? <Icon name="chevronRight" color={colors.faint} size={16} strokeWidth={2.4} /> : null}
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
  return <View style={[styles.divider, { backgroundColor: colors.divider }]} />;
}

export function Field({
  label,
  hint,
  error,
  mono = false,
  ...input
}: TextInputProps & { label: string; hint?: string; error?: string; mono?: boolean }) {
  const colors = useColors();
  return (
    <View style={styles.field}>
      <Text style={[styles.fieldLabel, { color: colors.muted }]}>{label}</Text>
      <TextInput
        accessibilityLabel={label}
        autoCapitalize="none"
        autoCorrect={false}
        placeholderTextColor={colors.faint}
        {...input}
        style={[
          styles.input,
          mono && styles.inputMono,
          { backgroundColor: colors.field, borderColor: error ? colors.danger : colors.border, color: colors.text },
        ]}
      />
      {error ? <Text style={[styles.hint, { color: colors.danger }]}>{error}</Text> : null}
      {hint && !error ? <Text style={[styles.hint, { color: colors.muted }]}>{hint}</Text> : null}
    </View>
  );
}

type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'dangerGhost';

export function Button({
  title,
  onPress,
  variant = 'primary',
  loading = false,
  disabled = false,
  weight = 1,
  icon,
}: {
  title: string;
  onPress: () => void;
  variant?: ButtonVariant;
  /** Drawn in front of the title. */
  icon?: IconName;
  loading?: boolean;
  disabled?: boolean;
  /** Share of the width in a `ButtonRow`: the main action may take twice the room. */
  weight?: number;
}) {
  const colors = useColors();
  const inactive = disabled || loading;
  const look = {
    primary: { background: colors.accent, border: colors.accent, text: colors.onAccent },
    secondary: { background: colors.surface, border: colors.border, text: colors.accentText },
    ghost: { background: 'transparent', border: 'transparent', text: colors.muted },
    danger: { background: colors.surface, border: colors.border, text: colors.danger },
    dangerGhost: { background: 'transparent', border: 'transparent', text: colors.danger },
  }[variant];
  const plain = variant === 'ghost' || variant === 'dangerGhost';
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ disabled: inactive, busy: loading }}
      disabled={inactive}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        { flexGrow: weight, backgroundColor: look.background, borderColor: look.border },
        (pressed || inactive) && styles.pressed,
      ]}
    >
      {loading ? (
        <ActivityIndicator color={look.text} />
      ) : (
        <View style={styles.buttonContent}>
          {icon ? <Icon name={icon} color={look.text} size={18} strokeWidth={2.4} /> : null}
          <Text style={[plain ? styles.buttonTextGhost : styles.buttonText, { color: look.text }]}>{title}</Text>
        </View>
      )}
    </Pressable>
  );
}

/** Buttons side by side, sharing the width. */
export function ButtonRow({ children }: { children: ReactNode }) {
  return <View style={styles.buttonRow}>{children}</View>;
}

/** "Show more" under a list read page after page, while the server has more. */
export function MoreButton({
  list,
}: {
  list: { hasNextPage: boolean; isFetchingNextPage: boolean; fetchNextPage: () => unknown };
}) {
  const { t } = useTranslation();
  if (!list.hasNextPage) return null;
  return (
    <ButtonRow>
      <Button
        title={t('journal.more')}
        variant="secondary"
        loading={list.isFetchingNextPage}
        onPress={() => void list.fetchNextPage()}
      />
    </ButtonRow>
  );
}

const NOTICE_ICON: Record<Tone, IconName> = { info: 'info', success: 'check', warning: 'warning', error: 'error' };

/** Short message about what just happened or what is expected. */
export function Notice({ tone = 'info', children }: { tone?: Tone; children: string }) {
  const colors = useColors();
  const color = toneColor(colors, tone);
  const background = {
    info: 'transparent',
    success: colors.successBackground,
    warning: colors.warningBackground,
    error: colors.dangerBackground,
  }[tone];
  return (
    <View
      accessibilityRole={tone === 'error' ? 'alert' : 'text'}
      style={[styles.notice, tone === 'info' ? styles.noticePlain : { backgroundColor: background }]}
    >
      <Icon name={NOTICE_ICON[tone]} color={color} size={tone === 'info' ? 18 : 20} />
      <Text style={[tone === 'info' ? styles.hint : styles.noticeText, styles.flex, { color }]}>{children}</Text>
    </View>
  );
}

export function Paragraph({ children, center = false }: { children: string; center?: boolean }) {
  const colors = useColors();
  return <Text style={[styles.paragraph, center && styles.center, { color: colors.muted }]}>{children}</Text>;
}

export type ChoiceOption<T> = { value: T; label: string; detail?: string; detailTone?: Tone };

/** Pick one among a short list read from a service. */
export function Choice<T extends string | number>({
  label,
  options,
  selected,
  onSelect,
  bare = false,
}: {
  label: string;
  options: ChoiceOption<T>[];
  selected: T | null | undefined;
  onSelect: (value: T) => void;
  /** The whole content of a card that carries the label as its title: no label, no frame. */
  bare?: boolean;
}) {
  const colors = useColors();
  return (
    <View style={styles.field} accessibilityRole="radiogroup" accessibilityLabel={label}>
      {bare ? null : <Text style={[styles.fieldLabel, { color: colors.muted }]}>{label}</Text>}
      <View style={bare ? styles.choicesBare : [styles.choices, { borderColor: colors.border }]}>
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
                index > 0 && { borderTopWidth: 1, borderTopColor: colors.divider },
                pressed && styles.pressed,
              ]}
            >
              <View style={[styles.radio, { borderColor: checked ? colors.accent : colors.faint }]}>
                {checked ? <View style={[styles.radioDot, { backgroundColor: colors.accent }]} /> : null}
              </View>
              <View style={styles.rowText}>
                <Text style={[checked ? styles.choiceLabelChecked : styles.rowLabel, { color: colors.text }]}>
                  {option.label}
                </Text>
                {option.detail ? (
                  <Text style={[styles.rowDetail, { color: toneColor(colors, option.detailTone ?? 'info') }]}>
                    {option.detail}
                  </Text>
                ) : null}
              </View>
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

/** Pick one among two or three short words, side by side. */
export function Segmented<T extends string>({
  label,
  options,
  selected,
  onSelect,
}: {
  label: string;
  options: { value: T; label: string }[];
  selected: T;
  onSelect: (value: T) => void;
}) {
  const colors = useColors();
  return (
    <View
      accessibilityRole="radiogroup"
      accessibilityLabel={label}
      style={[styles.segments, { backgroundColor: colors.surface, borderColor: colors.border }]}
    >
      {options.map((option) => {
        const checked = option.value === selected;
        return (
          <Pressable
            key={option.value}
            accessibilityRole="radio"
            accessibilityState={{ checked }}
            onPress={() => onSelect(option.value)}
            style={({ pressed }) => [styles.segment, checked && { backgroundColor: colors.accent }, pressed && styles.pressed]}
          >
            <Text style={[styles.segmentText, { color: checked ? colors.onAccent : colors.muted }]}>{option.label}</Text>
          </Pressable>
        );
      })}
    </View>
  );
}

export function Toggle({ label, value, onChange }: { label: string; value: boolean; onChange: (value: boolean) => void }) {
  const colors = useColors();
  return (
    <View style={styles.toggle}>
      <Text style={[styles.rowLabel, styles.flex, { color: colors.text }]}>{label}</Text>
      <Switch
        accessibilityLabel={label}
        value={value}
        onValueChange={onChange}
        trackColor={{ true: colors.accent, false: colors.border }}
        style={styles.toggleSwitch}
      />
    </View>
  );
}

/** Progress through a short sequence, as a segmented bar. */
export function StepBar({ current, total, label }: { current: number; total: number; label: string }) {
  const colors = useColors();
  return (
    <View style={styles.stepBar} accessibilityRole="progressbar" accessibilityLabel={label}>
      <Text style={[styles.stepLabel, { color: colors.muted }]}>{label}</Text>
      <View style={styles.stepSegments}>
        {Array.from({ length: total }, (_, index) => (
          <View
            key={index}
            style={[styles.stepSegment, { backgroundColor: index < current ? colors.accent : colors.border }]}
          />
        ))}
      </View>
    </View>
  );
}

/** Progress through the welcome pages, as dots. */
export function StepDots({ current, total, label }: { current: number; total: number; label: string }) {
  const colors = useColors();
  return (
    <View style={styles.dots} accessibilityRole="progressbar" accessibilityLabel={label}>
      {Array.from({ length: total }, (_, index) => (
        <View
          key={index}
          style={[
            styles.dot,
            index === current - 1 ? { width: 20, backgroundColor: colors.accent } : { backgroundColor: colors.border },
          ]}
        />
      ))}
    </View>
  );
}

/** Waiting state of a page. */
export function Loading() {
  const colors = useColors();
  return (
    <View style={[styles.centered, { backgroundColor: colors.background }]}>
      <ActivityIndicator color={colors.muted} />
    </View>
  );
}

/** The server did not answer: says so, recalls its address, and offers to try again or to change it. */
export function Unreachable({ onRetry }: { onRetry: () => void }) {
  const { t } = useTranslation();
  const colors = useColors();
  const { state } = useSession();
  const router = useRouter();
  const pairAgain = usePairAgain();
  return (
    <View style={styles.unreachable}>
      <Icon name="offline" color={colors.muted} size={56} strokeWidth={1.6} />
      <Text accessibilityRole="header" style={[styles.unreachableTitle, { color: colors.text }]}>
        {t('unreachable.title')}
      </Text>
      <Paragraph center>{t('errors.server_unreachable')}</Paragraph>
      {state.status === 'paired' ? (
        <Text selectable style={[styles.address, { backgroundColor: colors.divider, color: colors.text }]}>
          {state.session.serverUrl}
        </Text>
      ) : null}
      <View style={styles.unreachableAction}>
        <ButtonRow>
          <Button title={t('common.retry')} onPress={onRetry} />
        </ButtonRow>
        {/* The server may have moved: without these the phone could only be reinstalled. */}
        {state.status === 'paired' ? (
          <>
            <ButtonRow>
              <Button title={t('unreachable.changeAddress')} variant="secondary" onPress={() => router.push('/address')} />
            </ButtonRow>
            <ButtonRow>
              <Button title={t('pairAgain.action')} variant="ghost" onPress={pairAgain} />
            </ButtonRow>
          </>
        ) : null}
      </View>
    </View>
  );
}

/**
 * Another installation answers at the paired address. The phone keeps its token to
 * itself, and can only be paired again.
 */
export function ServerChanged() {
  const { t } = useTranslation();
  const colors = useColors();
  const { state, unpair } = useSession();
  return (
    <View style={[styles.serverChanged, { backgroundColor: colors.background }]}>
      <Icon name="warning" color={colors.warning} size={56} strokeWidth={1.6} />
      <Text accessibilityRole="header" style={[styles.unreachableTitle, { color: colors.text }]}>
        {t('serverChanged.title')}
      </Text>
      <Paragraph center>{t('errors.server_changed')}</Paragraph>
      {state.status === 'changed' ? (
        <Text selectable style={[styles.address, { backgroundColor: colors.divider, color: colors.text }]}>
          {state.session.serverUrl}
        </Text>
      ) : null}
      <View style={styles.unreachableAction}>
        <ButtonRow>
          <Button title={t('serverChanged.pairAgain')} onPress={() => void unpair()} />
        </ButtonRow>
      </View>
    </View>
  );
}

/** What went wrong inside a page, with a way to try again. */
export function Failure({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useTranslation();
  if (error instanceof ApiError && error.code === SERVER_UNREACHABLE) return <Unreachable onRetry={onRetry} />;
  return (
    <View style={styles.failure}>
      <Notice tone="error">{errorText(t, error)}</Notice>
      <ButtonRow>
        <Button title={t('common.retry')} variant="secondary" onPress={onRetry} />
      </ButtonRow>
    </View>
  );
}

/** Failure of a page to load, with a way to try again. */
export function LoadError({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const colors = useColors();
  const insets = useSafeAreaInsets();
  return (
    <View style={[styles.loadError, { backgroundColor: colors.background, paddingTop: insets.top + spacing.xl }]}>
      <Failure error={error} onRetry={onRetry} />
    </View>
  );
}

const styles = StyleSheet.create({
  flex: { flex: 1 },
  screen: { padding: spacing.l, gap: 20, paddingBottom: SCREEN_END },
  listScreen: { padding: spacing.l, paddingBottom: SCREEN_END },
  listHeader: { gap: 20, paddingBottom: spacing.s },
  listRow: { borderLeftWidth: 1, borderRightWidth: 1, paddingHorizontal: spacing.l },
  listFirst: { borderTopWidth: 1, borderTopLeftRadius: radius.card, borderTopRightRadius: radius.card },
  listLast: { borderBottomWidth: 1, borderBottomLeftRadius: radius.card, borderBottomRightRadius: radius.card },
  listFooter: { gap: 20, paddingTop: 20 },
  footerBar: { paddingHorizontal: spacing.l, paddingTop: spacing.m, gap: spacing.l },
  title: { fontFamily: fonts.title, letterSpacing: -0.8 },
  section: { gap: spacing.s },
  sectionTitle: { fontFamily: fonts.semibold, fontSize: 12, letterSpacing: 0.4, marginLeft: spacing.xs },
  sectionFooter: { marginHorizontal: spacing.xs },
  card: { borderRadius: radius.card, borderWidth: 1 },
  cardForm: { padding: spacing.l, gap: 14 },
  cardRows: { paddingHorizontal: spacing.l },
  row: { flexDirection: 'row', alignItems: 'center', gap: 10, minHeight: 52, paddingVertical: 6 },
  rowText: { flex: 1, gap: 2 },
  rowLabel: { fontFamily: fonts.regular, fontSize: 16 },
  rowAction: { fontFamily: fonts.semibold },
  rowDetail: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  rowDetailMono: { fontFamily: fonts.mono, fontSize: 13, lineHeight: 18 },
  rowValue: { fontFamily: fonts.regular, fontSize: 15, flexShrink: 1, textAlign: 'right' },
  statusDot: { width: 8, height: 8, borderRadius: 4 },
  statusRing: { width: 8, height: 8, borderRadius: 4, borderWidth: 2 },
  divider: { height: 1 },
  field: { gap: 6 },
  fieldLabel: { fontFamily: fonts.medium, fontSize: 13 },
  input: {
    height: 44,
    borderWidth: 1,
    borderRadius: radius.control,
    paddingHorizontal: spacing.m,
    fontFamily: fonts.regular,
    fontSize: 16,
  },
  inputMono: { fontFamily: fonts.monoMedium, fontSize: 18, letterSpacing: 2 },
  hint: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  button: {
    flexBasis: 0,
    minHeight: 48,
    borderRadius: radius.control,
    borderWidth: 1,
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: spacing.l,
  },
  buttonContent: { flexDirection: 'row', alignItems: 'center', gap: spacing.s },
  buttonText: { fontFamily: fonts.semibold, fontSize: 16 },
  buttonTextGhost: { fontFamily: fonts.medium, fontSize: 16 },
  buttonRow: { flexDirection: 'row', gap: spacing.m },
  pressed: { opacity: 0.55 },
  notice: { flexDirection: 'row', alignItems: 'center', gap: 10, borderRadius: radius.control, padding: spacing.m },
  noticePlain: { alignItems: 'flex-start', paddingVertical: 0, paddingHorizontal: spacing.xs },
  noticeText: { fontFamily: fonts.regular, fontSize: 14, lineHeight: 20 },
  paragraph: { fontFamily: fonts.regular, fontSize: 15, lineHeight: 21 },
  center: { textAlign: 'center' },
  choices: { borderWidth: 1, borderRadius: radius.control, overflow: 'hidden' },
  choicesBare: { marginHorizontal: -spacing.m },
  choice: { flexDirection: 'row', alignItems: 'center', minHeight: 46, paddingHorizontal: spacing.m, paddingVertical: 8, gap: spacing.m },
  choiceLabelChecked: { fontFamily: fonts.semibold, fontSize: 16 },
  radio: { width: 20, height: 20, borderRadius: 10, borderWidth: 2, alignItems: 'center', justifyContent: 'center' },
  radioDot: { width: 10, height: 10, borderRadius: 5 },
  toggle: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 44 },
  // On iOS the switch places itself at the top of its row unless told otherwise.
  toggleSwitch: { alignSelf: 'center' },
  stepBar: { gap: 10 },
  stepLabel: { fontFamily: fonts.semibold, fontSize: 13 },
  stepSegments: { flexDirection: 'row', gap: 6 },
  stepSegment: { flex: 1, height: 4, borderRadius: 2 },
  dots: { flexDirection: 'row', gap: 6, justifyContent: 'center' },
  dot: { width: 6, height: 6, borderRadius: 3 },
  centered: { flex: 1, alignItems: 'center', justifyContent: 'center', padding: spacing.xl },
  loadError: { flex: 1, padding: spacing.l },
  failure: { gap: spacing.m },
  unreachable: { alignItems: 'center', gap: spacing.l, paddingVertical: spacing.xl * 2, paddingHorizontal: spacing.m },
  serverChanged: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: spacing.l, padding: spacing.xl },
  unreachableTitle: { fontFamily: fonts.title, fontSize: 22, lineHeight: 28, letterSpacing: -0.3, textAlign: 'center' },
  unreachableAction: { alignSelf: 'stretch', marginTop: spacing.s, gap: spacing.s },
  address: { fontFamily: fonts.mono, fontSize: 14, borderRadius: 8, overflow: 'hidden', paddingVertical: 6, paddingHorizontal: 10 },
  segments: { flexDirection: 'row', gap: 4, padding: 4, borderWidth: 1, borderRadius: radius.card },
  segment: { flex: 1, height: 44, borderRadius: 8, alignItems: 'center', justifyContent: 'center' },
  segmentText: { fontFamily: fonts.semibold, fontSize: 15 },
});
