// Validates the Rust agent's AG-UI run against the @ag-ui/core schemas.
//   cd frontend-react && node agui-event-check.mjs [AGENT_URL]
// Exit code 1 if the input or any event fails validation. Calls Gemini once.
import { EventSchemas, RunAgentInputSchema } from '@ag-ui/core/schemas';

const url = process.argv[2] || 'http://localhost:10000/';
const input = {
  threadId: 't1', runId: 'r1',
  messages: [{ id: 'm1', role: 'user', content: 'USD to JPY trend, last 30 days' }],
  tools: [], context: [], state: {}, forwardedProps: {},
};
let failed = 0;
const inp = RunAgentInputSchema.safeParse(input);
console.log('RunAgentInput:', inp.success ? 'valid' : JSON.stringify(inp.error.issues));
if (!inp.success) failed++;

const res = await fetch(url, {
  method: 'POST',
  headers: { 'content-type': 'application/json', accept: 'text/event-stream' },
  body: JSON.stringify(input),
});
const events = (await res.text())
  .split('\n\n')
  .map(f => f.split('\n').filter(l => l.startsWith('data:')).map(l => l.slice(5).trim()).join(''))
  .filter(Boolean)
  .map(JSON.parse);
const counts = {};
for (const e of events) {
  counts[e.type] = (counts[e.type] || 0) + 1;
  const r = EventSchemas.safeParse(e);
  if (!r.success) { failed++; console.log('INVALID', e.type, JSON.stringify(r.error.issues).slice(0, 300)); }
}
const text = events.filter(e => e.type === 'TEXT_MESSAGE_CONTENT').map(e => e.delta).join('');
const last = events.at(-1)?.type;
console.log('events:', JSON.stringify(counts));
console.log('ends with RUN_FINISHED:', last === 'RUN_FINISHED', '| <a2ui-json> block:', text.includes('<a2ui-json>'));
if (last !== 'RUN_FINISHED') failed++;
process.exit(failed ? 1 : 0);
