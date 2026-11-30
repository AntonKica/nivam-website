create table round_document_submission (
    pos_code      text    not null,
    round_code    text    not null,
    category_code text    not null,
    received_on     date    not null,
    updated_on     text    not null,
    distributed_on     date    null,
    primary key (pos_code, round_code, category_code)
    foreign key (pos_code, round_code, category_code) references pos_round_category(pos_code, round_code, category_code)
);
