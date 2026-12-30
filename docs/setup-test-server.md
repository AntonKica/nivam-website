# One-time setup: test server (Arch Linux)

Target: `test.nivam-ulohy.online` on a fresh Arch box. Prod (`nivam-ulohy.online`) runs on a
separate machine provisioned the same way — see "Test and prod environments" at the bottom.

Prereqs: root/sudo access, DNS `A` and `AAAA` records for `test.nivam-ulohy.online`
pointing at the server's IPv4/IPv6, ports 22/80/443 open on both stacks.

## 1. Packages

```bash
pacman -Syu
pacman -S --needed nginx certbot certbot-nginx postgresql git rust nodejs npm sqlx-cli rsync
```

## 2. Dedicated user

```bash
useradd -m -s /bin/bash nivam-test
# SSH key auth only; disable password login in /etc/ssh/sshd_config
# deploy script restarts the service via sudo (only this one command):
echo 'nivam-test ALL=(root) NOPASSWD: /usr/bin/systemctl restart nivam-api-test, /usr/bin/systemctl stop nivam-api-test' | sudo tee /etc/sudoers.d/nivam-test
```

## 3. Directories and repo

```bash
sudo mkdir -p /srv/nivam/app /srv/nivam/data/test /srv/nivam/build/api /srv/nivam/build/client /srv/nivam/backups /etc/nivam
sudo chown -R nivam-test:nivam-test /srv/nivam
sudo chmod 750 /etc/nivam
sudo chown root:nivam-test /etc/nivam

# as nivam-test: add a read-only CodeBerg deploy key (ssh-keygen, add pubkey in CodeBerg settings)
sudo -u nivam-test git clone git@codeberg.org:<you>/nivam-website.git /srv/nivam/app
```

- `app` — git clone (source)
- `data/test` — `DOCUMENT_DIR` (uploaded files), backed up separately from the DB
- `build/api` — `CARGO_TARGET_DIR` for the release binary
- `build/client` — nginx web root (rsync of `client/dist-ng/browser`)

## 4. PostgreSQL

```bash
sudo -u postgres initdb -D /var/lib/postgres/data
sudo systemctl enable --now postgresql

sudo -u postgres psql <<'SQL'
CREATE DATABASE nivam_website_test;
CREATE USER nivam_website_user WITH PASSWORD '<generate one>';
GRANT ALL ON DATABASE nivam_website_test TO nivam_website_user;
\c nivam_website_test
GRANT ALL ON SCHEMA public TO nivam_website_user;
SQL
```

Postgres listens on localhost only by default — keep it that way.

## 5. Environment file

`/etc/nivam/api-test.env`, owner `root:nivam-test`, mode `640`:

```bash
DATABASE_URL=postgres://nivam_website_user:<password>@localhost/nivam_website_test
DOCUMENT_DIR=/srv/nivam/data/test
API_BIND=127.0.0.1:3000
SESSION_SECRET=<64 random chars, e.g. openssl rand -hex 32>
CORS_ALLOWED_ORIGINS=https://test.nivam-ulohy.online
```

`API_BIND` is host:port — test uses `3000`, prod uses `3001` (see bottom).
`SESSION_SECRET` signs the login session cookie (must be >= 64 bytes;
`openssl rand -hex 32` gives 64 chars — use a different one for prod).
Never commit this file; it lives only on the server.

## 6. systemd service

`/etc/systemd/system/nivam-api-test.service`:

```ini
[Unit]
Description=nivam API (test)
After=network.target postgresql.service

[Service]
User=nivam-test
Group=nivam-test
EnvironmentFile=/etc/nivam/api-test.env
Environment=CARGO_TARGET_DIR=/srv/nivam/build/api
WorkingDirectory=/srv/nivam/app/api
ExecStart=/srv/nivam/build/api/release/nivam-api
Restart=always
RestartSec=2
NoNewPrivileges=true
ProtectSystem=strict
ReadWritePaths=/srv/nivam/data/test
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable nivam-api-test   # start after first build, see section 8
```

## 7. nginx

`/etc/nginx/sites-available/test.nivam-ulohy.online.conf`:

