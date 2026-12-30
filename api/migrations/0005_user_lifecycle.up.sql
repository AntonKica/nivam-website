-- 0005_user_lifecycle.up.sql (PostgreSQL dialect)
-- User lifecycle (docs/007-user-mgmt/user-management.md): state machine on app_user
-- plus single-use activation tokens. No PG enum type (ADR-004 pattern: hardcoded Rust
-- enum api/src/auth.rs::UserState + CHECK here).
-- password_hash becomes nullable: users created by an administrator start in 'initial'
-- with no password; the hash is set when they activate via app_user_activation.
-- Existing users (the manually seeded administrator) are backfilled to 'active'.
-- `type` records the context the user was created under ('admin' is seed-only, never via API);
-- existing administrator role rows are folded into it.
-- One chairman per pos, enforced at the DB level (the only writer of pos-scoped roles is
-- PUT /api/pos/{pos}/role-mapping, which replaces the pos mapping in one tx).

alter table app_user
    alter column password_hash drop not null,
    add column state text not null default 'initial'
        check (state in ('initial', 'pending_activation', 'active', 'disabled', 'removed')),
    add column created_by integer references app_user (id),  -- nullable: the seeded admin has none
    add column type text not null default 'competition_official'
        check (type in ('admin', 'competition_official'));

update app_user set state = 'active';

update app_user set type = 'admin'
    where id in (select user_id from app_user_role where role_code = 'administrator');

create unique index app_user_role_one_chairman_per_pos
    on app_user_role (pos_code) where role_code = 'chairman';

create table app_user_activation (
    user_id          integer not null primary key references app_user (id) on delete cascade,
    activation_token uuid    not null unique default gen_random_uuid(),  -- v4, built-in, no extension
    created_on       timestamp not null default (now() at time zone 'UTC'),
    expires_on       timestamp not null,  -- created_on + 30 days, set by the app
    activated        boolean not null default false  -- single-use token
);
