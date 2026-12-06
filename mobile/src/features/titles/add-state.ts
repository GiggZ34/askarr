import type { Schemas } from '@/api/client';

/**
 * What the sheet of an addition offers:
 * - `ready`: the title can be added;
 * - `nothing`: the indexers have no release, or none under the size limit;
 * - `unsure`: another film has this name and this year, and no release says which of
 *   them it is. Radarr could download the other one.
 * In the last two the title is only added "all the same".
 */
export type AddState = 'ready' | 'nothing' | 'unsure';

/**
 * `refusal` is the code of the server's answer to the addition, when it refused: it says
 * the same as the report when the addition is asked before the report is back.
 */
export function addState(report: Schemas['SourcesReport'] | undefined, refusal?: string): AddState {
  const checked = report?.status === 'checked' ? report : undefined;
  if (refusal === 'no_source' || (checked && (checked.found === 0 || checked.underLimit === 0))) return 'nothing';
  if (refusal === 'no_identified_source' || (checked?.namesake && checked.identified === 0)) return 'unsure';
  return 'ready';
}
