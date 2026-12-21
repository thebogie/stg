# How to run tests

## Production release gate

```bash
./scripts/test-prod-gate.sh
```

Builds production images, starts the full stack, and runs unit tests, full integration tests, and Playwright E2E. **Production CI/CD** runs this same gate before publishing images. Local runs are an optional rehearsal. See [scripts/README.md](../../scripts/README.md) and [RELEASE.md](../RELEASE.md).

## Shorter local CI loop

```bash
./ci-local.sh all
```

Runs, in order: build → unit tests → start stack (SurrealDB, Redis, backend) → integration tests → backend health check → tear down. Uses `config/.env.prod` and `deploy/docker-compose.yml`. This is useful while developing. It does not replace the prod gate.

**Other entrypoints** (see `scripts/README.md`):

- **Quick prod-like smoke** (build + unit + stack + short tests, then down): `./ci-local.sh smoke prod`
- **Full gate on prod-built images** (unit + full integration + Playwright): `./scripts/test-prod-gate.sh`

Individual phases:

```bash
./ci-local.sh build         # cargo build -p backend
./ci-local.sh unit          # cargo test -p backend (no Docker)
./ci-local.sh smoke prod    # shorter prod-like check (starts stack, then down)
./ci-local.sh integration   # cargo test -p testing (stack must be up)
./ci-local.sh e2e           # stack up, health check, then down
```

## Backend unit tests (no Docker)

```bash
cargo nextest run -p backend --no-fail-fast
# or
just test-backend
```

Fast; no services required.

## Integration tests

Require the backend stack to be running (SurrealDB, Redis, backend). Start it with:

```bash
./scripts/start-back.sh
```

Then either run integration as part of full CI (`./ci-local.sh integration`) or run the testing crate:

```bash
cargo test -p testing
```

Contest thumbnail coverage: `cargo test -p backend --lib contest::image` (unit) and `cargo test -p testing contest_image` (integration; stack required).

(If your Justfile has `just test-integration` calling a script that exists, you can use that; otherwise use `./ci-local.sh integration` after starting the stack.)

## Frontend E2E (Playwright)

`./ci-local.sh e2e` checks backend health. The full Playwright suite runs in `./scripts/test-prod-gate.sh`. To run Playwright manually:

```bash
npx playwright test
```

Contest image API E2E: `npx playwright test testing/e2e/contest_image.spec.ts` (needs `E2E_USER_EMAIL` / `E2E_USER_PASSWORD` from global setup).

Start the stack first with `./scripts/start-back.sh` (Docker UI at `FRONTEND_PORT`). For the production-image suite, use `./scripts/test-prod-gate.sh`.

## Prerequisites

- **Docker** – Required for `ci-local.sh` (integration and e2e) and for running the stack.
- **Env** – `config/.env.prod` (create via `./config/setup-env.sh prod`). Used by `ci-local.sh`.
- **Rust** – `cargo nextest run` (install with `cargo install nextest-cli` if needed).

## Summary

| Goal              | Command |
|-------------------|--------|
| Release gate      | `./scripts/test-prod-gate.sh` |
| Shorter local CI  | `./ci-local.sh all` |
| Unit only         | `./ci-local.sh unit` or `just test-backend` |
| Integration       | Start stack, then `./ci-local.sh integration` or `cargo test -p testing` |
| E2E smoke         | `./ci-local.sh e2e` |
| Frontend E2E (Playwright) | `npx playwright test` (stack or config as required) |
