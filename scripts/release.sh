#!/usr/bin/env bash
# Laptop release: wait for GHCR images, copy deploy/, run deploy_stg.sh on the server, verify.
# Canonical procedure: docs/RELEASE.md
#
# Usage (from repo root):
#   ./scripts/release.sh              # short SHA of HEAD
#   ./scripts/release.sh <sha>
#   ./scripts/release.sh --dry-run <sha>
#
# Env overrides:
#   RELEASE_HOST          default 192.168.1.51
#   RELEASE_USER          default thebogie
#   RELEASE_DEPLOY_DIR    default /home/thebogie/stg/deploy
#   RELEASE_FRONTEND_URL  default http://$RELEASE_HOST:50003
#   RELEASE_WAIT_SEC      default 1800 (wait for GHCR tags)
#   RELEASE_SKIP_WAIT=1   do not wait for GHCR
#   GHCR_OWNER_REPO       default thebogie/stg
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

if ! command -v jq >/dev/null 2>&1; then
  echo "jq is required for ./scripts/release.sh" >&2
  exit 1
fi

RELEASE_HOST="${RELEASE_HOST:-192.168.1.51}"
RELEASE_USER="${RELEASE_USER:-thebogie}"
RELEASE_DEPLOY_DIR="${RELEASE_DEPLOY_DIR:-/home/thebogie/stg/deploy}"
RELEASE_FRONTEND_URL="${RELEASE_FRONTEND_URL:-http://${RELEASE_HOST}:50003}"
RELEASE_WAIT_SEC="${RELEASE_WAIT_SEC:-1800}"
GHCR_OWNER_REPO="${GHCR_OWNER_REPO:-thebogie/stg}"
DRY_RUN=0

usage() {
  echo "Usage: $0 [--dry-run] [<sha>]" >&2
  echo "  Wait for GHCR images tagged <sha>, rsync deploy/, deploy on ${RELEASE_USER}@${RELEASE_HOST}, verify /health and /version." >&2
  echo "  Default <sha> is git rev-parse --short HEAD." >&2
  exit 1
}

while [ $# -gt 0 ]; do
  case "$1" in
    -h|--help) usage ;;
    --dry-run) DRY_RUN=1; shift ;;
    --) shift; break ;;
    -*)
      echo "Unknown option: $1" >&2
      usage
      ;;
    *) break ;;
  esac
done

SHA="${1:-}"
if [ -z "$SHA" ]; then
  SHA="$(git rev-parse --short HEAD)"
