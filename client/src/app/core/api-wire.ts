// Pure wire-format helpers for the /api contract — no Angular imports, so they
// are unit-testable in plain node vitest (api.service.spec.ts). Re-exported by
// api.service.ts.
import type { RowError, SubmitMeta } from './api.models';

/** One staged file plus its metadata for ApiService.documentSubmit. */
export interface SubmitEntry {
  file: Blob;
  name: string;
  part: string; // '' is sent as null (server stores '')
  type: string;
  ext: string;
  is_hungarian: boolean;
}

/**
 * Builds the exact multipart body the legacy client sent (api/src/documents.rs
 * ::document_submit): one `files` field per entry, in order, then a single
 * `metadata` field holding the JSON array of SubmitMeta with file_index.
 */
export function buildSubmitFormData(entries: SubmitEntry[]): FormData {
  const fd = new FormData();
  entries.forEach((e) => fd.append('files', e.file, e.name));
  fd.append(
    'metadata',
    JSON.stringify(
      entries.map((e, i): SubmitMeta => ({
        file_index: i,
        document_part: e.part || null,
        document_type: e.type,
        document_ext: e.ext,
        is_hungarian: e.is_hungarian,
      })),
    ),
  );
  return fd;
}

/**
 * Formats an HttpErrorResponse as `status + ' ' + message`. Error bodies are JSON
 * `{"code","message"}` (ADR-003); a plain-text body is used as-is, and a missing
 * body falls back to the bare status.
 */
export function apiErrorMessage(err: unknown): string {
  if (typeof err === 'object' && err !== null && 'status' in err) {
    const e = err as { status: number; error?: unknown };
    const body = e.error;
    const message =
      typeof body === 'string'
        ? body
        : body !== null && typeof body === 'object' && 'message' in body
          ? String((body as { message: unknown }).message)
          : '';
    return message ? `${e.status} ${message}` : `${e.status}`;
  }
  return String(err);
}

/**
 * Per-row `errors` of a 422 `validation_failed` body (bulk endpoints, docs/008) — `[]` for
 * any other error. Each entry is `{row, field, message}` (see crate::error::RowError).
 */
export function apiRowErrors(err: unknown): RowError[] {
  if (typeof err === 'object' && err !== null && 'error' in err) {
    const body = (err as { error?: unknown }).error;
    if (body !== null && typeof body === 'object' && 'errors' in body) {
      const errs = (body as { errors?: unknown }).errors;
      if (Array.isArray(errs)) return errs as RowError[];
    }
  }
  return [];
}