```nginx
server {
    listen 80;
    listen [::]:80;
    server_name test.nivam-ulohy.online;

    root /srv/nivam/build/client;

    # match the API's 100 MB multipart limit (DefaultBodyLimit in api/src/app.rs build_app)
    client_max_body_size 100m;

    location /api/ {
        proxy_pass http://127.0.0.1:3000;
        proxy_read_timeout 300s;
        proxy_send_timeout 300s;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # block dotfiles (.git, .env, ...) — first regex wins, so keep this above
    # the SPA fallback below
    location ~ /\. {
       deny all;
       access_log off;
       log_not_found off;
    }

    # SPA fallback (Angular): real files (JS/CSS/favicon) are served as-is, every
    # other path falls back to index.html and the Angular router takes over
    # (routes: /, /terminovnik, /podklady/…, /documents/…, /timeline)
    location / {
        try_files $uri $uri/ /index.html;
    }
}
```

```bash
sudo ln -s /etc/nginx/sites-available/test.nivam-ulohy.online.conf /etc/nginx/sites-enabled/
sudo nginx -t
sudo systemctl enable --now nginx
```

## 8. TLS (certbot)

```bash
# with the [::]:80 listen directive present, certbot adds [::]:443 ssl as well
sudo certbot --nginx -d test.nivam-ulohy.online
sudo systemctl enable --now certbot-renew.timer 2>/dev/null || \
  echo '0 3 * * * root certbot renew --quiet' | sudo tee /etc/cron.d/certbot-renew
```

## 9. Deploy

Deployment is manual: one script on the server, run over SSH from your dev
machine. It checks out a release **tag** (never a branch head), migrates, builds,
restarts and health-checks.

### Releases & tags

Tag convention (canonical in `AGENTS.md` §6/§8): test deploys are annotated
`test-YYYYMMDD-N` tags (N starts at 1, increments per day) created on the `test`
branch; prod releases are annotated `prod-vX.Y.Z` tags on the `prod` branch. Never
tag `main`. Initial tag for what is currently deployed on test:
`git tag -a test-20261227-1 d5d8df82046d191cf0dedea5a573cffd7e110787 && git push origin test-20261227-1`.

```bash
git switch test && git merge main
git tag -a "test-$(date +%Y%m%d)-1" -m "deploy to test"
git push origin test "test-$(date +%Y%m%d)-1"
```

`deploy-test.sh` deploys the newest `test-*` tag by creatordate; pass a tag explicitly
to roll back: `deploy-test.sh test-20261227-1`. The tag lands in the build id via
`git describe --tags` (docs/005-build-identification/).

One-time install of the script (as root, from the repo on the server or copied over):

```bash
sudo cp /srv/nivam/app/deploy/deploy-test.sh /usr/local/sbin/deploy-test.sh
sudo chown root:nivam-test /usr/local/sbin/deploy-test.sh && sudo chmod 750 /usr/local/sbin/deploy-test.sh
```

First deploy (seeds the enum tables) + first admin user, run on the server as `nivam-test`:

```bash
ssh nivam-test@test.nivam-ulohy.online /usr/local/sbin/deploy-test.sh --seed
set -a; . /etc/nivam/api-test.env; set +a
HASH=$(cd /srv/nivam/app/api && cargo run --release --example hash_password -- '<choose-password>')
# state 'active' and type 'admin' are explicit: since migration 0005 the columns default
# to 'initial'/'competition_official' (only 'active' users may log in; 'admin' is
# seed-only), and the migration backfills only rows that existed before 0005 — a
# freshly inserted admin would otherwise be locked out / misclassified
psql "$DATABASE_URL" -c "insert into app_user (username, password_hash, state, type) values ('admin', '$HASH', 'active', 'admin') on conflict (username) do nothing"
# grant the administrator role ('' pos_code = global scope, ADR-004); after the first
# deploy that applies migration 0004, re-run just this line once:
psql "$DATABASE_URL" -c "insert into app_user_role (user_id, role_code, pos_code) select id, 'administrator', '' from app_user where username = 'admin' on conflict do nothing"
```

Every later deploy (after pushing the `test` branch and its tag to CodeBerg):

```bash
ssh nivam-test@test.nivam-ulohy.online /usr/local/sbin/deploy-test.sh            # newest test-* tag
ssh nivam-test@test.nivam-ulohy.online /usr/local/sbin/deploy-test.sh <tag>      # explicit tag / rollback
```