fi
if [ $# -gt 1 ]; then
  usage
fi

BACKEND_IMAGE="ghcr.io/${GHCR_OWNER_REPO}/backend:${SHA}"
FRONTEND_IMAGE="ghcr.io/${GHCR_OWNER_REPO}/frontend:${SHA}"
WORKER_IMAGE="ghcr.io/${GHCR_OWNER_REPO}/playwright-worker:${SHA}"
REMOTE="${RELEASE_USER}@${RELEASE_HOST}"

run() {
  if [ "$DRY_RUN" = "1" ]; then
    echo "DRY-RUN: $*"
    return 0
  fi
  "$@"
}

ghcr_tag_exists() {
  local image_no_tag="$1"
  local tag="$2"
  local repo="${image_no_tag#ghcr.io/}"
  local token code
  token="$(curl -fsSL "https://ghcr.io/token?service=ghcr.io&scope=repository:${repo}:pull" | jq -r '.token // empty')" || true
  if [ -n "$token" ]; then
    code="$(curl -s -o /dev/null -w '%{http_code}' \
      -H "Authorization: Bearer ${token}" \
      -H "Accept: application/vnd.docker.distribution.manifest.v2+json, application/vnd.oci.image.index.v1+json, application/vnd.oci.image.manifest.v1+json" \
      "https://ghcr.io/v2/${repo}/manifests/${tag}")"
    if [ "$code" = "200" ]; then
      return 0
    fi
  fi
  docker manifest inspect "${image_no_tag}:${tag}" >/dev/null 2>&1
}

images_ready() {
  ghcr_tag_exists "ghcr.io/${GHCR_OWNER_REPO}/backend" "$SHA" \
    && ghcr_tag_exists "ghcr.io/${GHCR_OWNER_REPO}/frontend" "$SHA" \
    && ghcr_tag_exists "ghcr.io/${GHCR_OWNER_REPO}/playwright-worker" "$SHA"
}

wait_for_images() {
  if [ "$DRY_RUN" = "1" ] || [ "${RELEASE_SKIP_WAIT:-0}" = "1" ]; then
    echo "==> Skipping GHCR wait (dry-run or RELEASE_SKIP_WAIT=1)."
    return 0
  fi
  echo "==> Waiting up to ${RELEASE_WAIT_SEC}s for GHCR tags :${SHA}"
  echo "    $BACKEND_IMAGE"
  echo "    $FRONTEND_IMAGE"
  echo "    $WORKER_IMAGE"
  local start now
  start="$(date +%s)"
  while true; do
    if images_ready; then
      echo "==> All three images are on GHCR."
      return 0
    fi
    now="$(date +%s)"
    if [ $((now - start)) -ge "$RELEASE_WAIT_SEC" ]; then
      echo "Timed out waiting for GHCR images tagged ${SHA}." >&2
      echo "Confirm Production CI/CD succeeded, then retry or set RELEASE_SKIP_WAIT=1." >&2
      exit 1
    fi
    echo "    not ready yet; sleeping 20s..."
    sleep 20
  done
}

current_remote_tag() {
  local json tag
  json="$(curl -sf --connect-timeout 3 --max-time 8 "${RELEASE_FRONTEND_URL}/version" 2>/dev/null || true)"
  if [ -z "$json" ]; then
    echo ""
    return 0
  fi
  tag="$(printf '%s' "$json" | jq -r '.git_commit // .backend_image_tag // empty')"
  echo "$tag"
}

sync_deploy() {
  echo "==> Syncing canonical prod env template into deploy/config/"
  if [ "$DRY_RUN" = "1" ]; then
    echo "DRY-RUN: cp config/env.prod.template deploy/config/env.prod.template"
  else
    cp "$ROOT/config/env.prod.template" "$ROOT/deploy/config/env.prod.template"
  fi
  echo "==> rsync deploy/ → ${REMOTE}:${RELEASE_DEPLOY_DIR}/ (keeping remote config/.env.prod)"
  if [ -n "$(git status --porcelain -- deploy/ 2>/dev/null || true)" ]; then
    echo "WARN: deploy/ has uncommitted changes; those files will be copied to the server." >&2
  fi
  run rsync -az --exclude 'config/.env.prod' "$ROOT/deploy/" "${REMOTE}:${RELEASE_DEPLOY_DIR}/"
}

remote_deploy() {
  echo "==> ${REMOTE}: sudo ./deploy_stg.sh ${SHA}"
  run ssh "$REMOTE" "cd '${RELEASE_DEPLOY_DIR}' && sudo ./deploy_stg.sh '${SHA}'"
}

verify_release() {
  echo "==> Verifying ${RELEASE_FRONTEND_URL}"
  if [ "$DRY_RUN" = "1" ]; then
    echo "DRY-RUN: curl ${RELEASE_FRONTEND_URL}/health and /version"
    return 0
  fi
  curl -sf "${RELEASE_FRONTEND_URL}/health" >/dev/null
  local version_json git_commit image_tag
  version_json="$(curl -sf "${RELEASE_FRONTEND_URL}/version")"
  echo "==> /version: $version_json"
  git_commit="$(printf '%s' "$version_json" | jq -r '.git_commit // empty')"
  image_tag="$(printf '%s' "$version_json" | jq -r '.backend_image_tag // empty')"
  if [ "$SHA" != "latest" ]; then
    if [ -n "$image_tag" ] && [ "$image_tag" != "$SHA" ]; then
      echo "backend_image_tag '$image_tag' does not match ${SHA}" >&2
      exit 1
    fi
    if [ -n "$git_commit" ] && [ "$git_commit" != "$SHA" ]; then
      echo "git_commit '$git_commit' does not match ${SHA}" >&2
      exit 1
    fi
  fi
  echo "==> Release ${SHA} is healthy."
}

echo "==> Release ${SHA} → ${REMOTE}:${RELEASE_DEPLOY_DIR}"
PREV_TAG="$(current_remote_tag)"
if [ -n "$PREV_TAG" ]; then
  echo "==> Currently running: ${PREV_TAG}"
fi

wait_for_images
sync_deploy
remote_deploy
verify_release

if [ "$DRY_RUN" = "1" ]; then
  echo "Dry run complete for ${SHA} → ${RELEASE_HOST} (no changes made)."
  exit 0
fi

echo "✅ Deployed ${SHA} to ${RELEASE_HOST}"
if [ -n "$PREV_TAG" ] && [ "$PREV_TAG" != "$SHA" ]; then
  echo "   Rollback: ./scripts/release.sh ${PREV_TAG}"
  echo "   If deploy/ files must match that SHA: git checkout ${PREV_TAG} && ./scripts/release.sh ${PREV_TAG}"
fi
