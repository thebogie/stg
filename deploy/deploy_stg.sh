#!/bin/bash
# Deploy STG from GHCR: pull images, keep SurrealDB/Redis up, backup, migrate, recreate app containers, verify.
#
# Usage (from deploy/ directory, e.g. after rsync deploy/ to server):
#   sudo ./deploy_stg.sh <label>
#
# <label> = image tag to pull and run (short sha 0013844 from CI; see docs/RELEASE.md).
#   CI tags backend, frontend, and playwright-worker with the same tag (short sha + latest).
#
# What this script does:
# 1. If systemd unit stg.service does not exist: create and install it. If it exists, point it at docker-compose.yml.
# 2. docker pull backend, frontend, and playwright-worker images from GHCR with <label>.
#    Pull happens first so a missing tag leaves the running stack unchanged.
# 3. Ensure SurrealDB + Redis are up (leave them running across deploys).
# 4. Export SurrealDB to a pre-deploy backup (abort if backup fails, unless DEPLOY_SKIP_BACKUP=1).
# 5. Stop backend, frontend, and playwright-worker; run DB migrations; start the full stack.
# 6. Wait for /health and print /version.
#
# Requires: this deploy/ directory on the host (docker-compose.yml, Caddyfile.frontend, config/.env.prod); Docker.
# Optional: run as root so systemd unit can be installed and /etc/stg/stg.env written.
# Optional env:
#   DEPLOY_SKIP_BACKUP=1     skip the pre-deploy Surreal export
#   DEPLOY_BACKUP_DIR=...    override backup directory

set -euo pipefail

SERVICE_NAME="stg"
UNIT_FILE="/etc/systemd/system/${SERVICE_NAME}.service"
STG_ENV_FILE="/etc/stg/stg.env"
PREVIOUS_TAG_FILE="/etc/stg/previous_tag"

# GHCR image names (no tag). CI pushes to ghcr.io/<owner>/<repo>/backend, .../frontend, .../playwright-worker
GHCR_IMAGE_BACKEND="${GHCR_IMAGE_BACKEND:-ghcr.io/thebogie/stg/backend}"
GHCR_IMAGE_FRONTEND="${GHCR_IMAGE_FRONTEND:-ghcr.io/thebogie/stg/frontend}"
GHCR_IMAGE_PLAYWRIGHT_WORKER="${GHCR_IMAGE_PLAYWRIGHT_WORKER:-ghcr.io/thebogie/stg/playwright-worker}"

# Deploy root = directory containing this script (the deploy/ folder). Scp this folder to the server.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEPLOY_ROOT="${DEPLOY_ROOT:-$SCRIPT_DIR}"
COMPOSE_FILE="$DEPLOY_ROOT/docker-compose.yml"
ENV_FILE="$DEPLOY_ROOT/config/.env.prod"

usage() {
  echo "Usage: $0 <label>" >&2
  echo "  <label>  Image tag to pull from GHCR and run (short sha 0013844 from CI)" >&2
  echo "  Backend:  $GHCR_IMAGE_BACKEND:<label>" >&2
  echo "  Frontend: $GHCR_IMAGE_FRONTEND:<label>" >&2
  echo "  Playwright worker: $GHCR_IMAGE_PLAYWRIGHT_WORKER:<label>" >&2
  exit 1
}

# --- Parse label ---
LABEL="${1:-}"
if [ -z "$LABEL" ]; then
  usage
fi

BACKEND_IMAGE_FULL="${GHCR_IMAGE_BACKEND}:${LABEL}"
FRONTEND_IMAGE_FULL="${GHCR_IMAGE_FRONTEND}:${LABEL}"
PLAYWRIGHT_WORKER_IMAGE_FULL="${GHCR_IMAGE_PLAYWRIGHT_WORKER}:${LABEL}"

load_env() {
  if [ ! -f "$ENV_FILE" ]; then
    echo "Missing $ENV_FILE. Copy config/env.prod.template and edit it." >&2
    exit 1
  fi
  # shellcheck disable=SC1090
  set -a
  # shellcheck source=/dev/null
  . "$ENV_FILE"
  set +a
  SURREALDB_PORT="${SURREALDB_PORT:-50001}"
  FRONTEND_PORT="${FRONTEND_PORT:-50003}"
  SURREAL_NS="${SURREAL_NS:-stg_rd}"
  SURREAL_DB="${SURREAL_DB:-stg_rd}"
  SURREAL_USER="${SURREAL_USER:-root}"
  SURREAL_PASSWORD="${SURREAL_PASSWORD:-root}"
}

