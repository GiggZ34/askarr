import { useTranslation } from 'react-i18next';
import { StyleSheet, Text, View } from 'react-native';
import QRCode from 'react-native-qrcode-svg';

import { Paragraph } from '@/components/ui';
import { currentLanguage } from '@/i18n';
import { pairingLink } from '@/lib/server-address';
import { fonts, spacing, useColors } from '@/theme';

/**
 * A one-time code, as text and as a QR code that carries the address this phone uses.
 * Shown for another phone of the owner, or for someone who joins with an invitation.
 */
export function CodeCard({
  serverUrl,
  code,
  expiresAt,
  intro,
}: {
  serverUrl: string;
  code: string;
  expiresAt: string;
  intro?: string;
}) {
  const { t } = useTranslation();
  const colors = useColors();
  return (
    <View style={styles.created}>
      {intro ? <Paragraph center>{intro}</Paragraph> : null}
      {/* A QR code is read against a light background, whatever the theme. */}
      <View style={styles.qrFrame}>
        <QRCode value={pairingLink(serverUrl, code)} size={200} />
      </View>
      <Text selectable style={[styles.code, { color: colors.text }]}>
        {code}
      </Text>
      <Paragraph center>
        {t('devices.expires', {
          time: new Date(expiresAt).toLocaleTimeString(currentLanguage(), { hour: '2-digit', minute: '2-digit' }),
        })}
      </Paragraph>
    </View>
  );
}

const styles = StyleSheet.create({
  created: { alignItems: 'center', gap: spacing.l, paddingTop: spacing.xs },
  qrFrame: { backgroundColor: '#FFFFFF', padding: spacing.m, borderRadius: 12 },
  code: { fontFamily: fonts.monoMedium, fontSize: 28, letterSpacing: 3 },
});
