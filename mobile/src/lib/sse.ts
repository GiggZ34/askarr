/**
 * Reads a stream of server-sent events, fed piece by piece as it arrives. A piece may
 * end in the middle of an event: what is incomplete waits for the next one.
 *
 * Events without a name are skipped: the server sends empty comments to keep the
 * connection open.
 */
export function createEventParser(onEvent: (name: string, data: unknown) => void): (chunk: string) => void {
  let buffer = '';
  return (chunk) => {
    buffer += chunk.replace(/\r\n/g, '\n');
    for (;;) {
      const end = buffer.indexOf('\n\n');
      if (end === -1) return;
      const block = buffer.slice(0, end);
      buffer = buffer.slice(end + 2);

      let name = '';
      const data: string[] = [];
      for (const line of block.split('\n')) {
        if (line.startsWith('event:')) name = line.slice(6).trim();
        else if (line.startsWith('data:')) data.push(line.slice(5).trimStart());
      }
      if (name === '' || data.length === 0) continue;
      let parsed: unknown;
      try {
        parsed = JSON.parse(data.join('\n'));
      } catch {
        // An event that cannot be read is skipped; the turn is read again at its end.
        continue;
      }
      onEvent(name, parsed);
    }
  };
}
