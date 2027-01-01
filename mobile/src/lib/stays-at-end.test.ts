import { atEnd } from './stays-at-end';

const at = (y: number) => ({
  contentOffset: { x: 0, y },
  contentSize: { width: 400, height: 2000 },
  layoutMeasurement: { width: 400, height: 600 },
});

describe('atEnd', () => {
  it('holds on the last line and just above it', () => {
    expect(atEnd(at(1400))).toBe(true);
    expect(atEnd(at(1360))).toBe(true);
  });

  it('lets go higher up', () => {
    expect(atEnd(at(1300))).toBe(false);
    expect(atEnd(at(0))).toBe(false);
  });

  it('holds on a list shorter than its page', () => {
    expect(atEnd({ ...at(0), contentSize: { width: 400, height: 200 } })).toBe(true);
  });
});
