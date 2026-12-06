import type { Schemas } from '@/api/client';

type LibraryState = Schemas['LibraryState'];
type Step = NonNullable<LibraryState['step']>;

/** How a state is drawn: a ring for something waited for, a bar for a download. */
export type StepLook = {
  /** Key of its short name. */
  label: string;
  /** Key of the sentence under it. Absent when the figures of the download stand there. */
  detail?: string;
  tone: 'warning' | 'accent' | 'muted' | 'success' | 'danger';
  /** Shown with the progress bar. */
  bar: boolean;
  /** The bar is the one of a download that does not move. */
  still: boolean;
};

const LOOKS: Record<Step, StepLook> = {
  searching: { label: 'library.step.searching', detail: 'library.stepDetail.searching', tone: 'warning', bar: false, still: false },
  waiting: { label: 'library.step.waiting', detail: 'library.stepDetail.waiting', tone: 'warning', bar: false, still: false },
  queued: { label: 'library.step.queued', detail: 'library.stepDetail.queued', tone: 'accent', bar: false, still: false },
  downloading: { label: 'library.step.downloading', tone: 'accent', bar: true, still: false },
  stalled: { label: 'library.step.stalled', detail: 'library.stepDetail.stalled', tone: 'warning', bar: true, still: true },
  paused: { label: 'library.step.paused', detail: 'library.stepDetail.paused', tone: 'muted', bar: true, still: true },
  importing: { label: 'library.step.importing', detail: 'library.stepDetail.importing', tone: 'success', bar: false, still: false },
  blocked: { label: 'library.step.blocked', detail: 'library.stepDetail.blocked', tone: 'danger', bar: false, still: false },
};

/**
 * How to draw a title that is wanted or downloading. A server that does not say the
 * step leaves the two states as they were: "wanted" and "in progress".
 */
export function stepLook(state: LibraryState): StepLook | null {
  if (state.status === 'wanted') {
    return state.step === 'searching' || state.step === 'waiting'
      ? LOOKS[state.step]
      : { label: 'library.wanted', detail: 'library.wantedDetail', tone: 'warning', bar: false, still: false };
  }
  if (state.status === 'downloading') {
    return state.step && state.step !== 'searching' && state.step !== 'waiting'
      ? LOOKS[state.step]
      : { label: 'library.downloading', tone: 'accent', bar: true, still: false };
  }
  return null;
}

const MB = 1024 * 1024;

/** A speed in the unit that reads best: `{ unit: 'mb', value: 12 }` is 12 MB a second. */
export function speed(bytesPerSecond: number): { unit: 'mb' | 'kb'; value: number } {
  if (bytesPerSecond >= MB) {
    const value = bytesPerSecond / MB;
    return { unit: 'mb', value: value < 10 ? Math.round(value * 10) / 10 : Math.round(value) };
  }
  return { unit: 'kb', value: Math.round(bytesPerSecond / 1024) };
}

/** A time left, rounded up to the minute: nobody waits for seconds. */
export function timeLeft(seconds: number): { hours: number; minutes: number } {
  const minutes = Math.ceil(seconds / 60);
  return { hours: Math.floor(minutes / 60), minutes: minutes % 60 };
}

/** A few names in a sentence: `A`, `A and B`, `A, B and C`. `and` is the word between the last two. */
export function listed(names: string[], and: string): string {
  if (names.length <= 1) return names.join('');
  return `${names.slice(0, -1).join(', ')} ${and} ${names[names.length - 1]}`;
}