The script ends with health checks: `systemctl is-active` (alive/dead),
`curl http://127.0.0.1:3000/api/health` (process + DB) and
`curl https://test.nivam-ulohy.online/api/health` (through nginx + TLS).
`GET /api/health` runs `SELECT 1`: 200 `{"status":"ok","version","git","built","build"}`,
503 if the DB is down. `build` = `{git}-{built}` — the build identifier
(`docs/005-build-identification/`); on the server it reflects the checked-out tag/sha.

Rollback: `cp /srv/nivam/build/api/release/nivam-api.bak /srv/nivam/build/api/release/nivam-api && sudo systemctl restart nivam-api-test`,
or `git -C /srv/nivam/app checkout <prev-sha>` and rerun the deploy script.

## 10. Backups (DB + DOCUMENT_DIR)

`/usr/local/sbin/nivam-backup.sh`, owner `root`, mode `700`:

```bash
#!/bin/sh
set -eu
BACKUPS=/srv/nivam/backups
DB=nivam_website_test
DATA=/srv/nivam/data/test          # DOCUMENT_DIR
D=$(date +%Y%m%d)

# DB dump (as postgres) + upload storage
runuser -u postgres -- pg_dump "$DB" | gzip > "$BACKUPS/nivam_test_$D.sql.gz"
tar -czf "$BACKUPS/nivam_test_data_$D.tar.gz" -C "$(dirname "$DATA")" "$(basename "$DATA")"

# monthly snapshot on the 1st
if [ "$(date +%d)" = "01" ]; then
  M=$(date +%Y%m)
  runuser -u postgres -- pg_dump "$DB" | gzip > "$BACKUPS/nivam_test_monthly_$M.sql.gz"
  tar -czf "$BACKUPS/nivam_test_data_monthly_$M.tar.gz" -C "$(dirname "$DATA")" "$(basename "$DATA")"
fi

# retention: max 31 daily, max 3 monthly
find "$BACKUPS" -name 'nivam_test_[0-9]*.sql.gz'        -mtime +31 -delete
find "$BACKUPS" -name 'nivam_test_data_[0-9]*.tar.gz'   -mtime +31 -delete
find "$BACKUPS" -name 'nivam_test_monthly_*.sql.gz'     -mtime +92 -delete
find "$BACKUPS" -name 'nivam_test_data_monthly_*.tar.gz' -mtime +92 -delete
```

`/etc/systemd/system/nivam-backup.service` + `.timer` (daily 03:00). Runs as
root so it can read `DOCUMENT_DIR` (owned by `nivam-test`) and drop to
`postgres` for the dump:

```ini
# nivam-backup.service
[Service]
Type=oneshot
ExecStart=/usr/local/sbin/nivam-backup.sh
```

```ini
# nivam-backup.timer
[Unit]
Description=Daily nivam test backup (DB + documents)
[Timer]
OnCalendar=03:00
Persistent=true
[Install]
WantedBy=timers.target
```

```bash
sudo chmod 700 /usr/local/sbin/nivam-backup.sh
sudo systemctl daemon-reload
sudo systemctl enable --now nivam-backup.timer
```

## Test and prod environments

Prod runs on a **separate machine**, provisioned with the same steps as above; only the
names/values differ:

| | test | prod |
|---|---|---|
| domain | test.nivam-ulohy.online | nivam-ulohy.online |
| API port (`API_BIND`) | 127.0.0.1:3000 | 127.0.0.1:3001 |
| env file | /etc/nivam/api-test.env | /etc/nivam/api-prod.env |
| service | nivam-api-test.service | nivam-api-prod.service |
| database | nivam_website_test | nivam_website_prod |
| DOCUMENT_DIR | /srv/nivam/data/test | /srv/nivam/data/prod |
| CORS_ALLOWED_ORIGINS | https://test.nivam-ulohy.online | https://nivam-ulohy.online |
| nginx conf | sites-available/nivam-test.conf (proxy :3000) | sites-available/nivam-prod.conf (proxy :3001) |
| web root | /srv/nivam/build/client | /srv/nivam/build/client-prod |

The API reads the port from `API_BIND`, so no code changes are needed — just a
second env file, unit, nginx server block and database.
