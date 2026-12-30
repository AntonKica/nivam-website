-- 0006_pii_contact.up.sql (PostgreSQL dialect)
-- User contact data (docs/010-user-contacts): separate PII table, 1:0..1 with app_user
-- (PK = user_id). The `pii_` prefix marks sensitive data as a category — future
-- pii_* tables (addresses, contract/banking info) follow the same naming.
-- All columns nullable; NO ROW = no contact data (a user may have none).
-- Data is externally owned (CSV import, docs/008) and self-service editable via
-- PUT /api/me; read-only in the admin UI.

create table pii_contact (
    user_id      integer primary key references app_user (id) on delete cascade,
    title_before text,
    first_name   text,
    middle_name  text,
    last_name    text,
    title_after  text,
    email        text,
    phone        text
);
