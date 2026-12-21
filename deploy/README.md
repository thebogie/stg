# Deploy

This directory is **self-contained** for production: copy the whole `deploy/` folder to the server and run from there. No repo clone required on the server.

**Release procedure (gate, SHA tag, rsync, verify):** [docs/RELEASE.md](../docs/RELEASE.md). This file describes the contents of `deploy/` and the server-side commands.

---

## Production (server)

### One-time setup

1. Copy `deploy/` to the server (`/home/thebogie/stg/deploy/` on the current host). Do **not** copy local **`data/`** from a dev machine; production data lives at **`VOLUME_PATH`** on the server (absolute path).
2. Create env: `cp config/env.prod.template config/.env.prod` and edit `config/.env.prod`: set **`VOLUME_PATH`** to an absolute path **outside** the deploy folder (current host: `/home/thebogie/stg/data`), plus passwords, etc. Compose will create `surrealdb_data`, `redis_data`, `backend_data` under that path.
   - Optional contest thumbnails (WebP, resized server-side) live under **`${VOLUME_PATH}/backend_data/contest-images/`** as `{contest_key}.webp` (list, ~160px) and `{contest_key}.detail.webp` (lightbox, ~512px). Re-upload after deploy to generate detail files for older contests.
3. (Optional) Install hourly SurrealDB backup cron: from `deploy/` run `sudo ./setup_cron_backup_for_surreal.sh`.

### Deploy / update

From the **deploy/** directory on the server:

```bash
sudo ./deploy_stg.sh <sha>
```

- `<sha>` = short git SHA that **Production CI/CD** tagged on GHCR (example: `0013844`). Use the same SHA for backend, frontend, and Playwright worker. Do not use the local gate `BUILD_VERSION`.
- Script: pulls backend, frontend, and Playwright worker images from GHCR → keeps SurrealDB+Redis up → pre-deploy backup → stops app containers → runs pending `deploy/migrations/*.surql` → starts full stack → waits for `/health` and checks `/version`.
- Deploy aborts if backup, migration, health, or version check fails.
- Laptop wrapper: `./scripts/release.sh <sha>` ([docs/RELEASE.md](../docs/RELEASE.md)).

Tauri production API URL: **env.tauri.prod.template** and [front/tauri/README.md](../front/tauri/README.md). Full release steps: [docs/RELEASE.md](../docs/RELEASE.md).

### Contents (production)

| File / dir | Purpose |
|------------|--------|
| **deploy_stg.sh** | Deploy/update: pull images, restart full stack. Run from `deploy/`. |
| **run_surreal_migrations.sh** | Runs pending SurrealDB migrations in lexical order from `deploy/migrations/*.surql` (skips names already in `schema_migrations`). |
| **migrations/** | Versioned SurrealDB migration files (`*.surql`) applied during deploy before backend/frontend start. |
| **setup_cron_backup_for_surreal.sh** | One-time: install cron for hourly SurrealDB backups. |
| **docker-compose.yml** | Product stack: SurrealDB, Redis, Ollama, backend, frontend, Playwright worker. `deploy_stg.sh` sets `BACKEND_IMAGE`, `FRONTEND_IMAGE`, and `PLAYWRIGHT_WORKER_IMAGE`. |
| **docker-compose.full.yml** | Compatibility include of `docker-compose.yml` for older systemd units. |
| **Caddyfile.frontend** | Caddy config: static SPA + proxy `/api`, `/health`, `/version` to backend. |
| **config/env.prod.template** | Copy of the canonical `config/env.prod.template`. Create `config/.env.prod` from this file. |
| **config/.env.prod** | Production env (you create from template; not in git). Must set `VOLUME_PATH` to an absolute path outside `deploy/`. |
| **env.tauri.prod.template** | Example `STG_API_URL` for Tauri production. |
| **docker-compose.observability.yml** | Loki, Promtail, Grafana, Prometheus (optional; join `stg` network). |
| **observability/** | Config for Loki, Promtail, Prometheus, Grafana datasources. |

**Observability:** After the main stack is up, run `./scripts/start-observability.sh` from repo root (or `docker compose -f docker-compose.observability.yml` from `deploy/`). See **`docs/observability/LOGGING.md`** for LogQL queries and the production incident runbook.

---

## Local / CI (from repo root)

- **docker-compose.yml** — Full product stack. Used by `scripts/start-back.sh`, `scripts/ci.sh`, and `scripts/full-prod-test.sh`.
- Hybrid debug starts SurrealDB, Redis, and Ollama from the same file (`scripts/start-deps.sh`), then Trunk via `scripts/start-front.sh`.

Run full stack locally: `./scripts/start-back.sh`. Prod-image gate: `./scripts/test-prod-gate.sh`. Local bind mounts live under repo-root **`data/`** via `VOLUME_PATH` (defaults from `scripts/load-env.sh` / `config/env.*.template`; CI uses `data/ci-<env>`). Project name: **stg**. Compose project directory: **`deploy/`**.

From a development checkout, prefer **`./scripts/release.sh <sha>`**. On the server, run **`sudo ./deploy_stg.sh <sha>`** from this directory. **`./scripts/install-from-ci.sh <sha>`** is the same script when a full repo checkout is present.

---

## DB Migration Workflow (N -> N+1)

1. Add one or more versioned files in `deploy/migrations/` (example: `20260319T190000_n_plus_1.surql`).
2. Make each migration file idempotent (safe to re-run).
3. Deploy with `sudo ./deploy_stg.sh <sha>` (see [docs/RELEASE.md](../docs/RELEASE.md)).
4. The deploy script runs DB migration before starting backend/frontend; if migration fails, app update is blocked.
