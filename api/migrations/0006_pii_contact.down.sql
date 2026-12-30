-- 0006_pii_contact.down.sql
-- Reverts 0006: drops the PII contact table (contact data is discarded).

drop table if exists pii_contact;
