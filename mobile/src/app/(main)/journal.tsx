import { useRouter } from 'expo-router';
import { Fragment } from 'react';
import { useTranslation } from 'react-i18next';

import { useAdditions, useManualRefresh, useMe } from '@/api/hooks';
import { Button, ButtonRow, Divider, LoadError, Loading, Paragraph, Screen, Section } from '@/components/ui';
import { profileName } from '@/features/profiles/name';
import { AdditionRow } from '@/features/titles/addition-row';

/** Everything Askarr added or tried to add, newest first. */
export default function JournalScreen() {
  const { t } = useTranslation();
  const router = useRouter();
  const additions = useAdditions();
  const me = useMe();
  const { refreshing, refresh } = useManualRefresh(additions.refetch);

  if (additions.isPending) return <Loading />;
  if (additions.isError) return <LoadError error={additions.error} onRetry={() => void additions.refetch()} />;

  const items = additions.data.pages.flatMap((page) => page.items);
  return (
    <Screen refreshing={refreshing} onRefresh={refresh}>
      {items.length === 0 ? (
        <Paragraph>{t('journal.empty')}</Paragraph>
      ) : (
        <Section rows>
          {items.map((addition, index) => (
            <Fragment key={addition.id}>
              {index > 0 ? <Divider /> : null}
              <AdditionRow
                addition={addition}
                show="outcome"
                // The library is shared: an addition made by someone else says by whom.
                by={
                  me.data && addition.addedBy !== undefined && addition.addedBy !== me.data.profile.name
                    ? profileName(t, { name: addition.addedBy })
                    : undefined
                }
                onPress={() =>
                  router.push({
                    pathname: '/title/[mediaType]/[tmdbId]',
                    params: { mediaType: addition.title.mediaType, tmdbId: String(addition.title.tmdbId) },
                  })
                }
              />
            </Fragment>
          ))}
        </Section>
      )}
      {additions.hasNextPage ? (
        <ButtonRow>
          <Button
            title={t('journal.more')}
            variant="secondary"
            loading={additions.isFetchingNextPage}
            onPress={() => void additions.fetchNextPage()}
          />
        </ButtonRow>
      ) : null}
      <Paragraph>{t('journal.footer')}</Paragraph>
    </Screen>
  );
}
