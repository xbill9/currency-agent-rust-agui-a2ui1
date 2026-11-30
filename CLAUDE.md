# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Layout that is easy to get wrong

- Two separate Cargo crates, no workspace: the root (`currency-agent`: lib + `src/main.rs` agent + `src/bin/test_client.rs`) and `mcp-server/`. Run clippy/fmt/build for `mcp-server` with `--manifest-path mcp-server/Cargo.toml`.
- Live frontends: `frontend/frontend/` (Vite + `@a2ui/lit`, its Dockerfile is `frontend/frontend/Dockerfile`) and `frontend-react/` (Next.js + CopilotKit + `@a2ui/react`).
- Leftovers from other projects, not part of this app: `frontend/Dockerfile`, `frontend/Makefile`, `frontend/README.md` (Python "AI Course Creator"), and `frontend-react/scripts/`, `frontend-react/docker/`, `frontend-react/docker-compose.test.yml`, `frontend-react/fixtures/` (CopilotKit ADK starter). Do not build, run or "fix" them.
- `src/express/` is a Rust port of the Python `a2ui-agent-sdk` (version in `tests/a2ui_conformance/SOURCE.txt`). Port upstream changes; do not redesign. Vendored files under `tests/a2ui_conformance/` and `src/express/*_v1_0.json` are re-copied from upstream, never edited.

## Protocols on one endpoint

- `POST /` on the agent (port 10000) serves both A2A and AG-UI: a body with `jsonrpc` is A2A, anything else is an AG-UI run.
- A2A: the `A2A-Version` header picks the handler. `1.0` (or a PascalCase 1.0 method name) → `src/a2a.rs`; no header or `0.3` → the 0.3 handlers in `src/main.rs`; any other version → `-32009`. Keep the 0.3 path working.
- A2UI over A2A follows the A2UI A2A extension v1.0: views are DataParts with `metadata.mimeType = "application/a2ui+json"`, sent only when the message carries `metadata.a2uiRendererCapabilities["1.0"]`; otherwise plain text.
- A2UI over AG-UI: views travel inside the text as `<a2ui-json>[...1.0 messages...]</a2ui-json>`; both UIs split on that tag. CopilotKit's own A2UI middleware speaks v0.9 and stays off.
- The model writes Express `<a2ui>` blocks; rate figures come only from the server-side macros (`RateCard`, `RateHistoryChart` in `src/currency_ui.rs`), never from the model.

## Checks

- `make test` proves nothing: it ignores failures and `test_client` only speaks A2A 0.3 with no assertions. Use `/verify`.
- `cargo test --test express_conformance -- --nocapture`: compiler 132/135 is expected (3 v0.9-only cases are listed known gaps); any other drop is a regression.
- `cargo test --test currency_ui -- --ignored` calls the live Frankfurter API.
- `python3 tests/a2a_v1_sdk_check.py [AGENT_URL]` needs a running agent and `a2a-sdk[http-server]==1.3.1` in the system Python; it calls Gemini.
- `frontend-react` must keep building without `typescript.ignoreBuildErrors` and installing without `--legacy-peer-deps`.

## Running and deploying

- The agent reads `GOOGLE_API_KEY` or `GEMINI_API_KEY` from `.env` (dotenvy). `GOOGLE_GENAI_USE_VERTEXAI` in the Makefile is unused: the agent only calls the Gemini API with a key.
- Do not stop services with `pkill -f <pattern>` inside a compound command; it can match and kill the shell running it. Kill by the PID listening on the port.
- After a change is tested and pushed, redeploy the Cloud Run services it touched (project `comglitn`, region `us-central1`) and test the live URLs. Use `/deploy`.
