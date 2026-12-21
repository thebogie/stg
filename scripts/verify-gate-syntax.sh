#!/usr/bin/env bash
# Fast parse check for deploy-gate shell scripts (no Docker, no cargo, no tests).
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

FILES=(
  scripts/full-prod-test.sh
  scripts/test-prod-gate.sh
  scripts/release.sh
  deploy/deploy_stg.sh
  deploy/run_surreal_migrations.sh
  scripts/build-playwright-image.sh
  scripts/build-playwright-e2e-image.sh
  scripts/run-playwright-e2e-docker.sh
  scripts/load-env.sh
  scripts/start-back.sh
  scripts/start-deps.sh
  scripts/start-front.sh
  scripts/stop-back.sh
  scripts/apply-surreal-schema-minimal.sh
  scripts/apply-surreal-functions.sh
)
for rel in "${FILES[@]}"; do
  f="$ROOT/$rel"
  if [ ! -f "$f" ]; then
    echo "skip missing $rel" >&2
    continue
  fi
  bash -n "$f"
  echo "OK  $rel"
done
if ! cmp -s "$ROOT/config/env.prod.template" "$ROOT/deploy/config/env.prod.template"; then
  echo "FAIL: config/env.prod.template and deploy/config/env.prod.template differ" >&2
  exit 1
fi
echo "OK  prod env templates match"
echo "All listed scripts pass bash -n."
