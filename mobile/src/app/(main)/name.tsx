import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { useMe, useRenameMe } from '@/api/hooks';
import { Button, ButtonRow, Field, LoadError, Loading, Screen, Section } from '@/components/ui';
import { SaveResult } from '@/features/connections/feedback';

/** The name the others of the household see, and mention. */
export default function NameScreen() {
  const me = useMe();
  if (me.isPending) return <Loading />;
  if (me.isError) return <LoadError error={me.error} onRetry={() => void me.refetch()} />;
  return <NameForm initial={me.data.profile.name} />;
}

function NameForm({ initial }: { initial: string }) {
  const { t } = useTranslation();
  const [name, setName] = useState(initial);
  const rename = useRenameMe();
  return (
    <Screen>
      <Section>
        <Field
          label={t('profiles.nameLabel')}
          value={name}
          onChangeText={setName}
          autoCapitalize="words"
          autoComplete="given-name"
          maxLength={100}
        />
        <ButtonRow>
          <Button
            title={t('common.save')}
            disabled={name.trim() === ''}
            loading={rename.isPending}
            onPress={() => rename.mutate(name.trim())}
          />
        </ButtonRow>
        <SaveResult save={rename} />
      </Section>
    </Screen>
  );
}
