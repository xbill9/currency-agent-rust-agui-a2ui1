import { marked } from 'marked';
import type { ActionPayload } from '@a2ui/web_core';
import { runAgent, type ChatMessage } from './agui';
import { renderA2uiBlock, splitA2ui } from './a2ui/render';
import { DEMOS } from './a2ui/demos';
import './style.css';

// DOM Elements
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const chatForm = $<HTMLFormElement>('chat-form');
const chatInput = $<HTMLInputElement>('chat-input');
const sendButton = $<HTMLButtonElement>('send-button');
const chatMessages = $('chat-messages');
const welcomeScreen = $('welcome-screen');
const sessionBadge = $('session-badge');
const clearChatBtn = $<HTMLButtonElement>('clear-chat');

const agentUrlInput = $<HTMLInputElement>('agent-url');
const toggleConfigBtn = $<HTMLButtonElement>('toggle-config');
const configContent = $('config-content');
const agentDot = $('status-agent-dot');
const agentStatusLabel = $('status-agent-label');

const calcAmount = $<HTMLInputElement>('calc-amount');
const calcFrom = $<HTMLSelectElement>('calc-from');
const calcTo = $<HTMLSelectElement>('calc-to');
const calcSwap = $<HTMLButtonElement>('calc-swap');
const calcAskBtn = $<HTMLButtonElement>('calc-ask-btn');

const refreshRatesBtn = $<HTMLButtonElement>('refresh-rates');
const ratesList = $('rates-list');
const ratesLoader = $('rates-loader');

const liveProgressBar = $('live-progress-bar');
const progressText = $('progress-text');

const devLogDrawer = $('dev-log-drawer');
const toggleDrawerBtn = $<HTMLButtonElement>('toggle-drawer');
const rawLogsPre = $('raw-logs-pre');
const clearLogsBtn = $<HTMLButtonElement>('clear-logs');

// The agent is reached through the dev/preview server's /agent proxy unless
// another URL is saved (the agent sends CORS headers, so a remote URL works).
const DEFAULT_AGENT_URL = '/agent';
const AGENT_URL_KEY = 'currency-intellect.agent-url';
agentUrlInput.value = localStorage.getItem(AGENT_URL_KEY) || DEFAULT_AGENT_URL;

let threadId = crypto.randomUUID();
let history: ChatMessage[] = [];
let busy = false;
sessionBadge.textContent = `Thread: ${threadId.slice(0, 8)}`;

function agentUrl(): string {
    return agentUrlInput.value.trim() || DEFAULT_AGENT_URL;
}

function joinUrl(base: string, path: string): string {
    return base.replace(/\/+$/, '') + path;
}

async function checkAgentHealth() {
    agentDot.className = 'status-dot';
    try {
        const res = await fetch(joinUrl(agentUrl(), '/health'), { signal: AbortSignal.timeout(5000) });
        agentDot.className = res.ok ? 'status-dot green' : 'status-dot red';
        agentStatusLabel.textContent = res.ok ? 'Rust agent: reachable' : `Rust agent: HTTP ${res.status}`;
    } catch {
        agentDot.className = 'status-dot red';
        agentStatusLabel.textContent = 'Rust agent: unreachable';
    }
}

agentUrlInput.addEventListener('change', () => {
    const value = agentUrlInput.value.trim();
    if (value && value !== DEFAULT_AGENT_URL) localStorage.setItem(AGENT_URL_KEY, value);
    else localStorage.removeItem(AGENT_URL_KEY);
    checkAgentHealth();
});

