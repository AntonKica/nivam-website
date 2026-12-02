-- 0001_create_enums.up.sql (SQLite dialect)
-- Lookup tables for enums/pos_enum.csv, enums/round_enum.csv,
-- enums/pos_round_category.csv, enums/competition_document_part_enum.csv,
-- enums/competition_document_type_enum.csv.

create table competition_document_part (
    code text primary key,
    name text not null unique
);

create table competition_document_type (
    code text primary key,
    name text not null unique
);

create table pos (
    code          text primary key,
    human_code    text not null unique,
    name          text not null,
    abbrev        text,
    volume        integer check (volume > 0),
    activity_code integer
);

create table round (
    code       text primary key,
    human_code text not null unique,
    name       text not null unique
);
create table pos_category (
    pos_code      text    not null references pos (code),
    category_code text    not null,
    category_code_document text    not null,
    primary key (pos_code, category_code)
);

create table pos_round_category (
    pos_code      text    not null references pos (code),
    round_code    text    not null,
    category_code text    not null,
    starts_on     date    not null,
    ends_on       date,
    is_do         integer not null check (is_do in (0, 1)),
    has_mtz       integer not null check (has_mtz in (0, 1)),
    primary key (pos_code, round_code, category_code)
    foreign key (pos_code, category_code) references pos_category(pos_code, category_code)
);
                        