compose() {
  cd "$DEPLOY_ROOT"
  export COMPOSE_PROJECT_NAME=stg
  export BACKEND_IMAGE="$BACKEND_IMAGE_FULL"
  export FRONTEND_IMAGE="$FRONTEND_IMAGE_FULL"
  export PLAYWRIGHT_WORKER_IMAGE="$PLAYWRIGHT_WORKER_IMAGE_FULL"
  export IMAGE_TAG="$LABEL"
  docker compose --project-directory "$DEPLOY_ROOT" -f "$COMPOSE_FILE" --env-file "$ENV_FILE" "$@"
}

write_unit() {
  mkdir -p "$(dirname "$UNIT_FILE")"
  # BACKEND_IMAGE and FRONTEND_IMAGE are loaded from /etc/stg/stg.env when present
  cat > "$UNIT_FILE" <<EOF
[Unit]
Description=STG full stack (SurrealDB + Redis + backend + frontend)
After=docker.service network-online.target
Wants=network-online.target

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=$DEPLOY_ROOT
Environment=COMPOSE_PROJECT_NAME=stg
EnvironmentFile=-$STG_ENV_FILE
ExecStart=/usr/bin/docker compose --project-directory $DEPLOY_ROOT -f $COMPOSE_FILE --env-file $ENV_FILE up -d --no-build
ExecStop=/usr/bin/docker compose --project-directory $DEPLOY_ROOT -f $COMPOSE_FILE --env-file $ENV_FILE down
TimeoutStartSec=300

[Install]
WantedBy=multi-user.target
EOF
}

# --- Ensure systemd unit exists and points at docker-compose.yml ---
install_unit_if_missing() {
  if [ "$(id -u)" -ne 0 ]; then
    if [ ! -f "$UNIT_FILE" ]; then
      echo "==> Unit $UNIT_FILE not found. Install it as root, e.g.: sudo $0 $LABEL" >&2
      exit 1
    fi
    echo "==> Not root; leaving existing systemd unit unchanged."
    return 0
  fi

  if [ -f "$UNIT_FILE" ]; then
    echo "==> Refreshing systemd unit $UNIT_FILE to use $COMPOSE_FILE"
  else
    echo "==> Creating systemd unit $UNIT_FILE"
  fi
  write_unit
  systemctl daemon-reload
  systemctl enable "$SERVICE_NAME"
  echo "==> Installed and enabled $SERVICE_NAME.service"
}

# --- Pull backend, frontend, and playwright-worker images from GHCR ---
pull_images() {
  echo "==> Pulling $BACKEND_IMAGE_FULL"
  docker pull "$BACKEND_IMAGE_FULL"
  echo "==> Pulling $FRONTEND_IMAGE_FULL"
  docker pull "$FRONTEND_IMAGE_FULL"
  echo "==> Pulling $PLAYWRIGHT_WORKER_IMAGE_FULL"
  docker pull "$PLAYWRIGHT_WORKER_IMAGE_FULL"
}

# --- Write BACKEND_IMAGE and FRONTEND_IMAGE so systemd unit (or compose) uses them ---
write_image_env() {
  if [ "$(id -u)" -ne 0 ]; then
    echo "==> Not root; skipping write to $STG_ENV_FILE (compose will use env from this shell)"
    return 0
  fi
  mkdir -p "$(dirname "$STG_ENV_FILE")"
  echo "BACKEND_IMAGE=$BACKEND_IMAGE_FULL" > "$STG_ENV_FILE"
  echo "FRONTEND_IMAGE=$FRONTEND_IMAGE_FULL" >> "$STG_ENV_FILE"
  echo "PLAYWRIGHT_WORKER_IMAGE=$PLAYWRIGHT_WORKER_IMAGE_FULL" >> "$STG_ENV_FILE"
  echo "IMAGE_TAG=$LABEL" >> "$STG_ENV_FILE"
  echo "==> Wrote BACKEND_IMAGE, FRONTEND_IMAGE, and PLAYWRIGHT_WORKER_IMAGE to $STG_ENV_FILE"
}

