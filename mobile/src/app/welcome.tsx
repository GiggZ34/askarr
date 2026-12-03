import { Redirect, useRouter } from 'expo-router';
import { type ReactNode, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';

import { Icon, type IconName } from '@/components/icons';
import { Logo } from '@/components/logo';
import { Button, ButtonRow, Notice, Paragraph, Screen, StepDots, Title, type Tone } from '@/components/ui';
import { useSession } from '@/session/session';
import { type Colors, fonts, spacing, useColors } from '@/theme';

const STEPS = 3;

/** Three pages shown before pairing: what Askarr does, what it connects, which address to use. */
export default function WelcomeScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { state } = useSession();
  const [step, setStep] = useState(1);

  if (state.status === 'paired') return <Redirect href="/" />;

  const next = step < STEPS ? () => setStep(step + 1) : () => router.push('/pair');
  const nextLabel = [t('welcome.start'), t('common.continue'), t('welcome.pair')][step - 1];
  return (
    <Screen
      inset
      footer={
        <>
          <StepDots current={step} total={STEPS} label={t('welcome.step', { current: step, total: STEPS })} />
          <ButtonRow>
            {step > 1 ? <Button title={t('common.back')} variant="ghost" onPress={() => setStep(step - 1)} /> : null}
            <Button title={nextLabel} weight={2} onPress={next} />
          </ButtonRow>
        </>
      }
    >
      {step === 1 ? <Introduction /> : step === 2 ? <Chain /> : <Addresses />}
    </Screen>
  );
}

function Card({ children }: { children: ReactNode }) {
  const colors = useColors();
  return <View style={[styles.card, { backgroundColor: colors.surface, borderColor: colors.border }]}>{children}</View>;
}

function Introduction() {
  const { t } = useTranslation();
  const colors = useColors();
  const points: { icon: IconName; title: string; body: string }[] = [
    { icon: 'chat', title: t('welcome.askTitle'), body: t('welcome.askBody') },
    { icon: 'plus', title: t('welcome.addTitle'), body: t('welcome.addBody') },
    { icon: 'server', title: t('welcome.serverTitle'), body: t('welcome.serverBody') },
  ];
  return (
    <>
      <View style={styles.hero}>
        <Logo size={72} />
        <Title>{t('welcome.headline')}</Title>
      </View>
      <Card>
        {points.map((point, index) => (
          <View key={point.icon} style={[styles.point, index > 0 && { borderTopWidth: 1, borderTopColor: colors.divider }]}>
            <Icon name={point.icon} color={colors.accentText} size={22} />
            <View style={styles.texts}>
              <Text style={[styles.strong, { color: colors.text }]}>{point.title}</Text>
              <Text style={[styles.small, { color: colors.muted }]}>{point.body}</Text>
            </View>
          </View>
        ))}
      </Card>
    </>
  );
}

const STATE_ICON: Record<Exclude<Tone, 'info'>, IconName> = { success: 'check', warning: 'pending', error: 'error' };

function stateColor(colors: Colors, tone: Exclude<Tone, 'info'>): string {
  return { success: colors.success, warning: colors.warning, error: colors.danger }[tone];
}

/** One link of the chain, with the state it could be in. */
function Link({
  icon,
  name,
  role,
  state,
  tone,
  divided = false,
}: {
  icon?: IconName;
  name: string;
  role?: string;
  state: string;
  tone: Exclude<Tone, 'info'>;
  divided?: boolean;
}) {
  const colors = useColors();
  const color = stateColor(colors, tone);
  return (
    <View style={[styles.link, divided && { borderTopWidth: 1, borderTopColor: colors.divider }]}>
      {icon ? <Icon name={icon} color={colors.muted} /> : null}
      <View style={styles.texts}>
        <Text style={[styles.strong, { color: colors.text }]}>{name}</Text>
        {role ? <Text style={[styles.small, { color: colors.muted }]}>{role}</Text> : null}
      </View>
      <Icon name={STATE_ICON[tone]} color={color} size={18} />
      <Text style={[styles.state, { color }]}>{state}</Text>
    </View>
  );
}

function Arrow() {
  const colors = useColors();
  return (
    <View style={styles.arrow}>
      <Icon name="arrowDown" color={colors.faint} size={18} strokeWidth={2.4} />
    </View>
  );
}

