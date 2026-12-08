import { useTranslation } from 'react-i18next';

import { Chips } from '@/components/chips';

import { SHELF_FILTERS, type ShelfFilter } from './shelf';

/** The filters of the library, on one row that runs to the edges of the screen. */
export function FilterChips({ value, onChange }: { value: ShelfFilter; onChange: (filter: ShelfFilter) => void }) {
  const { t } = useTranslation();
  return (
    <Chips
      label={t('shelf.filter')}
      options={SHELF_FILTERS.map((filter) => ({ value: filter, key: filter, label: t(`shelf.filters.${filter}`) }))}
      selected={value}
      onSelect={onChange}
    />
  );
}
