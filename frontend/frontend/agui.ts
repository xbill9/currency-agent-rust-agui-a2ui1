// Minimal AG-UI client: POSTs a run to the agent and reads its event stream.

export type ChatMessage = { id: string; role: 'user' | 'assistant'; content: string };

export type AgentEvent = { type: string; [key: string]: unknown };

export async function runAgent(
    url: string,
    threadId: string,
    messages: ChatMessage[],
    onEvent: (event: AgentEvent) => void,
    signal?: AbortSignal,
): Promise<string> {
    const res = await fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'text/event-stream' },
        body: JSON.stringify({
            threadId,
            runId: crypto.randomUUID(),
            messages,
            tools: [],
            context: [],
            state: {},
            forwardedProps: {},
        }),
        signal,
    });
    if (!res.ok || !res.body) throw new Error(`Agent returned HTTP ${res.status}`);

    const reader = res.body.pipeThrough(new TextDecoderStream()).getReader();
    let buffer = '';
    let text = '';
    for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        buffer += value;
        let sep: number;
        while ((sep = buffer.indexOf('\n\n')) !== -1) {
            const frame = buffer.slice(0, sep);
            buffer = buffer.slice(sep + 2);
            const data = frame
                .split('\n')
                .filter(l => l.startsWith('data:'))
                .map(l => l.slice(5).trimStart())
                .join('\n');
            if (!data) continue;
            const event = JSON.parse(data) as AgentEvent;
            if (event.type === 'TEXT_MESSAGE_CONTENT' && typeof event.delta === 'string') text += event.delta;
            if (event.type === 'RUN_ERROR') throw new Error(String(event.message ?? 'Agent run failed'));
            onEvent(event);
        }
    }
    return text;
}