start_deps_only() {
  echo "==> Ensuring SurrealDB + Redis are up"
  compose up -d surrealdb redis
}

wait_for_surreal() {
  echo "==> Waiting for SurrealDB /health on 127.0.0.1:${SURREALDB_PORT}..."
  local i
  for i in $(seq 1 30); do
    if curl -sf --connect-timeout 2 "http://127.0.0.1:${SURREALDB_PORT}/health" >/dev/null 2>&1; then
      echo "==> SurrealDB is ready."
      return 0
    fi
    sleep 2
  done
  echo "SurrealDB is not reachable at http://127.0.0.1:${SURREALDB_PORT}/health" >&2
  return 1
}

backup_surreal() {
  if [ "${DEPLOY_SKIP_BACKUP:-0}" = "1" ]; then
    echo "==> DEPLOY_SKIP_BACKUP=1 — skipping pre-deploy Surreal export."
    return 0
  fi
  if ! curl -sf --connect-timeout 2 "http://127.0.0.1:${SURREALDB_PORT}/health" >/dev/null 2>&1; then
    echo "==> SurrealDB is not up yet; skipping pre-deploy backup (first start)."
    return 0
  fi

  local dest_root=""
  if [ -n "${DEPLOY_BACKUP_DIR:-}" ]; then
    dest_root="$DEPLOY_BACKUP_DIR"
  elif [ -d "/mnt/homelab_backup/stg/backups" ] && [ -w "/mnt/homelab_backup/stg/backups" ]; then
    dest_root="/mnt/homelab_backup/stg/backups"
  elif [ -n "${VOLUME_PATH:-}" ]; then
    dest_root="${VOLUME_PATH}/backups"
  else
    echo "No writable backup directory (set DEPLOY_BACKUP_DIR or VOLUME_PATH)." >&2
    exit 1
  fi

  local stamp dest db
  stamp="$(date -u +%Y-%m-%d_%H-%M-%S)"
  dest="${dest_root}/pre-deploy-${stamp}-${LABEL}"
  mkdir -p "$dest"
  echo "==> Pre-deploy Surreal backup → $dest"

  for db in system "$SURREAL_DB"; do
    echo "==> Exporting database '$db'"
    # Image runs as nonroot; bind-mounted backup dirs are not writable by that user.
    docker run --rm --network host --user 0:0 \
      -v "$dest:/backup" \
      surrealdb/surrealdb:v3 \
      export \
      --endpoint "http://127.0.0.1:${SURREALDB_PORT}" \
      --username "$SURREAL_USER" --password "$SURREAL_PASSWORD" \
      --namespace "$SURREAL_NS" --database "$db" \
      "/backup/${db}.surql"
    gzip -f "$dest/${db}.surql"
  done
  echo "==> Backup complete: $dest"
}

stop_app_services() {
  echo "==> Stopping backend, frontend, and playwright-worker (SurrealDB + Redis stay up)"
  compose stop backend frontend playwright-worker || true
}

run_db_migrations() {
  if [ ! -x "$DEPLOY_ROOT/run_surreal_migrations.sh" ]; then
    echo "==> Migration runner missing or not executable: $DEPLOY_ROOT/run_surreal_migrations.sh" >&2
    exit 1
  fi
  echo "==> Running SurrealDB migrations..."
  DEPLOY_ROOT="$DEPLOY_ROOT" ENV_FILE="$ENV_FILE" "$DEPLOY_ROOT/run_surreal_migrations.sh"
}

# Backend runs as uid 1000; host bind mount must be writable (contest thumbnails under contest-images/).
ensure_backend_data_writable() {
  if [ "$(id -u)" -ne 0 ]; then
    return 0
  fi
  if [ -z "${VOLUME_PATH:-}" ]; then
    return 0
  fi
  mkdir -p "${VOLUME_PATH}/backend_data/contest-images"
  chown -R 1000:1000 "${VOLUME_PATH}/backend_data"
  echo "==> ${VOLUME_PATH}/backend_data owned by uid 1000 (contest thumbnails)"
}

