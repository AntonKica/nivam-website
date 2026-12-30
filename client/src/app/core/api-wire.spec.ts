// Tests for the pure wire-format helpers in api-wire.ts (no TestBed, no Angular
// imports): buildSubmitFormData must reproduce the exact multipart body the
// legacy client sent, and apiErrorMessage the legacy `status + ' ' + text` strings.
import { describe, it, expect } from 'vitest';
import { apiErrorMessage, apiRowErrors, buildSubmitFormData, type SubmitEntry } from './api-wire';

const entry = (over: Partial<SubmitEntry>): SubmitEntry => ({
  file: new File(['x'], over.name ?? 'f.bin'),
  name: over.name ?? 'f.bin',
  part: '',
  type: 'ul',
  ext: 'bin',
  is_hungarian: false,
  ...over,
});

describe('buildSubmitFormData', () => {
  it('appends one files field per entry in order, then a single metadata JSON array', () => {
    const fd = buildSubmitFormData([
      entry({ file: new File(['a'], 'a.pdf'), name: 'a.pdf', part: 'pr', ext: 'pdf' }),
      entry({
        file: new File(['b'], 'b.zip'),
        name: 'b.zip',
        type: 'ri',
        ext: 'zip',
        is_hungarian: true,
      }),
    ]);
    const files = fd.getAll('files') as File[];
    expect(files.map((f) => f.name)).toEqual(['a.pdf', 'b.zip']);
    expect(files[0].size).toBe(1);
    expect(JSON.parse(fd.get('metadata') as string)).toEqual([
      {
        file_index: 0,
        document_part: 'pr',
        document_type: 'ul',
        document_ext: 'pdf',
        is_hungarian: false,
      },
      {
        file_index: 1,
        document_part: null,
        document_type: 'ri',
        document_ext: 'zip',
        is_hungarian: true,
      },
    ]);
  });

  it('maps empty part to null (server stores "" for no part)', () => {
    const fd = buildSubmitFormData([entry({ name: 'n.pdf', part: '', ext: 'pdf' })]);
    const meta = JSON.parse(fd.get('metadata') as string);
    expect(meta[0].document_part).toBeNull();
  });

  it('empty entries produce no files and an empty metadata array', () => {
    const fd = buildSubmitFormData([]);
    expect(fd.getAll('files')).toEqual([]);
    expect(JSON.parse(fd.get('metadata') as string)).toEqual([]);
  });
});

describe('apiErrorMessage', () => {
  it('formats an HttpErrorResponse-like error as "status body"', () => {
    expect(apiErrorMessage({ status: 409, error: 'document already submitted' })).toBe(
      '409 document already submitted',
    );
  });

  it('reads message from the ADR-003 JSON error body {code, message}', () => {
    expect(
      apiErrorMessage({
        status: 409,
        error: { code: 'conflict', message: 'document already submitted' },
      }),
    ).toBe('409 document already submitted');
    expect(
      apiErrorMessage({ status: 404, error: { code: 'not_found', message: 'unknown pos' } }),
    ).toBe('404 unknown pos');
  });

  it('falls back to the bare status when the body carries no message', () => {
    expect(apiErrorMessage({ status: 500, error: {} })).toBe('500');
    expect(apiErrorMessage({ status: 401 })).toBe('401');
  });

  it('stringifies non-HTTP errors', () => {
    expect(apiErrorMessage(new Error('boom'))).toBe('Error: boom');
    expect(apiErrorMessage('x')).toBe('x');
  });
});

describe('apiRowErrors (docs/008: 422 validation_failed per-row errors)', () => {
  it('reads the errors array of a 422 body', () => {
    expect(
      apiRowErrors({
        status: 422,
        error: {
          code: 'validation_failed',
          message: 'invalid rows',
          errors: [
            { row: 2, field: 'username', message: 'neplatné meno' },
            { row: 4, field: 'pos_code', message: 'neznáma súťaž' },
          ],
        },
      }),
    ).toEqual([
      { row: 2, field: 'username', message: 'neplatné meno' },
      { row: 4, field: 'pos_code', message: 'neznáma súťaž' },
    ]);
  });

  it('returns [] for bodies without errors and for non-HTTP errors', () => {
    expect(
      apiRowErrors({ status: 422, error: { code: 'validation_failed', message: 'x' } }),
    ).toEqual([]);
    expect(apiRowErrors({ status: 409, error: { code: 'conflict', message: 'x' } })).toEqual([]);
    expect(apiRowErrors({ status: 500, error: 'text' })).toEqual([]);
    expect(apiRowErrors(new Error('boom'))).toEqual([]);
    expect(apiRowErrors({ status: 422, error: { errors: 'not-an-array' } })).toEqual([]);
  });
});
