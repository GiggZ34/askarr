import { useLocalSearchParams, useRouter } from 'expo-router';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Share } from 'react-native';

import { useInviteProfile, useNewInvitation } from '@/api/hooks';
import { Button, ButtonRow, Field, Notice, Paragraph, Screen, Section } from '@/components/ui';
import { CodeCard } from '@/features/access/code-card';
import { errorText } from '@/i18n';
import { pairingLink } from '@/lib/server-address';
import { usePairedSession } from '@/session/session';

/**
 * Someone joins without Jellyfin: the owner names them and shows them a code. With a
 * profile already made (`profile`, `name`), a new code for it.
 */
export default function InviteScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const { serverUrl } = usePairedSession();
  const params = useLocalSearchParams<{ profile?: string; name?: string }>();
  const [name, setName] = useState('');
  const invite = useInviteProfile();
  const again = useNewInvitation();

  // A profile already made gets its new code at once.
  useEffect(() => {
    if (params.profile) again.mutate(params.profile);
  }, [params.profile]); // eslint-disable-line react-hooks/exhaustive-deps

  const who = params.name ?? invite.data?.profile.name ?? name.trim();
  const code = params.profile ? again.data : invite.data?.code;
  const failed = params.profile ? again.error : invite.error;

  const share = (value: string) =>
    void Share.share({ message: t('invite.shareMessage', { link: pairingLink(serverUrl, value), code: value }) });

  return (
    <Screen
      footer={
        code ? (
          <ButtonRow>
            <Button title={t('invite.share')} variant="secondary" onPress={() => share(code.code)} />
            <Button title={t('invite.done')} onPress={() => router.back()} />
          </ButtonRow>
        ) : undefined
      }
    >
      {params.profile ? null : (
        <Section>
          <Field
            label={t('profiles.nameLabel')}
            value={name}
            onChangeText={setName}
            autoCapitalize="words"
            maxLength={100}
            editable={!invite.data}
          />
          {invite.data ? null : (
            <ButtonRow>
              <Button
                title={t('invite.create')}
                disabled={name.trim() === ''}
                loading={invite.isPending}
                onPress={() => invite.mutate(name.trim())}
              />
            </ButtonRow>
          )}
        </Section>
      )}
      {code ? (
        <Section>
          <CodeCard
            serverUrl={serverUrl}
            code={code.code}
            expiresAt={code.expiresAt}
            intro={t('invite.codeFor', { name: who })}
          />
        </Section>
      ) : null}
      {code ? <Paragraph>{t('invite.how', { name: who })}</Paragraph> : null}
      {failed ? <Notice tone="error">{errorText(t, failed)}</Notice> : null}
    </Screen>
  );
}
