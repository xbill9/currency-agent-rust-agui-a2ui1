---
name: verify
description: Run the full check sequence for this repo (Rust tests and lints for both crates, both frontends' type checks and builds, then live A2A 1.0 and AG-UI 1.0 checks against a running agent). Use before committing or deploying a change, or when asked to verify, test or check the work.
---

Run each step and report its result verbatim (pass counts, error lines). Stop at the first failure, fix it, and rerun that step. Run from the repo root unless a step says otherwise.

1. Rust, root crate:
   - `cargo fmt --all -- --check`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test`
   - `cargo test --test express_conformance -- --nocapture`: expect compiler 132/135 with exactly 3 known gaps and response_parser 38/38. Fewer passes is a regression.
2. Rust, MCP server:
   - `cargo fmt --manifest-path mcp-server/Cargo.toml --all -- --check`
   - `cargo clippy --manifest-path mcp-server/Cargo.toml --all-targets -- -D warnings`
3. Frontends, only if files under them changed:
   - `frontend-react/`: `npx tsc --noEmit`, then `npm run build`. The build must pass with no `ignoreBuildErrors`.
   - `frontend/frontend/`: `npx tsc --noEmit`, then `npm run build`.
   - If `node_modules` is missing: `npm ci` (React: also `--ignore-scripts`). Never add `--legacy-peer-deps`.
4. Live protocol checks. Rebuild and restart the local agent first:
   - `cargo build --bin currency-agent`
   - Kill the PID that `ss -ltnp` shows on port 10000. Never use `pkill -f`.
   - Start `./target/debug/currency-agent` in the background, logging to `agent.log`, and wait for `curl localhost:10000/health`.
   - The MCP server must be running on 8080; if it is not, use `make start`.
   - A2A 1.0: `python3 tests/a2a_v1_sdk_check.py` must report `0 failure(s)`. If `a2a` is missing: `python3 -m pip install "a2a-sdk[http-server]==1.3.1"` (system Python, no virtualenv).
   - A2A 0.3 still works: POST `{"jsonrpc":"2.0","id":1,"method":"message/send","params":{"message":{"role":"user","messageId":"m1","parts":[{"kind":"text","text":"How much is 5 USD in EUR?"}]}}}` to `localhost:10000/` with no `A2A-Version` header; expect `"state":"completed"`.
   - AG-UI 1.0: `cd frontend-react && node agui-event-check.mjs` must exit 0.
5. If a UI changed, open it in the browser and confirm a real chat reply draws (a rate card and a line chart), not just HTTP 200:
   - vanilla UI: `localhost:4173`, after rebuilding and running `vite preview`
   - React UI: `localhost:3000`

The live checks in step 4 call Gemini, roughly ten requests in total.
