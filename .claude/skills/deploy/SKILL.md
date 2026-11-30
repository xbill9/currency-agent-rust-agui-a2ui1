---
name: deploy
description: Redeploy the Cloud Run services a change touched (currency-agent, currency-mcp, currency-ui, currency-vanilla-ui in project comglitn, us-central1) and test the live URLs. Use after a change has passed /verify and been pushed, or when asked to deploy.
---

1. Work out which services changed, from `git diff --name-only <last deployed commit>..HEAD` or the files changed in this task:

   | Changed paths | Service | Deploy from |
   |---|---|---|
   | `src/`, `Cargo.toml`, `Cargo.lock`, root `Dockerfile` | `currency-agent` | repo root |
   | `mcp-server/` | `currency-mcp` | `mcp-server/` |
   | `frontend-react/` | `currency-ui` | `frontend-react/` |
   | `frontend/frontend/` | `currency-vanilla-ui` | `frontend/frontend/` |

   Docs, tests and leftover files (see CLAUDE.md) deploy nothing.

2. Deploy each service with its own single Bash call, in this form and nothing chained before it:

   ```
   cd /home/xbill/currency-agent-rust-agui-a2ui1/<dir> && gcloud run deploy <service> --source . --project comglitn --region us-central1 --quiet 2>&1 | tail -2
   ```

   - Use a 600000 ms timeout and run in the foreground.
   - Existing services keep their env vars, secrets and flags: do not pass them again.
   - Calls for different services can run in parallel.
   - A Rust release build of `currency-agent` takes about 6 minutes on Cloud Build.
   - If a deploy prints nothing new for 10 minutes, check `gcloud builds list --project comglitn --region us-central1 --limit 3`. A deploy can hang before upload; stop it rather than wait.

3. Test what was deployed. Each URL is `https://<service>-fgasxpwzoq-uc.a.run.app`.
   - Agent: `GET /health` returns ok, then run `python3 tests/a2a_v1_sdk_check.py https://currency-agent-fgasxpwzoq-uc.a.run.app`; expect `0 failure(s)`.
   - React UI: POST an AG-UI run to `/api/copilotkit/agent/currency_agent/run`.
   - Vanilla UI: POST an AG-UI run to `/agent`.
   - For both UIs, use the body `{"threadId":"z","runId":"z","messages":[{"id":"m1","role":"user","content":"USD to JPY trend, last 30 days"}],"tools":[],"context":[],"state":{},"forwardedProps":{}}`, and expect `RUN_FINISHED` and a `LineChart` in the stream.
   - A first request after idle can take 10 s or more (cold start). Use `-m 150`.

4. Report each deployed service with its revision name and the live test results, quoted.

First-time setup of a service (secrets, `AGENT_URL`, UI CPU/memory) is in `cloudbuild.yaml`; `make deploy` runs that full pipeline.
