# Release STG to production

This is the only production release path. Daily local development stays in [DAILY_WORKFLOW.md](DAILY_WORKFLOW.md).

| Item | Value |
|------|--------|
| Site | `https://smacktalkgaming.com` |
| App host | `192.168.1.51` |
| Deploy directory | `/home/thebogie/stg/deploy/` |
| Images | `ghcr.io/thebogie/stg/backend:<sha>`, `frontend:<sha>`, `playwright-worker:<sha>` |
| Public entry | Traefik terminates TLS and forwards the site to `192.168.1.51:50003`. Caddy in the frontend container serves the SPA and proxies `/api`, `/health`, and `/version` to the backend. |

Tauri desktop and Android builds are separate and on demand. See [front/tauri/README.md](../front/tauri/README.md). They are not part of this web/backend release.

---

## Tag rule

The release identity is the **short git SHA** that GitHub Actions tagged on the images (example: `0013844`).

Use that same SHA for backend, frontend, and Playwright worker.

- After `git push origin main`, take the SHA from the commit you pushed: `git rev-parse --short HEAD`.
- Confirm **Production CI/CD** finished and that GHCR has all three images for that SHA. `./scripts/release.sh` waits for those tags.
- If `docker pull` cannot find the tag, use the exact tag shown on the GHCR package for that workflow run.
- The local gate’s `BUILD_VERSION` (example: `20250312-143022-abc1234`) is a local Docker tag only. CI does not publish that tag.
- `latest` is also published on `main`. Prefer the SHA so the running version is unambiguous.

---

## Release

Run these from the repo root on the development machine unless a step says otherwise.

### 1. Optional local rehearsal

```bash
./scripts/test-prod-gate.sh
```

This builds production backend and frontend images, starts the full stack (`deploy/docker-compose.yml`), and runs unit tests, full integration tests, and Playwright E2E. A green exit is the local proof. Iterate flags such as `FULL_PROD_TEST_ITERATE=1` only speed retries; they do not replace a full green run.

`./ci-local.sh all` is a shorter local CI loop. Its E2E step is a backend health check.

Details: [scripts/README.md](../scripts/README.md).

### 2. Push `main` and wait for CI

```bash
git push origin main
SHA=$(git rev-parse --short HEAD)
echo "$SHA"
```

GitHub Actions workflow **Production CI/CD** (`.github/workflows/build-and-push.yml`):

1. Runs the same prod-image gate (`./scripts/test-prod-gate.sh`, BGG CSV import skipped).
2. If the gate passes, builds and pushes:
   - `ghcr.io/thebogie/stg/backend:$SHA` and `:latest`
   - `ghcr.io/thebogie/stg/frontend:$SHA` and `:latest`
   - `ghcr.io/thebogie/stg/playwright-worker:$SHA` and `:latest`

Pull requests run the gate only. Images publish on push to `main` (and on workflow dispatch).

Images are published only after the CI gate is green.

### 3. Deploy that SHA

```bash
./scripts/release.sh "$SHA"
```

`release.sh`:

1. Waits until GHCR has all three images for that SHA.
2. Records the currently running tag (for rollback).
3. `rsync`s `deploy/` to the server, excluding `config/.env.prod`.
4. SSH: `sudo ./deploy_stg.sh <sha>`.
5. Checks `/health` and `/version` on `http://192.168.1.51:50003`.

Dry run: `./scripts/release.sh --dry-run "$SHA"`.

`deploy_stg.sh` on the server:

1. Pulls the three GHCR images first (a missing tag leaves the running stack unchanged).
2. Leaves SurrealDB and Redis running.
3. Writes a pre-deploy Surreal export under `/mnt/homelab_backup/stg/backups/` when that directory is writable, otherwise under `${VOLUME_PATH}/backups/`.
4. Stops backend, frontend, and Playwright worker; applies migrations that are not already in `schema_migrations`; starts the full stack.
5. Waits for `/health` and checks `/version` against the SHA.

Deploy aborts if backup, migration, health, or version check fails. Use `sudo` on the server so the script can write `/etc/stg/stg.env` and manage `stg.service`.