// Latest ECB rates from the Frankfurter API for the sidebar.
async function fetchLiveRates() {
    ratesLoader.style.display = 'block';
    ratesList.innerHTML = '';
    try {
        const response = await fetch('https://api.frankfurter.dev/v1/latest?from=USD');
        if (!response.ok) throw new Error('Failed to fetch from Frankfurter API');
        const data = await response.json();
        ratesLoader.style.display = 'none';
        for (const cur of ['EUR', 'GBP', 'JPY', 'CAD', 'AUD']) {
            const rate = data.rates[cur];
            if (!rate) continue;
            const item = document.createElement('div');
            item.className = 'rate-item';
            item.innerHTML = `
                <span class="rate-item-pair">USD / ${cur}</span>
                <span class="rate-item-val">${rate.toFixed(4)}</span>`;
            item.title = `ECB reference rate for ${data.date}`;
            item.addEventListener('click', () => {
                chatInput.value = `Show the USD to ${cur} trend over the last 30 days`;
                chatInput.focus();
            });
            ratesList.appendChild(item);
        }
    } catch (e) {
        ratesLoader.style.display = 'none';
        ratesList.innerHTML = '<div class="badge rates-error">Rates temporarily unavailable</div>';
        console.error('Failed to fetch live rates:', e);
    }
}

toggleConfigBtn.addEventListener('click', () => {
    configContent.classList.toggle('hidden');
    toggleConfigBtn.classList.toggle('open');
});

toggleDrawerBtn.addEventListener('click', () => {
    devLogDrawer.classList.toggle('collapsed');
});

clearLogsBtn.addEventListener('click', () => {
    rawLogsPre.textContent = 'Logs cleared.';
});

function logEvent(type: string, message: unknown) {
    const timestamp = new Date().toLocaleTimeString();
    const clean = typeof message === 'string' ? message : JSON.stringify(message);
    const line = `[${timestamp}] [${type}] ${clean}`;
    if (rawLogsPre.textContent === 'No events logged yet.' || rawLogsPre.textContent === 'Logs cleared.') {
        rawLogsPre.textContent = line;
    } else {
        rawLogsPre.textContent += `\n${line}`;
    }
    rawLogsPre.scrollTop = rawLogsPre.scrollHeight;
}

