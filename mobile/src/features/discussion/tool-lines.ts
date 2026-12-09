import type { ToolActivity } from './use-turn';

/** Where a group of calls stands: the least advanced of its calls. */
export type ToolLineState = 'running' | 'failed' | 'done';

export type ToolLine = { name: string; count: number; state: ToolLineState; key: string };

/**
 * One line per tool, in the order the tools were first used, with how many times it was
 * called. A line is running while one of its calls runs, failed when one failed, and
 * done otherwise.
 */
export function toolLines(tools: ToolActivity[]): ToolLine[] {
  const lines = new Map<string, ToolLine>();
  for (const tool of tools) {
    const state: ToolLineState = !tool.done ? 'running' : tool.ok ? 'done' : 'failed';
    const line = lines.get(tool.name);
    if (!line) {
      lines.set(tool.name, { name: tool.name, count: 1, state, key: tool.callId });
      continue;
    }
    line.count += 1;
    if (state === 'running' || (state === 'failed' && line.state === 'done')) line.state = state;
  }
  return [...lines.values()];
}
