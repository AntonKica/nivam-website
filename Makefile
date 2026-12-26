DATABASE_URL := postgres://nivam_website_user@localhost/nivam_website_local
MIGRATIONS := api/migrations
PSQL := psql "$(DATABASE_URL)" -v ON_ERROR_STOP=1

.PHONY: db-setup db-migrate db-revert db-seed db-clean api api-watch client

db-setup:
	$(MAKE) db-clean db-migrate db-seed

db-migrate:
	DATABASE_URL=$(DATABASE_URL) sqlx migrate run --source $(MIGRATIONS)

db-revert:
	DATABASE_URL=$(DATABASE_URL) sqlx migrate revert --source $(MIGRATIONS)

db-seed:
	$(PSQL) \
		-c "\copy pos (code, human_code, name, abbrev, volume, activity_code) from 'enums/pos_enum.csv' with (format csv, header true)" \
		-c "\copy round (code, human_code, name) from 'enums/round_enum.csv' with (format csv, header true)" \
		-c "\copy competition_document_part (code, name) from 'enums/competition_document_part_enum.csv' with (format csv, header true)" \
		-c "insert into competition_document_part (code, name) values ('', 'žiadna časť')" \
		-c "\copy competition_document_type (code, name) from 'enums/competition_document_type_enum.csv' with (format csv, header true)" \
		-c "create table pos_category_src (pos_code text, category_code text, category_code_document text)" \
		-c "\copy pos_category_src from 'enums/pos_category.csv' with (format csv, header true)" \
		-c "insert into pos_category select pos_code, category_code, coalesce(category_code_document, '') from pos_category_src" \
		-c "drop table pos_category_src" \
		-c "create table prc_src (pos_code text, round_code text, category_code text, starts_on text, ends_on text, is_do text, has_mtz text)" \
		-c "\copy prc_src from 'enums/pos_round_category.csv' with (format csv, header true)" \
		-c "insert into pos_round_category select pos_code, round_code, category_code, to_date(starts_on, 'DD.MM.YYYY'), to_date(nullif(ends_on, ''), 'DD.MM.YYYY'), is_do::boolean, has_mtz::boolean from prc_src" \
		-c "drop table prc_src"

db-clean:
	$(PSQL) -c "drop schema public cascade; create schema public;"

api:
	cd api && DATABASE_URL=$(DATABASE_URL) DOCUMENT_DIR=../data/pos-documents cargo run

api-watch:
	cd api && DATABASE_URL=$(DATABASE_URL) DOCUMENT_DIR=../data/pos-documents cargo watch -x run

client:
	cd client && npm run dev

# One-time prereq for `make test-api`: #[sqlx::test] creates a fresh database per
# test, so the DATABASE_URL user needs CREATEDB (run as the postgres superuser).
db-create-test:
	psql "postgres://postgres@localhost/postgres" -c "alter user nivam_website_user createdb"

# Characterization tests: run with DATABASE_URL set; each test gets its own migrated DB.
test-api:
	cd api && DATABASE_URL=$(DATABASE_URL) cargo test