function getFormattedTime(): string {
    return new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

/** A2UI button actions become the next chat message. */
function onA2uiAction(action: ActionPayload) {
    const p = (action.context ?? {}) as Record<string, unknown>;
    logEvent('A2UI action', { name: action.name, context: p });
    let msg: string;
    if (action.name === 'convert') msg = `Convert ${p.amount ?? 1} ${p.from ?? 'USD'} to ${p.to ?? 'EUR'}`;
    else if (action.name === 'show_trends') msg = `Show exchange rate trends for ${p.from ?? 'USD'} to ${p.to ?? 'EUR'}`;
    else msg = `Run action: ${action.name}`;
    send(msg);
}

/** Fills a bubble with prose (markdown) and A2UI 1.0 surfaces. */
function renderAgentContent(bubble: HTMLElement, text: string) {
    bubble.innerHTML = '';
    const segments = splitA2ui(text);
    for (const seg of segments) {
        if (seg.kind === 'text') {
            const div = document.createElement('div');
            div.className = 'agent-prose';
            div.innerHTML = marked.parse(seg.text, { async: false }) as string;
            bubble.appendChild(div);
        } else if (seg.kind === 'a2ui') {
            bubble.appendChild(renderA2uiBlock(seg.messages, onA2uiAction));
        } else {
            const p = document.createElement('p');
            p.className = 'a2ui-pending';
            p.textContent = 'Building view…';
            bubble.appendChild(p);
        }
    }
    if (segments.length === 0) bubble.textContent = '(No reply.)';
}

function appendMessage(role: 'user' | 'agent', text: string): HTMLElement {
    if (welcomeScreen.style.display !== 'none') welcomeScreen.style.display = 'none';

    const row = document.createElement('div');
    row.className = `message-row ${role}`;
    const bubble = document.createElement('div');
    bubble.className = 'message-bubble';
    if (role === 'agent') renderAgentContent(bubble, text);
    else bubble.textContent = text;

    const info = document.createElement('div');
    info.className = 'message-info';
    info.innerHTML = `<span>${role === 'user' ? 'You' : 'Agent'}</span> • <span>${getFormattedTime()}</span>`;

    row.appendChild(bubble);
    chatMessages.appendChild(row);
    chatMessages.appendChild(info);
    chatMessages.scrollTop = chatMessages.scrollHeight;
    return bubble;
}

function setBusy(on: boolean, status = '') {
    busy = on;
    chatInput.disabled = on;
    sendButton.disabled = on;
    liveProgressBar.classList.toggle('hidden', !on);
    if (status) progressText.textContent = status;
    if (!on) chatInput.focus();
}

const STATUS: Record<string, string> = {
    RUN_STARTED: '⚙️ Agent run started…',
    TEXT_MESSAGE_START: '✍️ Agent is replying…',
    TEXT_MESSAGE_CONTENT: '✍️ Agent is replying…',
    TEXT_MESSAGE_END: '🎨 Rendering A2UI view…',
    RUN_FINISHED: '✅ Done',
};

async function send(message: string) {
    if (!message || busy) return;
    appendMessage('user', message);
    history.push({ id: crypto.randomUUID(), role: 'user', content: message });
    setBusy(true, '🚀 Connecting to the Rust agent…');
    logEvent('Request', `POST ${agentUrl()} — "${message}"`);

    let bubble: HTMLElement | null = null;
    let counts: Record<string, number> = {};
    try {
        const reply = await runAgent(agentUrl(), threadId, history, event => {
            counts[event.type] = (counts[event.type] ?? 0) + 1;
            if (event.type !== 'TEXT_MESSAGE_CONTENT') logEvent('SSE', event.type);
            if (STATUS[event.type]) progressText.textContent = STATUS[event.type];
        });
        logEvent('SSE', `${counts.TEXT_MESSAGE_CONTENT ?? 0} TEXT_MESSAGE_CONTENT events`);
        bubble = appendMessage('agent', reply);
        history.push({ id: crypto.randomUUID(), role: 'assistant', content: reply });
        const blocks = splitA2ui(reply).filter(s => s.kind === 'a2ui').length;
        logEvent('Result', `${reply.length} chars, ${blocks} A2UI block(s)`);
    } catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        logEvent('Error', msg);
        if (!bubble) {
            const b = appendMessage('agent', '');
            b.innerHTML = '';
            const p = document.createElement('p');
            p.className = 'agent-error';
            p.textContent = `Could not reach the agent at ${agentUrl()}: ${msg}`;
            b.appendChild(p);
        }
        // Keep history consistent: drop the user turn that got no answer.
        history.pop();
        checkAgentHealth();
    } finally {
        setBusy(false);
    }
}

chatForm.addEventListener('submit', e => {
    e.preventDefault();
    const message = chatInput.value.trim();
    chatInput.value = '';
    send(message);
});

document.querySelectorAll<HTMLElement>('.suggestion-card').forEach(card => {
    card.addEventListener('click', () => send(card.dataset.query || ''));
});

// Sandbox: replay replies captured from the agent, no API key needed.
document.querySelectorAll<HTMLElement>('[data-demo]').forEach(btn => {
    btn.addEventListener('click', () => {
        const demo = DEMOS[btn.dataset.demo || ''];
        if (!demo) return;
        appendMessage('user', demo.query);
        appendMessage('agent', demo.reply);
        logEvent('Sandbox', `Replayed captured reply "${btn.dataset.demo}"`);
    });
});

calcSwap.addEventListener('click', () => {
    [calcFrom.value, calcTo.value] = [calcTo.value, calcFrom.value];
});

calcAskBtn.addEventListener('click', () => {
    const amount = calcAmount.value.trim();
    if (!amount || isNaN(Number(amount))) return;
    send(`How much is ${amount} ${calcFrom.value} in ${calcTo.value}?`);
});

clearChatBtn.addEventListener('click', () => {
    chatMessages.innerHTML = '';
    welcomeScreen.style.display = 'flex';
    chatMessages.appendChild(welcomeScreen);
    history = [];
    threadId = crypto.randomUUID();
    sessionBadge.textContent = `Thread: ${threadId.slice(0, 8)}`;
});

refreshRatesBtn.addEventListener('click', fetchLiveRates);

checkAgentHealth();
fetchLiveRates();
