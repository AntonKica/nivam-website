create table round_category_submission_info (
    pos_code      text    not null,
    round_code    text    not null,
    category_code text    not null,
    received_on     date    not null,
    updated_on     text    not null,
    distributed_on     date    null,
    primary key (pos_code, round_code, category_code)
    foreign key (pos_code, round_code, category_code) references pos_round_category(pos_code, round_code, category_code)
);

create table round_document_submission (
    pos_code         text not null,
    round_code       text not null,
    category_code    text not null,
    document_part    text not null references competition_document_part (code),
    document_type    text not null references competition_document_type (code),
    document_ext     text not null,
    is_hungarian     int not null check (is_hungarian in (0, 1)),
    original_name    text not null,
    updated_on       text not null,
    primary key (pos_code, round_code, category_code, document_part, document_type, document_ext, is_hungarian),
    foreign key (pos_code, round_code, category_code)
        references pos_round_category (pos_code, round_code, category_code)
);
