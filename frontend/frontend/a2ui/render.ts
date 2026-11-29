// Renders A2UI 1.0 blocks with the official Lit renderer.
//
// The Rust agent compiles the model's Express output and sends each block in
// the message text as `<a2ui-json>[...messages...]</a2ui-json>`. Each block
// gets its own MessageProcessor, so every chat turn's surfaces stay separate.

import '@a2ui/lit'; // registers <a2ui-surface>
import { MessageProcessor, type ActionPayload } from '@a2ui/web_core';
import { basicCatalog, injectBasicCatalogStyles, setMarkdownRenderer } from '@a2ui/web_core/catalogs/basic/v1';
import { renderMarkdown } from '@a2ui/markdown-it';
import { chartsCatalog } from './charts';

export type Segment = { kind: 'text'; text: string } | { kind: 'a2ui'; messages: unknown[] } | { kind: 'pending' };

const OPEN = '<a2ui-json>';
const CLOSE = '</a2ui-json>';

let ready = false;
function setup() {
    if (ready) return;
    injectBasicCatalogStyles();
    setMarkdownRenderer(renderMarkdown);
    ready = true;
}

/** Splits agent text into prose and A2UI blocks; an unclosed block is still streaming. */
export function splitA2ui(text: string): Segment[] {
    const out: Segment[] = [];
    let i = 0;
    while (i < text.length) {
        const start = text.indexOf(OPEN, i);
        if (start === -1) {
            out.push({ kind: 'text', text: text.slice(i) });
            break;
        }
        if (start > i) out.push({ kind: 'text', text: text.slice(i, start) });
        const end = text.indexOf(CLOSE, start + OPEN.length);
        if (end === -1) {
            out.push({ kind: 'pending' });
            break;
        }
        try {
            const parsed = JSON.parse(text.slice(start + OPEN.length, end));
            if (Array.isArray(parsed) && parsed.length > 0) out.push({ kind: 'a2ui', messages: parsed });
        } catch {
            out.push({ kind: 'text', text: '(The view could not be read.)' });
        }
        i = end + CLOSE.length;
    }
    return out.filter(s => s.kind !== 'text' || s.text.trim() !== '');
}

/** Renders one block of 1.0 messages. Button actions are handed to `onAction`. */
export function renderA2uiBlock(messages: unknown[], onAction: (action: ActionPayload) => void): HTMLElement {
    setup();
    const host = document.createElement('div');
    host.className = 'a2ui-block';
    const processor = new MessageProcessor([basicCatalog, chartsCatalog] as any, onAction);
    const mount = (surface: any) => {
        const el = document.createElement('a2ui-surface') as HTMLElement & { surface: unknown };
        el.surface = surface;
        el.dataset.surfaceId = surface.id;
        host.appendChild(el);
    };
    processor.onSurfaceCreated(mount);
    processor.onSurfaceDeleted((surface: any) => {
        host.querySelector(`a2ui-surface[data-surface-id="${CSS.escape(surface.id)}"]`)?.remove();
    });
    try {
        processor.processMessages(messages as any);
    } catch (e) {
        const err = document.createElement('p');
        err.className = 'a2ui-error';
        err.textContent = `A2UI render error: ${e instanceof Error ? e.message : String(e)}`;
        host.appendChild(err);
    }
    return host;
}
