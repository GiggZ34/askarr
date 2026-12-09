import { toolLines } from './tool-lines';

const call = (callId: string, name: string, done: boolean, ok = true) => ({ callId, name, done, ok });

describe('tool lines', () => {
  it('gathers the calls of a tool, in the order the tools came', () => {
    const lines = toolLines([
      call('1', 'get_followed_reviews', true),
      call('2', 'get_title', true),
      call('3', 'get_followed_reviews', true),
      call('4', 'get_title', true),
    ]);
    expect(lines.map(({ name, count }) => [name, count])).toEqual([
      ['get_followed_reviews', 2],
      ['get_title', 2],
    ]);
  });

  it('shows the least advanced state: running, then failed, then done', () => {
    const state = (...calls: ReturnType<typeof call>[]) => toolLines(calls)[0].state;
    expect(state(call('1', 'get_title', true), call('2', 'get_title', false), call('3', 'get_title', true, false))).toBe(
      'running',
    );
    expect(state(call('1', 'get_title', true), call('2', 'get_title', true, false))).toBe('failed');
    expect(state(call('1', 'get_title', true), call('2', 'get_title', true))).toBe('done');
  });
});
