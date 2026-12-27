-- 0004_add_app_user_roles.up.sql (PostgreSQL dialect)
-- Role model (ADR-004). Roles are a hardcoded enum in the API (api/src/auth.rs::Role),
-- stored as role_code text; 'role' is a reserved word in PostgreSQL, so there is no
-- role lookup table. pos_code = '' means global scope (administrator) — the '' sentinel
-- precedent from pos_category.category_code_document; no FK on app_user_role.pos_code
-- because '' is not a pos row.

create table app_user_role (
    user_id   integer not null references app_user (id) on delete cascade,
    role_code text    not null
              check (role_code in ('administrator', 'chairman', 'author_leader')),
    pos_code  text    not null default '',
    primary key (user_id, role_code, pos_code)
);

-- Explicit category list of an author_leader assignment; no rows = no categories.
-- The FK to pos_category makes pos_code = '' impossible here.
create table app_user_role_category (
    user_id       integer not null,
    role_code     text    not null check (role_code = 'author_leader'),
    pos_code      text    not null,
    category_code text    not null,
    primary key (user_id, role_code, pos_code, category_code),
    foreign key (user_id, role_code, pos_code)
        references app_user_role (user_id, role_code, pos_code) on delete cascade,
    foreign key (pos_code, category_code)
        references pos_category (pos_code, category_code)
);
