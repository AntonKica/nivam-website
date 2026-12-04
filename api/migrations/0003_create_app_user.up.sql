create table app_user (
    id             serial primary key,
    username       text not null unique,
    password_hash  text not null,
    last_logged_in timestamp
);