start_stack() {
  echo "==> Starting full stack (backend: $BACKEND_IMAGE_FULL, frontend: $FRONTEND_IMAGE_FULL, playwright-worker: $PLAYWRIGHT_WORKER_IMAGE_FULL)"
  write_image_env
  compose up -d --no-build --remove-orphans
  if [ "$(id -u)" -eq 0 ] && systemctl is-enabled "$SERVICE_NAME" &>/dev/null; then
    # Mark the oneshot unit active without compose-down. Containers are already up.
    systemctl start "$SERVICE_NAME" || true
  fi
}

wait_for_app_health() {
  echo "==> Waiting for frontend /health on 127.0.0.1:${FRONTEND_PORT}..."
  local i
  for i in $(seq 1 90); do
    if curl -sf --connect-timeout 2 "http://127.0.0.1:${FRONTEND_PORT}/health" >/dev/null 2>&1; then
      echo "==> App is healthy."
      return 0
    fi
    sleep 2
  done
  echo "Timed out waiting for http://127.0.0.1:${FRONTEND_PORT}/health" >&2
  compose logs --tail 80 backend frontend || true
  return 1
}

print_and_check_version() {
  local version_json git_commit image_tag
  version_json="$(curl -sf "http://127.0.0.1:${FRONTEND_PORT}/version" || true)"
  if [ -z "$version_json" ]; then
    echo "Could not read /version" >&2
    exit 1
  fi
  echo "==> /version: $version_json"
  if command -v jq >/dev/null 2>&1; then
    git_commit="$(printf '%s' "$version_json" | jq -r '.git_commit // empty')"
    image_tag="$(printf '%s' "$version_json" | jq -r '.backend_image_tag // empty')"
  else
    git_commit="$(printf '%s' "$version_json" | sed -n 's/.*"git_commit":"\([^"]*\)".*/\1/p')"
    image_tag="$(printf '%s' "$version_json" | sed -n 's/.*"backend_image_tag":"\([^"]*\)".*/\1/p')"
  fi
  if [ "$LABEL" != "latest" ]; then
    if [ -n "$image_tag" ] && [ "$image_tag" != "$LABEL" ]; then
      echo "backend_image_tag '$image_tag' does not match deployed label '$LABEL'" >&2
      exit 1
    fi
    if [ -n "$git_commit" ] && [ "$git_commit" != "$LABEL" ]; then
      echo "git_commit '$git_commit' does not match deployed label '$LABEL'" >&2
      exit 1
    fi
  fi
}

record_previous_release() {
  if [ "$(id -u)" -ne 0 ]; then
    return 0
  fi
  local prev="" running_commit=""
  running_commit="$(curl -sf --connect-timeout 2 "http://127.0.0.1:${FRONTEND_PORT}/version" 2>/dev/null | jq -r '.git_commit // empty' 2>/dev/null || true)"
  if [ -n "$running_commit" ]; then
    prev="$running_commit"
  elif [ -f "$STG_ENV_FILE" ]; then
    prev="$(grep -E '^IMAGE_TAG=' "$STG_ENV_FILE" | tail -n1 | cut -d= -f2- || true)"
  fi
  if [ -n "$prev" ]; then
    mkdir -p "$(dirname "$PREVIOUS_TAG_FILE")"
    echo "$prev" > "$PREVIOUS_TAG_FILE"
    echo "==> Previous release: $prev (rollback: sudo $0 $prev)"
  fi
}

# --- Main ---
load_env
install_unit_if_missing
record_previous_release
pull_images
start_deps_only
wait_for_surreal
backup_surreal
stop_app_services
run_db_migrations
ensure_backend_data_writable
start_stack
wait_for_app_health
print_and_check_version
echo "✅ Deploy finished: backend $BACKEND_IMAGE_FULL, frontend $FRONTEND_IMAGE_FULL, playwright-worker $PLAYWRIGHT_WORKER_IMAGE_FULL"
if [ -f "$PREVIOUS_TAG_FILE" ]; then
  echo "   Rollback: sudo $0 $(cat "$PREVIOUS_TAG_FILE")"
fi
