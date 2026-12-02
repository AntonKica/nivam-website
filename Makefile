DB := sqlite.db
DATABASE_URL := sqlite://$(DB)?mode=rwc
MIGRATIONS := api/migrations

.PHONY: db-setup db-migrate db-revert db-seed db-clean api api-watch client

db-setup:
	$(MAKE) db-clean db-migrate db-seed

db-migrate:
	DATABASE_URL=$(DATABASE_URL) sqlx migrate run --source $(MIGRATIONS)

db-revert:
	DATABASE_URL=$(DATABASE_URL) sqlx migrate revert --source $(MIGRATIONS)

db-seed:
	sqlite3 $(DB) ".import --csv --skip 1 enums/pos_enum.csv pos" \
		".import --csv --skip 1 enums/round_enum.csv round" \
		".import --csv --skip 1 enums/competition_document_part_enum.csv competition_document_part" \
		"insert into competition_document_part (code, name) values ('', 'žiadna časť')" \
		".import --csv --skip 1 enums/competition_document_type_enum.csv competition_document_type" \
		"create temp table prc_src (pos_code text, round_code text, category_code text, starts_on text, ends_on text, is_do text, has_mtz text)" \
		".import --csv --skip 1 enums/pos_round_category.csv prc_src" \
		"insert into pos_round_category select pos_code, round_code, category_code, starts_on, nullif(ends_on, ''), is_do = 'true', has_mtz = 'true' from prc_src" \
		".import --csv --skip 1 enums/pos_category.csv pos_category" \

db-clean:
	rm -f $(DB)

api:
	cd api && NIVAM_DB=../$(DB) DOCUMENT_DIR=../data/pos-documents cargo run

api-watch:
	cd api && NIVAM_DB=../$(DB) DOCUMENT_DIR=../data/pos-documents cargo watch -x run

client:
	cd client && npm run dev
