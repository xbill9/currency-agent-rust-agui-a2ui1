# 💵💱💶 Currency Agent (Rust + Frontend + A2UI 1.0)

[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)

A high-performance sample agent demonstrating Rust + Model Context Protocol (MCP) + Agent-to-User Interface (A2UI) working together.

![A2UI Mockup Interface](images/a2ui_interface_mockup.png)

## A2UI 1.0: Express and Server-Side Macros in Rust

This copy of `currency-agent-rust-agui` runs on [A2UI 1.0](https://a2ui.org). The official agent SDKs are Python, TypeScript and Dart, so the Express format and server-side macros are ported to Rust in `src/express/`, following the Python SDK `a2ui-agent-sdk` 0.12.1. As in 0.12, components carry the v1.0 envelope keys with an `@` prefix (`@catalogId`, `@metadata`, `@checks`); the macro expander also reads the legacy bare keys from a macro instance.

- **Express compiler and response parser** (`src/express/syntax.rs`, `normalize.rs`, `catalog.rs`, `compiler.rs`, `response.rs`). The model writes compact `<a2ui>` blocks; the agent compiles them into A2UI 1.0 messages against the v1.0 Basic catalog, the currency charts catalog and the macro catalog.
- **Server-side macros** (`src/express/macros.rs`, `src/currency_ui.rs`). `RateCard(from, to, amount)` and `RateHistoryChart(from, to, days)` are components the model calls in one line. The Rust server fetches the rates from the Frankfurter API and expands each call into Basic `Card`/`Column`/`Text`/`Divider` and the custom `LineChart`, so rate figures never pass through the model. Currency codes are checked and the day count clamped before any request.
- **Prompt** (`src/express/prompt.rs`). The Express contract and the positional signatures are generated from the catalogs. The 1,200-line hand-written v0.9 JSON schema prompt in `src/main.rs` is gone.
- **React UI.** Each compiled block reaches the browser as `<a2ui-json>[...]</a2ui-json>` and is rendered by `@a2ui/react` 0.16.1 with `@a2ui/web_core/v1_0` 0.16.1 (CopilotKit 1.90.2, `@ag-ui/client` 1.0.5) (`frontend-react/src/components/A2uiMessages.tsx`), in the chat and in the dashboard viewport. CopilotKit's A2UI middleware speaks v0.9, so it is turned off.

#### Conformance

The upstream Express conformance suites from the `python/a2ui-agent-sdk/v0.12.1` release are vendored in `tests/a2ui_conformance/` (Apache-2.0) and run with `cargo test --test express_conformance -- --nocapture`:

| Suite | Passed | Known gaps |
|---|---|---|
| `agent/express/compiler.yaml` | 132 of 135 | 3 cases that load a v0.9 catalog; the port targets v1.0 only |
| `agent/express/response_parser.yaml` | 38 of 38 | none |

Not ported: the streaming parser, the decompiler, Direct JSON and the experimental formats. After macro expansion, messages are checked structurally (catalog, required and declared properties, child ids) rather than against the full JSON Schema.

`cargo test --test currency_ui -- --ignored` runs the two macro tests that call the live Frankfurter API.

#### Measured on 2026-11-11 (`gemini-2.5-flash`, one run each)

| Request | Path | Result |
|---|---|---|
| USD to JPY trend, last 30 days | AG-UI, direct to the agent | `RateHistoryChart` card with line chart, 2.1 s |
| How much is 250 USD in EUR? (follow-up turn) | React UI | `RateCard`: 250.00 USD = 224.68 EUR |
| Convert 1500 CAD to USD | A2A 0.3 `message/send` | `RateCard`: 1,500.00 CAD = 1,053.76 USD |

- **Vanilla UI** (`frontend/frontend/`). Calls the agent over AG-UI and renders each block with the official Lit renderer: `@a2ui/lit` 0.16.0 `<a2ui-surface>`, the v1.0 Basic catalog from `@a2ui/web_core` 0.16.1, and `BarChart`/`LineChart` ported to Lit in `a2ui/charts.ts`.

## Overview

The Currency Agent project showcases the capabilities of a pure compiled Rust backend and high-performance, responsive client-side Web UIs. It is a multi-protocol agent system that converts currencies, fetches real-time rates, and streams rich, interactive user interfaces in real-time.

### 🔑 Key Protocols & Ecosystem

1. **Model Context Protocol (MCP):** 
   Standardizes how the agent integrates tools. Our Rust MCP server (`mcp-server/src/main.rs`) exposes `get_exchange_rate` on port `8080`, calling the [Frankfurter API](https://www.frankfurter.dev/) for real-time rates.
2. **Agent-to-Agent (A2A) Protocol 1.0.1:** 
   `src/a2a.rs` serves the A2A 1.0 JSON-RPC binding on `POST /`: `SendMessage`, `SendStreamingMessage`, `GetTask`, `ListTasks`, `CancelTask` and `SubscribeToTask`, with the 1.0 agent card at `/.well-known/agent-card.json`. The `A2A-Version` header selects the protocol: `1.0` uses these handlers, no header or `0.3` keeps the 0.3 methods (`message/send`, `tasks/get`), and any other version gets `VersionNotSupportedError` (-32009). Push notifications and the extended agent card are not offered.

   A2UI travels over A2A with the [A2UI A2A extension v1.0](https://a2ui.org/a2a-extension/a2ui/v1.0): when a message carries `metadata.a2uiRendererCapabilities["1.0"]`, each view is a DataPart tagged `application/a2ui+json`; otherwise the reply is plain text.

   `python3 tests/a2a_v1_sdk_check.py` runs 27 checks against a running agent with the official `a2a-sdk` 1.3.1 client (`pip install "a2a-sdk[http-server]==1.3.1"`); all 27 pass.
3. **Agent-to-User Interface (A2UI):** 
   Defines the schema for rich UI blocks (cards, rates tables, charts) generated by the agent and parsed dynamically by the frontend client.
4. **AG-UI 1.0:** 
   The agent serves AG-UI runs on the same `POST /` (bodies without `jsonrpc`): `RUN_STARTED`, `TEXT_MESSAGE_START`/`CONTENT`/`END`, `RUN_FINISHED`, and `RUN_ERROR` when the model call fails. Every event validates against the `@ag-ui/core` 1.0.5 schemas.

---

## 🏗️ Architecture

```mermaid
graph TD
    %% Styling
    classDef client fill:#e3f2fd,stroke:#1565c0,stroke-width:2px,color:#0d47a1;
    classDef agent fill:#f1f8e9,stroke:#558b2f,stroke-width:2px,color:#33691e;
    classDef llm fill:#ede7f6,stroke:#651fff,stroke-width:2px,color:#4a148c;
    classDef mcp fill:#fff3e0,stroke:#ef6c00,stroke-width:2px,color:#e65100;
    classDef external fill:#fafafa,stroke:#9e9e9e,stroke-width:2px,color:#212121;
    classDef ui fill:#f3e5f5,stroke:#8e24aa,stroke-width:2px,color:#7b1fa2;

    %% Nodes
    Browser["User Web Browser<br/>(Currency Intellect Frontend)"]:::client
    A2UIEngine["A2UI 1.0 Renderer<br/>(@a2ui/lit or @a2ui/react)"]:::ui
    AgentServer["Rust A2A Agent Server<br/>(src/main.rs)"]:::agent
    A2UISchema["A2UI Schema Manager<br/>(SYSTEM_INSTRUCTION in src/main.rs)"]:::ui
    Gemini["Google Gemini API<br/>(gemini-2.5-flash)"]:::llm
    MCPServer["Rust MCP Server<br/>(mcp-server/src/main.rs)"]:::mcp
    FrankAPI["Frankfurter API<br/>(api.frankfurter.dev)"]:::external

    %% Connections and Protocols
    Browser -->|"1. A2A Protocol / HTTP<br/>(Port 10000 - proxied)"| AgentServer
    AgentServer -->|"2. Gemini API / HTTPS<br/>(With A2UI instructions)"| Gemini
    AgentServer -->|"3. Model Context Protocol / SSE<br/>(Port 8080)"| MCPServer
    MCPServer -->|"4. HTTP REST / JSON"| FrankAPI

    %% Response cycle
    FrankAPI -.->|Rates JSON| MCPServer
    MCPServer -.->|Tool Output| AgentServer
    AgentServer -.->|Updated Context| Gemini
    Gemini -.->|"5. Text response with A2UI block"| AgentServer
    AgentServer -.->|"6. Delivery to Browser<br/>(A2A Protocol / JSON response)"| Browser
    Browser -->|"7. Pass JSON to engine"| A2UIEngine
    A2UIEngine -.->|"8. Render dynamic cards/tables"| Browser

    subgraph Frontend Application
        Browser
        A2UIEngine
    end

    subgraph Rust Agent Ecosystem
        AgentServer
        A2UISchema
    end

    subgraph Model Context Protocol
        MCPServer
    end
```

For more comprehensive architectural and component breakdown, see [architecture_diagram.md](architecture_diagram.md).

---

## 🎨 Dual Frontend User Interfaces

Our project provides two distinct user interfaces for interacting with the Currency Agent:

1. **Vanilla TS Frontend (A2UI Dashboard):**
   * Located at `frontend/frontend/`.
   * Dark dashboard that sends chat over AG-UI to the agent and renders the `<a2ui-json>` A2UI 1.0 blocks with `@a2ui/lit`.
   * Runs on port `4173`. `/agent` is proxied to `localhost:10000` (set `AGENT_URL` to change it); the Server Config panel takes a remote agent URL, which the agent allows through CORS.
2. **React Frontend (CopilotKit Companion):**
   * Located at `frontend-react/`.
   * A high-fidelity Next.js application equipped with Tailwind CSS and CopilotKit for interactive, copilot-driven chat features.
   * Runs on port `3000`.

---

## 🛠️ Interactive A2UI Demo Sandbox

The vanilla UI has an **A2UI Demo Sandbox**: three replies captured from the agent on 2026-11-29 (`frontend/frontend/a2ui/demos.ts`), replayed through the same 1.0 renderer. No API key or agent is needed.

To launch the sandbox:
1. **Install dependencies:** `make frontend-install`
2. **Build and preview:** `make frontend`
3. **Open browser:** Navigate to `http://localhost:4173`
4. Click **Demo 1: Rate card**, **Demo 2: 7-day trend chart** or **Demo 3: Compare three currencies**.

---

## 🚀 Getting Started (Live Flow)

### Prerequisites

* [Rust / Cargo](https://www.rust-lang.org/tools/install)
* Node.js & npm (for building and serving the frontends)
* Google GenAI API Key (from [Google AI Studio](https://aistudio.google.com/apikey))

### Configuration

Create a `.env` file in the root directory:

```env
GOOGLE_API_KEY=your_gemini_api_key_here
GOOGLE_GENAI_USE_VERTEXAI=FALSE
GENAI_MODEL=gemini-2.5-flash
```

### Local Commands (Makefile)

Manage all services using the provided `Makefile`. To view all available commands:

```bash
make help
```

#### 1. Quick Install
Install all node dependencies and compile Rust binaries:
```bash
make install
```

#### 2. Start Services (Background)
Launch both the Rust MCP Server (port `8080`) and the Rust Currency Agent (port `10000`):
```bash
make start
```
Check status or logs:
```bash
make status
tail -f agent.log
tail -f mcp.log
```

#### 3. Run the Vanilla TS Dashboard (A2UI Live Rendering)
```bash
make frontend
```
Navigate to `http://localhost:4173` in your browser. Ask the agent to convert currencies (e.g., `"convert 100 USD to EUR"`).

#### 4. Run the React Next.js Copilot UI
```bash
make react-ui
```
Navigate to `http://localhost:3000` in your browser.

#### 5. Stop All Services
```bash
make stop
```

---

## 🧪 Testing

Run compiling, background process launching, test client queries, and clean teardown in one command:

```bash
make test
```

## 📄 License

This project is licensed under the Apache 2.0 License - see the [LICENSE](LICENSE) file for details.
