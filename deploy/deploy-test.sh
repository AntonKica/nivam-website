#!/bin/sh
# deploy-test.sh — manual deploy on the test server (test.nivam-ulohy.online).
# Install once during one-time setup:
#   sudo cp deploy/deploy-test.sh /usr/local/sbin/deploy-test.sh
#   sudo chown root:nivam-test /usr/local/sbin/deploy-test.sh && sudo chmod 750 /usr/local/sbin/deploy-test.sh
# Run from your dev machine:
#   ssh nivam-test@test.nivam-ulohy.online /usr/local/sbin/deploy-test.sh          # normal deploy
#   ssh nivam-test@test.nivam-ulohy.online /usr/local/sbin/deploy-test.sh --seed   # first deploy only
# Rollback: copy the .bak binary back and restart, or git checkout <prev-sha> and rerun.
set -eu

APP=/srv/nivam/app
BUILD=/srv/nivam/build
BIN="$BUILD/api/release/nivam-api"
ENV_FILE=/etc/nivam/api-test.env

[ -f "$ENV_FILE" ] || { echo "not the test server: $ENV_FILE missing" >&2; exit 1; }
set -a; . "$ENV_FILE"; set +a   # DATABASE_URL, DOCUMENT_DIR, API_BIND, SESSION_SECRET

cd "$APP"
# the repo is owned by nivam-test — run git as that user, otherwise git aborts
# with "detected dubious ownership"
sudo -i -u nivam-test git -C "$APP" pull

# stop the API before migrating so the old binary never runs against a
# half-migrated schema; on any failure below the trap restarts it and aborts
sudo systemctl stop nivam-api-test
trap 'rc=$?; if [ $rc -ne 0 ]; then echo "deploy failed (rc=$rc), restarting nivam-api-test" >&2; sudo systemctl restart nivam-api-test || true; fi' EXIT

# migrations on every deploy; seed only on first deploy (--seed)
sqlx migrate run --source api/migrations
if [ "${1:-}" = "--seed" ]; then
  make -e db-migrate db-seed   # -e: let DATABASE_URL from the env file override the Makefile
fi

# keep the previous binary for rollback BEFORE building over it
[ -f "$BIN" ] && cp "$BIN" "$BIN.bak"

# clean build, then build api + client
rm -rf "$BUILD/api" "$BUILD/client" client/dist-ng
mkdir -p "$BUILD/api" "$BUILD/client"
(cd api && CARGO_TARGET_DIR="$BUILD/api" cargo build --release)
(cd client && npm ci && npm run build && rsync -a dist-ng/browser/ "$BUILD/client/")

sudo systemctl restart nivam-api-test
trap - EXIT   # service is back up; only health checks remain

# health checks: alive/dead, then functional (process + DB) locally and through nginx/TLS
systemctl is-active nivam-api-test
curl -sf http://127.0.0.1:3000/api/health
curl -sf https://test.nivam-ulohy.online/api/health
echo "DEPLOY OK"
