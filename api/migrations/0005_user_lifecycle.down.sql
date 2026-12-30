-- 0005_user_lifecycle.down.sql
-- Reverts 0005. Users left in a non-'active' state are folded back to 'active'
-- (their roles/activation rows are dropped with the table below / columns below),
-- and passwordless users get a placeholder hash so password_hash can be NOT NULL again.

drop index if exists app_user_role_one_chairman_per_pos;

drop table if exists app_user_activation;

update app_user set password_hash = '' where password_hash is null;

alter table app_user
    alter column password_hash set not null,
    drop column if exists created_by,
    drop column if exists state,
    drop column if exists type;
