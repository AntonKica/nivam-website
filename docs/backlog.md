# Backlog — recorded future considerations

Not scheduled; each item becomes its own task (propose → review → implement) and, where
architectural, gets an ADR in `docs/adr/`. Resolved items are removed here and live in git
history + `docs/adr/` (ADR-001/002/003) + `docs/architecture.md`.

- **Role model**: admin / chairman / author-leader was designed (deleted
  `model_definition.rs`) but never enforced; `AuthUser` in `api/src/auth.rs` carries only
  `id`. Needs an ADR when implemented.
- **i18n (client-side resolution)**: localized text is resolved in the Angular client
  (message catalog keyed by locale, Slovak default); the server stays locale-neutral —
  error `code`s instead of prose (ADR-003), ISO dates instead of sk-SK-formatted
  strings (later), enum `name`s remain Slovak data (locale columns in the enum tables
  only if a second language is actually needed). ADR when implemented.
- **Concurrent file writes / fs lock**: concurrent submits to the same
  `{pos}/{round}/{cat}` directory (and submit-vs-delete races) are guarded only by the DB
  unique constraint — there is no filesystem lock. Consider: lock the parent directory,
  copy current files to a temporary location, write the updates, swap back on success
  (restore originals on failure), then remove the lock. For now the write-before-commit
  order in `api/src/documents.rs::document_submit` keeps disk and DB consistent; a crash
  mid-batch can leave orphan files, which a retry overwrites (the row was never committed).
