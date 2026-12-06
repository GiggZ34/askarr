import type { Schemas } from '@/api/client';

import { listed, speed, stepLook, timeLeft } from './download-step';

const state = (status: Schemas['LibraryStatus'], step: Schemas['LibraryState']['step'] = null): Schemas['LibraryState'] => ({
  status,
  step,
  progress: null,
});

describe('stepLook', () => {
  it('names the step of a wanted title', () => {
    expect(stepLook(state('wanted', 'searching'))?.label).toBe('library.step.searching');
    expect(stepLook(state('wanted', 'waiting'))?.label).toBe('library.step.waiting');
  });

  it('names the step of a download, with a bar while there is something to show', () => {
    expect(stepLook(state('downloading', 'downloading'))).toMatchObject({ label: 'library.step.downloading', bar: true, still: false });
    expect(stepLook(state('downloading', 'stalled'))).toMatchObject({ label: 'library.step.stalled', bar: true, still: true });
    expect(stepLook(state('downloading', 'paused'))).toMatchObject({ bar: true, still: true });
    expect(stepLook(state('downloading', 'queued'))).toMatchObject({ label: 'library.step.queued', bar: false });
    expect(stepLook(state('downloading', 'importing'))).toMatchObject({ tone: 'success', bar: false });
    expect(stepLook(state('downloading', 'blocked'))).toMatchObject({ tone: 'danger', bar: false });
  });

  it('keeps the two plain states with a server that does not say the step', () => {
    expect(stepLook(state('wanted'))).toMatchObject({ label: 'library.wanted', detail: 'library.wantedDetail' });
    expect(stepLook(state('downloading'))).toMatchObject({ label: 'library.downloading', bar: true });
  });

  it('has nothing to say of the other states', () => {
    expect(stepLook(state('available'))).toBeNull();
    expect(stepLook(state('absent'))).toBeNull();
    expect(stepLook(state('unknown'))).toBeNull();
  });
});

describe('speed', () => {
  it('reads in MB a second, with a decimal under ten', () => {
    expect(speed(12 * 1024 * 1024)).toEqual({ unit: 'mb', value: 12 });
    expect(speed(2.46 * 1024 * 1024)).toEqual({ unit: 'mb', value: 2.5 });
  });

  it('reads in KB a second under one MB', () => {
    expect(speed(350 * 1024)).toEqual({ unit: 'kb', value: 350 });
    expect(speed(0)).toEqual({ unit: 'kb', value: 0 });
  });
});

describe('timeLeft', () => {
  it('rounds up to the minute', () => {
    expect(timeLeft(480)).toEqual({ hours: 0, minutes: 8 });
    expect(timeLeft(20)).toEqual({ hours: 0, minutes: 1 });
    expect(timeLeft(4801)).toEqual({ hours: 1, minutes: 21 });
  });
});

describe('listed', () => {
  it('writes names as a sentence does', () => {
    expect(listed([], 'et')).toBe('');
    expect(listed(['C411'], 'et')).toBe('C411');
    expect(listed(['C411', 'YggReborn (API)'], 'et')).toBe('C411 et YggReborn (API)');
    expect(listed(['A', 'B', 'C'], 'and')).toBe('A, B and C');
  });
});
