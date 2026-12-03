import { createEventParser } from './sse';

function read(chunks: string[]): [string, unknown][] {
  const events: [string, unknown][] = [];
  const feed = createEventParser((name, data) => events.push([name, data]));
  chunks.forEach(feed);
  return events;
}

describe('createEventParser', () => {
  it('reads the events of one piece', () => {
    expect(read(['event: text.delta\ndata: {"text":"Bon"}\n\nevent: text.delta\ndata: {"text":"jour"}\n\n'])).toEqual([
      ['text.delta', { text: 'Bon' }],
      ['text.delta', { text: 'jour' }],
    ]);
  });

  it('waits for the end of an event cut between two pieces', () => {
    expect(read(['event: text.del', 'ta\ndata: {"te', 'xt":"Bonjour"}\n', '\n'])).toEqual([
      ['text.delta', { text: 'Bonjour' }],
    ]);
  });

  it('skips the comments that keep the connection open', () => {
    expect(read([':\n\n', 'event: message.completed\ndata: {"usage":{}}\n\n'])).toEqual([
      ['message.completed', { usage: {} }],
    ]);
  });

  it('accepts lines ended the Windows way', () => {
    expect(read(['event: text.delta\r\ndata: {"text":"a"}\r\n\r\n'])).toEqual([['text.delta', { text: 'a' }]]);
  });

  it('skips an event it cannot read and goes on', () => {
    expect(read(['event: text.delta\ndata: {broken\n\nevent: text.delta\ndata: {"text":"b"}\n\n'])).toEqual([
      ['text.delta', { text: 'b' }],
    ]);
  });

  it('gives nothing for an event that never ends', () => {
    expect(read(['event: text.delta\ndata: {"text":"a"}'])).toEqual([]);
  });
});