Override hosts with `RELEASE_HOST`, `RELEASE_USER`, and `RELEASE_DEPLOY_DIR`. Skip the GHCR wait with `RELEASE_SKIP_WAIT=1`.

On the server you can also run `sudo ./deploy_stg.sh <sha>` from `/home/thebogie/stg/deploy/` after copying `deploy/` yourself.

### 4. Release extras (only when this release needs them)

These are not part of every deploy.

**BGG catalog CSV** (after the `bgg_catalog` migration, or when refreshing ranks):

```bash
# copy boardgames_ranks.csv to the server, then from deploy/:
./import_bgg_catalog.sh /path/to/boardgames_ranks.csv
```

The import uses `BACKEND_IMAGE` from `/etc/stg/stg.env`. Optional cap: `BGG_IMPORT_MAX_ROWS=10000`.

**Contest name backfill:** from `deploy/`, `./backfill_contest_names.sh` (dry-run) then `--apply` if needed. Same `BACKEND_IMAGE` source as the BGG import.

---

## Rollback

```bash
./scripts/release.sh <previous-sha>
```

`release.sh` prints the previous tag after a successful deploy. If compose, Caddyfile, or migrations must match that older SHA:

```bash
git checkout <previous-sha>
./scripts/release.sh <previous-sha>
git checkout main
```

Migrations are recorded in `schema_migrations` and are not automatically reversed. If a release changed schema in a way the old images cannot read, restore SurrealDB from the pre-deploy backup before starting the old images.

Hourly Surreal backups, when the cron job is installed, live under `/mnt/homelab_backup/stg/backups/`. Pre-deploy exports use the `pre-deploy-*` directories in that same tree when it is writable. See `deploy/setup_cron_backup_for_surreal.sh`.

Emergency: `DEPLOY_SKIP_BACKUP=1 sudo ./deploy_stg.sh <sha>` skips the pre-deploy export.

---

## One-time server setup

Do this once per server, then use the release steps above.

1. Copy `deploy/` to `/home/thebogie/stg/deploy/`.
2. Create env: `cp config/env.prod.template config/.env.prod` and edit it. Set `VOLUME_PATH` to an absolute path **outside** `deploy/` (current host: `/home/thebogie/stg/data`). Set Surreal passwords and API keys. Production data stays at `VOLUME_PATH`; do not copy a development `data/` tree onto the server. The template default `VOLUME_PATH=data/prod` is for local prod-like runs.
3. If GHCR packages are private, log in on the server with a PAT that has `read:packages`:

   ```bash
   echo "$GITHUB_PAT" | docker login ghcr.io -u thebogie --password-stdin
   ```

4. Optional: from `deploy/`, `sudo ./setup_cron_backup_for_surreal.sh`.
5. First deploy: `sudo ./deploy_stg.sh <sha>`. The script installs and enables `stg.service` if it is missing.

Local prod-like env (`config/.env.prod` from `./config/setup-env.sh prod`) is for development machines. The server uses `deploy/config/.env.prod`.

The laptop needs SSH access to the app host, `rsync`, `curl`, and `jq`.

---

## What each piece is for

| Piece | Role |
|-------|------|
| `./scripts/test-prod-gate.sh` | Local rehearsal on production images |
| `.github/workflows/build-and-push.yml` | CI gate, then SHA-tagged images on push to `main` |
| `./scripts/release.sh` | Laptop command: wait for images, copy `deploy/`, deploy, verify |
| `deploy/` | Server runtime: compose, Caddyfile, migrations, `deploy_stg.sh` |
| `deploy/deploy_stg.sh` | Pull images, backup, migrate, restart app containers, verify |
| `deploy/docker-compose.yml` | SurrealDB, Redis, Ollama, backend, Playwright worker, frontend |
| `config/env.prod.template` | Canonical prod env template (copied into `deploy/config/` on release) |

Local runs, CI, the prod gate, and production all use `deploy/docker-compose.yml`. `docker-compose.full.yml` is a compatibility include for older systemd units.