/** The phone talks to the server, which talks to the services: an example with each state. */
function Chain() {
  const { t } = useTranslation();
  return (
    <>
      <Title>{t('welcome.chainTitle')}</Title>
      <View style={styles.chain}>
        <Card>
          <Link icon="phone" name={t('welcome.thisPhone')} state={t('welcome.paired')} tone="success" />
        </Card>
        <Arrow />
        <Card>
          <Link icon="server" name={t('welcome.server')} role={t('welcome.atHome')} state={t('welcome.online')} tone="success" />
        </Card>
        <Arrow />
        <Card>
          <Link name={t('services.tmdb')} role={t('welcome.roleTmdb')} state={t('status.connected')} tone="success" />
          <Link name={t('services.radarr')} role={t('welcome.roleRadarr')} state={t('status.connected')} tone="success" divided />
          <Link name={t('services.sonarr')} role={t('welcome.roleSonarr')} state={t('status.notConfigured')} tone="warning" divided />
          <Link name={t('services.jellyfin')} role={t('welcome.roleJellyfin')} state={t('welcome.notResponding')} tone="error" divided />
        </Card>
      </View>
      <Notice tone="warning">{t('welcome.brokenLink')}</Notice>
    </>
  );
}

function Address({
  icon,
  name,
  example,
  reach,
  note,
  recommended = false,
  everywhere,
}: {
  icon: IconName;
  name: string;
  example: string;
  reach: string;
  /** What this kind of address asks of the person, when it is not free. */
  note?: string;
  recommended?: boolean;
  everywhere: boolean;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  const reachColor = everywhere ? colors.success : colors.warning;
  return (
    <View style={[styles.card, styles.address, { backgroundColor: colors.surface, borderColor: colors.border }]}>
      <View style={styles.addressHead}>
        <Icon name={icon} color={colors.accentText} size={22} />
        <Text style={[styles.strong, styles.texts, { color: colors.text }]}>{name}</Text>
        {recommended ? (
          <Text style={[styles.badge, { color: colors.onAccent, backgroundColor: colors.accent }]}>
            {t('welcome.recommended')}
          </Text>
        ) : null}
      </View>
      <Text style={[styles.example, { color: colors.muted }]}>{example}</Text>
      <View style={styles.reach}>
        <Icon name={everywhere ? 'check' : 'home'} color={reachColor} size={18} />
        <Text style={[styles.state, { color: reachColor }]}>{reach}</Text>
      </View>
      {note ? <Text style={[styles.small, { color: colors.muted }]}>{note}</Text> : null}
    </View>
  );
}

function Addresses() {
  const { t } = useTranslation();
  return (
    <>
      <Title>{t('welcome.addressTitle')}</Title>
      <View style={styles.addresses}>
        <Address
          icon="network"
          name={t('welcome.tailscale')}
          example="media.exemple.ts.net"
          reach={t('welcome.worksEverywhere')}
          recommended
          everywhere
        />
        <Address
          icon="globe"
          name={t('welcome.publicAddress')}
          example="https://askarr.exemple.fr"
          reach={t('welcome.worksEverywhere')}
          note={t('welcome.httpsNote')}
          everywhere
        />
        <Address
          icon="home"
          name={t('welcome.privateAddress')}
          example="192.168.1.20"
          reach={t('welcome.localOnly')}
          everywhere={false}
        />
      </View>
      <Paragraph>{t('welcome.privateNote')}</Paragraph>
    </>
  );
}

const styles = StyleSheet.create({
  hero: { gap: spacing.l, paddingTop: spacing.xl },
  card: { borderWidth: 1, borderRadius: 14 },
  point: { flexDirection: 'row', alignItems: 'center', gap: 14, paddingVertical: 14, paddingHorizontal: spacing.l },
  texts: { flex: 1, gap: 2 },
  strong: { fontFamily: fonts.semibold, fontSize: 16 },
  small: { fontFamily: fonts.regular, fontSize: 13, lineHeight: 18 },
  chain: { gap: 6 },
  link: { flexDirection: 'row', alignItems: 'center', gap: spacing.m, minHeight: 54, paddingHorizontal: spacing.l },
  state: { fontFamily: fonts.medium, fontSize: 14 },
  arrow: { alignItems: 'center' },
  addresses: { gap: spacing.m },
  address: { paddingVertical: 14, paddingHorizontal: spacing.l, gap: 10 },
  addressHead: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  badge: { fontFamily: fonts.semibold, fontSize: 12, borderRadius: 6, paddingVertical: 3, paddingHorizontal: 8, overflow: 'hidden' },
  example: { fontFamily: fonts.mono, fontSize: 14 },
  reach: { flexDirection: 'row', alignItems: 'center', gap: spacing.s },
});
