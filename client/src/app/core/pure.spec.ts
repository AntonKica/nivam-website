// Characterization tests for pure.ts — a 1:1 port of test/pure.test.js
// (which guards the legacy module). Fixtures mirror enums/*.csv.
import { describe, it, expect } from 'vitest';
import {
  buildFilenameRx,
  parseFilename,
  extOf,
  categoryOfParsed,
  docCodeOf,
  entryKey,
  submittedKey,
  existingKeys,
  duplicateKeys,
  validateEntry,
  nameFromAttrs,
  yyOf,
  toIso,
  fmtD,
  dateText,
  statusText,
  bucketView,
  submittedGroups,
  validateUsername,
  validatePassword,
  isAdmin,
  typeLabel,
  roleLabel,
  roleText,
  safeRedirect,
  breadcrumb,
  changePasswordFormError,
  contactIsEmpty,
  contactName,
  contactSummary,
  contactToStrings,
  emptyContact,
  parseCsvRows,
  parseCsv,
  stringsToContact,
  validateContact,
  validateEmail,
  type CategoryDoc,
  type Entry,
  type EnumCode,
  type ParsedFilename,
  type Pos,
  type SubmittedRow,
  type TimelineEntry,
  type ValidateCtx,
} from './pure';

const POSES: Pos[] = [
  { code: 'fo', abbrev: 'F', volume: 68 },
  { code: 'ofj', abbrev: 'FJ', volume: 37 },
  { code: 'cho', abbrev: 'CH', volume: 63 },
  { code: 'ijso', abbrev: 'IJ', volume: 24 },
  { code: 'mo', abbrev: 'M', volume: 76 },
];
const ROUNDS: EnumCode[] = ['dk', 'sk', 'ok', 'kk', 'ck'].map((code) => ({ code }));
const PARTS: EnumCode[] = ['pr', 'ex', 'te', 'us'].map((code) => ({ code }));
const TYPES: EnumCode[] = ['ul', 'ri', 'pok', 'oh'].map((code) => ({ code }));
const CHO_CATS: CategoryDoc[] = ['A', 'B', 'C', 'D', 'EF'].map((c) => ({
  pos_code: 'cho',
  category_code: c,
  category_code_document: c,
}));
const IJSO_CATS: CategoryDoc[] = [
  { pos_code: 'ijso', category_code: 'ZaSŠ', category_code_document: '' },
];
const MO_CATS: CategoryDoc[] = ['A', 'B', 'C', 'Z5', 'Z6', 'Z7', 'Z8', 'Z9'].map((c) => ({
  pos_code: 'mo',
  category_code: c,
  category_code_document: c,
}));
const OFJ_CATS: CategoryDoc[] = ['1A', '2C'].map((c) => ({
  pos_code: 'ofj',
  category_code: c,
  category_code_document: c,
}));

const choRx = buildFilenameRx(POSES, ROUNDS, PARTS, TYPES, CHO_CATS);

describe('buildFilenameRx / parseFilename', () => {
  it('parses a full filename into groups', () => {
    const p = parseFilename(choRx, 'CH63kkAul27.pdf');
    expect(p).toMatchObject({
      part: '',
      type: 'ul',
      is_hungarian: false,
      ext: 'pdf',
      category_code_document: 'A',
    });
    expect(p!.raw.abbrev).toBe('CH');
    expect(p!.raw.volume).toBe('63');
    expect(p!.raw.round).toBe('kk');
    expect(p!.raw.yy).toBe('27');
  });

  it('parses part and the hungarian "m" suffix', () => {
    const p = parseFilename(choRx, 'CH63kkEFprul27m.pdf');
    expect(p).toMatchObject({
      part: 'pr',
      type: 'ul',
      is_hungarian: true,
      ext: 'pdf',
      category_code_document: 'EF',
    });
  });

  it('lowercases the extension', () => {
    expect(parseFilename(choRx, 'CH63kkAul27.PDF')!.ext).toBe('pdf');
  });

  it('prefers the longer abbreviation (F vs FJ)', () => {
    const rx = buildFilenameRx(POSES, ROUNDS, PARTS, TYPES, OFJ_CATS);
    const p = parseFilename(rx, 'FJ37sk1Aul27.pdf');
    expect(p).not.toBeNull();
    expect(p!.raw.abbrev).toBe('FJ');
    expect(p!.raw.volume).toBe('37');
    expect(p!.category_code_document).toBe('1A');
  });

  it('prefers the longer category_code_document (prefix shadowing), regardless of input order', () => {
    const cats: CategoryDoc[] = [
      { pos_code: 'x', category_code: 'A', category_code_document: 'A' },
      { pos_code: 'x', category_code: 'AB', category_code_document: 'AB' },
    ];
    const rx = buildFilenameRx([{ code: 'x', abbrev: 'X' }], ROUNDS, PARTS, TYPES, cats);
    expect(parseFilename(rx, 'X1kkABul27.pdf')!.category_code_document).toBe('AB');
  });

  it('parses a multi-char category_code_document (mo Z5)', () => {
    const rx = buildFilenameRx(POSES, ROUNDS, PARTS, TYPES, MO_CATS);
    const p = parseFilename(rx, 'M76kkZ5ul27.pdf');
    expect(p).toMatchObject({ category_code_document: 'Z5', raw: { volume: '76' } });
  });

  it('parses an empty category_code_document (ijso/ZaSŠ)', () => {
    const rx = buildFilenameRx(POSES, ROUNDS, PARTS, TYPES, IJSO_CATS);
    const p = parseFilename(rx, 'IJ24skul27.pdf');
    expect(p).not.toBeNull();
    expect(p!.category_code_document).toBe('');
    expect(p!.type).toBe('ul');
  });

  it('returns null for non-matching names', () => {
    expect(parseFilename(choRx, 'random.pdf')).toBeNull();
    expect(parseFilename(choRx, 'CH63xxAul27.pdf')).toBeNull(); // unknown round
    expect(parseFilename(choRx, 'CH63kkAul27')).toBeNull(); // no extension
    expect(parseFilename(null, 'CH63kkAul27.pdf')).toBeNull(); // no rx
  });
});

describe('extOf', () => {
  it('extracts and lowercases the extension', () => {
    expect(extOf('a.PDF')).toBe('pdf');
    expect(extOf('a.tar.gz')).toBe('gz');
    expect(extOf('.hidden')).toBe('hidden');
    expect(extOf('noext')).toBe('');
  });
});

describe('category mapping', () => {
  it('maps category_code_document <-> category_code', () => {
    expect(categoryOfParsed(CHO_CATS, { category_code_document: 'EF' } as ParsedFilename)).toBe(
      'EF',
    );
    expect(docCodeOf(CHO_CATS, 'EF')).toBe('EF');
    expect(docCodeOf(IJSO_CATS, 'ZaSŠ')).toBe('');
  });
  it('returns empty string for unknown/null', () => {
    expect(categoryOfParsed(CHO_CATS, null)).toBe('');
    expect(categoryOfParsed(CHO_CATS, { category_code_document: 'ZZ' } as ParsedFilename)).toBe('');
    expect(docCodeOf(CHO_CATS, 'ZZ')).toBe('');
  });
});

describe('keys', () => {
  const attrs = { part: 'pr', type: 'ul', is_hungarian: false, ext: 'pdf' };
  it('entryKey joins part|type|hungarian|ext, optionally prefixed with category', () => {
    expect(entryKey(attrs, false)).toBe('pr|ul|false|pdf');
    expect(entryKey({ category: 'A', ...attrs }, true)).toBe('A|pr|ul|false|pdf');
  });
  it('submittedKey mirrors entryKey over document_* fields', () => {
    const s: SubmittedRow = {
      document_part: 'pr',
      document_type: 'ul',
      is_hungarian: false,
      document_ext: 'pdf',
    };
    expect(submittedKey(s, false)).toBe('pr|ul|false|pdf');
    expect(submittedKey({ category_code: 'A', ...s }, true)).toBe('A|pr|ul|false|pdf');
  });
  it('duplicateKeys finds repeated combinations in the batch', () => {
    const e = (a: typeof attrs): Entry => ({ attrs: a, parsed: null, file: { size: 1 } });
    const dup = duplicateKeys([e(attrs), e({ ...attrs }), e({ ...attrs, type: 'ri' })], false);
    expect(dup.has('pr|ul|false|pdf')).toBe(true);
    expect(dup.has('pr|ri|false|pdf')).toBe(false);
  });
  it('existingKeys builds a set from submitted rows', () => {
    const k = existingKeys(
      [{ document_part: '', document_type: 'ul', is_hungarian: false, document_ext: 'pdf' }],
      false,
    );
    expect(k.has('|ul|false|pdf')).toBe(true);
    expect(k.has('|ri|false|pdf')).toBe(false);
  });
});

// entry factory for validateEntry; parsed shape mirrors parseFilename output
const mkParsed = (over: Record<string, string> = {}): ParsedFilename => ({
  part: '',
  type: 'ul',
  is_hungarian: false,
  ext: 'pdf',
  category_code_document: 'A',
  raw: { abbrev: 'CH', volume: '63', round: 'kk', type: 'ul', yy: '27', ext: 'pdf', ...over },
});
const mkEntry = ({
  attrs = {},
  parsed = mkParsed(),
  size = 1,
}: {
  attrs?: Partial<Entry['attrs']>;
  parsed?: ParsedFilename | null;
  size?: number;
} = {}): Entry => ({
  attrs: { part: '', type: 'ul', is_hungarian: false, ext: 'pdf', ...attrs },
  parsed,
  file: { size },
});
const docCtx: ValidateCtx = {
  posInfo: { code: 'cho', abbrev: 'CH', volume: 63 },
  round: 'kk',
  yy: '27',
  expectedDocCode: () => 'A',
};

describe('validateEntry (documents mode, withCategory=false)', () => {
  it('accepts a matching entry', () => {
    const e = mkEntry();
    expect(validateEntry(docCtx, e, [e], [], false)).toEqual({ errors: [], warnings: [] });
  });
  it('warns when the filename does not match the pattern', () => {
    const e = mkEntry({ parsed: null });
    const v = validateEntry(docCtx, e, [e], [], false);
    expect(v.errors).toEqual([]);
    expect(v.warnings).toEqual(['názov nezodpovedá očakávanému vzoru; vyplňte stĺpce ručne']);
  });
  it('warns listing every mismatching field, in fixed order', () => {
    const e = mkEntry({ parsed: mkParsed({ abbrev: 'B', volume: '61', round: 'sk', yy: '26' }) });
    e.parsed!.category_code_document = 'B';
    const v = validateEntry(docCtx, e, [e], [], false);
    expect(v.warnings).toEqual([
      'názov nesúhlasí s kontextom stránky (skratka, ročník, kolo, kategória, šk. rok)',
    ]);
  });
  it('errors when total size exceeds 100 MB (boundary: exactly 100 MB is ok)', () => {
    const MB = 1024 * 1024;
    const big = mkEntry({ size: 60 * MB });
    const big2 = mkEntry({ attrs: { type: 'ri' }, size: 60 * MB }); // distinct key: isolate the size error
    const v = validateEntry(docCtx, big, [big, big2], [], false);
    expect(v.errors).toEqual(['celková veľkosť súborov presahuje 100 MB']);
    const ok1 = mkEntry({ size: 50 * MB });
    const ok2 = mkEntry({ attrs: { type: 'ri' }, size: 50 * MB });
    const v2 = validateEntry(docCtx, ok1, [ok1, ok2], [], false);
    expect(v2.errors).toEqual([]);
  });
  it('errors on missing type', () => {
    const e = mkEntry({ attrs: { type: '' } });
    expect(validateEntry(docCtx, e, [e], [], false).errors).toContain('typ materiálu je povinný');
  });
  it('errors on in-batch duplicate (4-field key)', () => {
    const e1 = mkEntry();
    const e2 = mkEntry();
    const v = validateEntry(docCtx, e1, [e1, e2], [], false);
    expect(v.errors).toContain(
      'duplicita: rovnaká kombinácia časť/typ/maďarský/prípona je už v zozname',
    );
  });
  it('errors when already submitted', () => {
    const e = mkEntry();
    const submitted: SubmittedRow[] = [
      { document_part: '', document_type: 'ul', is_hungarian: false, document_ext: 'pdf' },
    ];
    expect(validateEntry(docCtx, e, [e], submitted, false).errors).toContain(
      'dokument už bol odovzdaný',
    );
  });
});

describe('validateEntry (documents_round mode, withCategory=true)', () => {
  const roundCtx: ValidateCtx = {
    posInfo: { code: 'cho', abbrev: 'CH', volume: 63 },
    round: 'kk',
    yy: '27',
    expectedDocCode: (attrs, parsed) => {
      const sel = CHO_CATS.find((c) => c.category_code === attrs.category);
      return sel ? sel.category_code_document || '' : parsed.category_code_document;
    },
  };
  it('errors when category is missing', () => {
    const e = mkEntry({ attrs: { category: '' } });
    expect(validateEntry(roundCtx, e, [e], [], true).errors).toContain('kategória je povinná');
  });
  it('warns on category mismatch against the selected category (5-field semantics)', () => {
    const e = mkEntry({ attrs: { category: 'EF' } }); // filename says A, selection says EF
    const v = validateEntry(roundCtx, e, [e], [], true);
    expect(v.warnings).toEqual(['názov nesúhlasí so zvolenými údajmi (kategória)']);
  });
  it('dup message includes kategória', () => {
    const e1 = mkEntry({ attrs: { category: 'A' } });
    const e2 = mkEntry({ attrs: { category: 'A' } });
    const v = validateEntry(roundCtx, e1, [e1, e2], [], true);
    expect(v.errors).toContain(
      'duplicita: rovnaká kombinácia kategória/časť/typ/maďarský/prípona je už v zozname',
    );
  });
  it('same key in a different category is not a duplicate / not existing', () => {
    const e = mkEntry({ attrs: { category: 'B' } });
    const submitted: SubmittedRow[] = [
      {
        category_code: 'A',
        document_part: '',
        document_type: 'ul',
        is_hungarian: false,
        document_ext: 'pdf',
      },
    ];
    expect(validateEntry(roundCtx, e, [e], submitted, true).errors).toEqual([]);
  });
});

describe('nameFromAttrs', () => {
  const base = { posInfo: { code: 'cho', abbrev: 'CH', volume: 63 } as Pos, round: 'kk', yy: '27' };
  it('builds the document name (documents mode)', () => {
    expect(
      nameFromAttrs(
        { ...base, categoryDocCode: 'A' },
        { part: '', type: 'ul', is_hungarian: false, ext: 'pdf' },
        false,
      ),
    ).toBe('CH63kkAul27.pdf');
    expect(
      nameFromAttrs(
        { ...base, categoryDocCode: 'A' },
        { part: 'pr', type: 'ul', is_hungarian: true, ext: 'docx' },
        false,
      ),
    ).toBe('CH63kkAprul27m.docx');
  });
  it('builds the document name (round mode uses docCodeOf(category))', () => {
    expect(
      nameFromAttrs(
        { ...base, categoryDocs: CHO_CATS },
        { category: 'EF', part: '', type: 'ul', is_hungarian: false, ext: 'pdf' },
        true,
      ),
    ).toBe('CH63kkEFul27.pdf');
  });
  it('tolerates missing posInfo', () => {
    expect(
      nameFromAttrs(
        { posInfo: null, round: 'kk', yy: '27', categoryDocCode: 'A' },
        { part: '', type: 'ul', is_hungarian: false, ext: 'pdf' },
        false,
      ),
    ).toBe('kkAul27.pdf');
  });
  it('round-trips through parseFilename', () => {
    const p = parseFilename(choRx, 'CH63kkEFprul27m.pdf')!;
    const attrs = { part: p.part, type: p.type, is_hungarian: p.is_hungarian, ext: p.ext };
    expect(nameFromAttrs({ ...base, categoryDocCode: 'EF' }, attrs, false)).toBe(
      'CH63kkEFprul27m.pdf',
    );
    expect(
      nameFromAttrs({ ...base, categoryDocs: CHO_CATS }, { category: 'EF', ...attrs }, true),
    ).toBe('CH63kkEFprul27m.pdf');
  });
});

describe('yyOf (school year, Sep–Dec rolls over)', () => {
  it('maps months to the school-year ending year', () => {
    expect(yyOf(new Date(2026, 4, 10))).toBe('26'); // May 2026 -> 2026
    expect(yyOf(new Date(2026, 7, 31))).toBe('26'); // Aug 2026 -> 2026
    expect(yyOf(new Date(2026, 8, 1))).toBe('27'); // Sep 2026 -> 2027
    expect(yyOf(new Date(2026, 11, 31))).toBe('27'); // Dec 2026 -> 2027
    expect(yyOf(new Date(2027, 0, 15))).toBe('27'); // Jan 2027 -> 2027
    expect(yyOf(new Date(2027, 8, 1))).toBe('28'); // Sep 2027 -> 2028
  });
});

describe('toIso / fmtD', () => {
  it('converts D.M.YYYY <-> ISO date', () => {
    expect(toIso('5.3.2026')).toBe('2026-03-05');
    expect(toIso('25.12.2026')).toBe('2026-12-25');
    expect(toIso('')).toBe('');
    expect(fmtD('2026-03-05')).toBe('5.3.2026');
    expect(fmtD('2027-01-05')).toBe('5.1.2027');
    expect(fmtD(toIso('5.3.2026'))).toBe('5.3.2026');
  });
});

describe('dateText / statusText (timeline)', () => {
  it('formats the four cell_text shapes', () => {
    expect(dateText({ starts_on: '2026-12-20', ends_on: null, is_do: true })).toBe('do 20.12.2026');
    expect(dateText({ starts_on: '2026-12-14', ends_on: '2026-12-17', is_do: true })).toBe(
      'do 14.12.2026/17.12.2026',
    );
    expect(dateText({ starts_on: '2026-03-14', ends_on: '2026-03-17', is_do: false })).toBe(
      '14.3.2026–17.3.2026',
    );
    expect(dateText({ starts_on: '2026-12-08', ends_on: null, is_do: false })).toBe('8.12.2026');
  });
  it('formats the [P/D] status', () => {
    expect(statusText({ received_on: '2026-12-01', distributed_on: null })).toBe('[P-]');
    expect(statusText({ received_on: '2026-12-01', distributed_on: '2026-12-05' })).toBe('[PD]');
    expect(statusText({ received_on: null, distributed_on: null })).toBe('[--]');
  });
});

describe('bucketView (timeline bucketing boundaries)', () => {
  const now = new Date(2026, 11, 26); // 2026-12-26, local midnight
  const e = (starts_on: string, key: string): TimelineEntry => {
    const [pos, round, cat] = key.split('|');
    return {
      starts_on,
      ends_on: null,
      is_do: false,
      received_on: null,
      distributed_on: null,
      pos_code: pos,
      round_code: round,
      category_code: cat,
    };
  };
  it('buckets past / today..+10d / +10..+20d / future, incl. exact edges', () => {
    const entries = [
      e('2026-12-25', 'mo|dk|A'), // yesterday -> past
      e('2026-12-26', 'mo|sk|A'), // today -> d10 (s < t is false)
      e('2027-01-05', 'mo|ok|A'), // exactly +10d -> d10
      e('2027-01-06', 'mo|kk|A'), // +10d+1 -> d20
      e('2027-01-15', 'mo|ck|A'), // exactly +20d -> d20
      e('2027-01-16', 'bio|dk|A'), // +20d+1 -> future
    ];
    const view = bucketView(entries, now);
    expect(view.map((v) => v.type + ':' + v.key)).toEqual([
      'sec:past',
      'row:mo|dk|A',
      'sec:d10',
      'row:mo|sk|A',
      'row:mo|ok|A',
      'sec:d20',
      'row:mo|kk|A',
      'row:mo|ck|A',
      'sec:future',
      'row:bio|dk|A',
    ]);
    expect(view[0].type === 'sec' && view[0].sec.label).toBe('Minulé');
    expect(view[2].type === 'sec' && view[2].sec.label).toBe('Dnes – +10 dní');
  });
  it('omits empty buckets and handles empty input', () => {
    expect(bucketView([], now)).toEqual([]);
    const view = bucketView([e('2027-06-01', 'mo|ck|A')], now);
    expect(view.map((v) => v.type + ':' + v.key)).toEqual(['sec:future', 'row:mo|ck|A']);
  });
});

describe('submittedGroups', () => {
  it('groups submitted rows by category_code, preserving order', () => {
    const a1: SubmittedRow = {
      category_code: 'A',
      document_part: null,
      document_type: 'ul',
      is_hungarian: false,
      document_ext: 'pdf',
    };
    const b: SubmittedRow = { ...a1, category_code: 'B' };
    const a2: SubmittedRow = { ...a1, category_code: 'A' };
    expect(submittedGroups([a1, b, a2])).toEqual([
      { category: 'A', rows: [a1, a2] },
      { category: 'B', rows: [b] },
    ]);
    expect(submittedGroups([])).toEqual([]);
  });
});

// docs/007-user-mgmt: username/password rules mirror api/src/users.rs (advisory client-side)
describe('validateUsername', () => {
  it('accepts 3-64 chars of [a-z0-9._-]', () => {
    expect(validateUsername('abc')).toBeNull();
    expect(validateUsername('a.b-c_d9')).toBeNull();
    expect(validateUsername('x'.repeat(64))).toBeNull();
  });
  it('rejects bad usernames', () => {
    expect(validateUsername('ab')).not.toBeNull(); // too short
    expect(validateUsername('x'.repeat(65))).not.toBeNull(); // too long
    expect(validateUsername('UPPER')).not.toBeNull(); // uppercase
    expect(validateUsername('has space')).not.toBeNull();
    expect(validateUsername('')).not.toBeNull();
  });
});

describe('validatePassword', () => {
  it('accepts 8-128 chars', () => {
    expect(validatePassword('12345678')).toBeNull();
    expect(validatePassword('x'.repeat(128))).toBeNull();
  });
  it('rejects short/long passwords', () => {
    expect(validatePassword('1234567')).not.toBeNull();
    expect(validatePassword('x'.repeat(129))).not.toBeNull();
    expect(validatePassword('')).not.toBeNull();
  });
});

describe('isAdmin', () => {
  it('is true only with the administrator role', () => {
    expect(isAdmin([{ role: 'administrator', pos_code: '' }])).toBe(true);
    expect(isAdmin([{ role: 'chairman', pos_code: 'mo' }])).toBe(false);
    expect(isAdmin([])).toBe(false);
  });
});

// --- docs/009: auth-bar labels, redirects, breadcrumbs, change-password form ---

describe('typeLabel (docs/009)', () => {
  it('maps user types to display labels', () => {
    expect(typeLabel('admin')).toBe('admin');
    expect(typeLabel('competition_official')).toBe('odborný garant');
  });
});

describe('roleLabel / roleText (docs/009)', () => {
  it('labels each role with pos and categories', () => {
    expect(roleLabel({ role: 'administrator', pos_code: '', categories: [] })).toBe(
      'administrátor',
    );
    expect(roleLabel({ role: 'chairman', pos_code: 'mo', categories: [] })).toBe('predseda mo');
    expect(roleLabel({ role: 'author_leader', pos_code: 'mo', categories: ['A', 'B'] })).toBe(
      'autor mo (A, B)',
    );
    expect(roleLabel({ role: 'author_leader', pos_code: 'mo', categories: [] })).toBe('autor mo');
  });
  it('joins multiple roles', () => {
    expect(
      roleText([
        { role: 'administrator', pos_code: '', categories: [] },
        { role: 'chairman', pos_code: 'mo', categories: [] },
      ]),
    ).toBe('administrátor, predseda mo');
  });
});

describe('safeRedirect (docs/009)', () => {
  it('accepts local absolute paths only', () => {
    expect(safeRedirect('/admin/user-management')).toBe('/admin/user-management');
    expect(safeRedirect('//evil.example')).toBe('/');
    expect(safeRedirect('https://evil.example')).toBe('/');
    expect(safeRedirect('relative')).toBe('/');
    expect(safeRedirect(null)).toBe('/');
    expect(safeRedirect(undefined)).toBe('/');
  });
});

describe('breadcrumb (docs/009)', () => {
  it('builds termínovník / pos / round / category with podklady links', () => {
    expect(breadcrumb('mo', 'dk', 'A')).toEqual([
      { label: 'termínovník', link: ['/terminovnik'] },
      { label: 'mo', link: ['/podklady', 'mo', 'dk'] },
      { label: 'dk. kolo', link: ['/podklady', 'mo', 'dk'] },
      { label: 'A', link: ['/podklady', 'mo', 'dk', 'A'] },
    ]);
  });
  it('omits the category segment for round pages', () => {
    const c = breadcrumb('mo', 'dk', null);
    expect(c.map((x) => x.label)).toEqual(['termínovník', 'mo', 'dk. kolo']);
  });
});

describe('changePasswordFormError (docs/009)', () => {
  it('requires non-empty new password matching the confirmation', () => {
    expect(changePasswordFormError('', '')).not.toBeNull();
    expect(changePasswordFormError('newsecret1', 'other')).not.toBeNull();
    expect(changePasswordFormError('newsecret1', 'newsecret1')).toBeNull();
  });
});

describe('parseCsvRows (docs/008 dialect: comma, RFC 4180 quotes, UTF-8 BOM)', () => {
  it('parses comma-separated rows with \\n and \\r\\n endings', () => {
    expect(parseCsvRows('a,b\nc,d\n')).toEqual([
      ['a', 'b'],
      ['c', 'd'],
    ]);
    expect(parseCsvRows('a,b\r\nc,d\r\n')).toEqual([
      ['a', 'b'],
      ['c', 'd'],
    ]);
  });
  it('strips a UTF-8 BOM', () => {
    expect(parseCsvRows('﻿a,b')).toEqual([['a', 'b']]);
  });
  it('handles RFC 4180 quoting: "" escape, embedded commas and newlines', () => {
    expect(parseCsvRows('a,"b""c","d,e","f\ng"')).toEqual([['a', 'b"c', 'd,e', 'f\ng']]);
  });
  it('returns null on unbalanced quotes', () => {
    expect(parseCsvRows('a,"b')).toBeNull();
  });
  it('keeps trailing empty fields and a final row without newline', () => {
    expect(parseCsvRows('a,')).toEqual([['a', '']]);
    expect(parseCsvRows('a,b\nc,')).toEqual([
      ['a', 'b'],
      ['c', ''],
    ]);
  });
});

describe('parseCsv', () => {
  it('rejects a header missing a required column as fileError', () => {
    const r = parseCsv('user\nx\n', ['username']);
    expect(r.fileError).toContain('Chýbajú povinné stĺpce: username');
    expect(r.rows).toEqual([]);
  });
  it('accepts extra columns and any column order (presence-only check)', () => {
    const r = parseCsv('note,username,extra\nx,alice,1\ny,bob,2\n', ['username']);
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.rows).toEqual([['alice'], ['bob']]);
  });
  it('extracts required columns by header position, ignoring extras', () => {
    const r = parseCsv(
      'is_chairman,username,pos_code,category_list,note\nfalse,leader,mo,"A B",x\n',
      ['username', 'pos_code', 'category_list', 'is_chairman'],
    );
    expect(r.fileError).toBeNull();
    expect(r.rows).toEqual([['leader', 'mo', 'A B', 'false']]);
  });
  it('rejects an empty file and unbalanced quotes', () => {
    expect(parseCsv('', ['username']).fileError).toBe('Prázdny súbor');
    expect(parseCsv('username\n"a', ['username']).fileError).toContain('neukončené');
  });
  it('returns data rows and skips blank lines', () => {
    const r = parseCsv('username\na\n\nb\n', ['username']);
    expect(r.fileError).toBeNull();
    expect(r.rows).toEqual([['a'], ['b']]);
    expect(r.errors).toEqual([]);
  });
  it('reports rows too short for the required columns (1-based file line)', () => {
    const r = parseCsv('a,b\n1,2\n3\n', ['a', 'b']);
    expect(r.rows).toEqual([['1', '2']]);
    expect(r.errors).toEqual([
      { row: 3, field: '', message: expect.stringContaining('málo stĺpcov') },
    ]);
  });
  it('ignores extra fields in data rows beyond the required columns', () => {
    const r = parseCsv('username,note\nalice,x,y,z\n', ['username']);
    expect(r.fileError).toBeNull();
    expect(r.rows).toEqual([['alice']]);
    expect(r.errors).toEqual([]);
  });
  it('extracts optional columns after the required ones; absent/short → empty (docs/010)', () => {
    // optional column in any header position
    const r = parseCsv('email,username\na@x.com,alice\n', ['username'], ['email']);
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.rows).toEqual([['alice', 'a@x.com']]);
    // a data row short for the OPTIONAL column pads with '' (the required one is present)
    const r1 = parseCsv('username,email\nalice,a@x.com\nbob\n', ['username'], ['email']);
    expect(r1.errors).toEqual([]);
    expect(r1.rows).toEqual([
      ['alice', 'a@x.com'],
      ['bob', ''],
    ]);
    // an optional column missing from the header entirely
    const r2 = parseCsv('username\nalice\n', ['username'], ['email']);
    expect(r2.rows).toEqual([['alice', '']]);
  });
});

describe('contact helpers (docs/010 pii_contact)', () => {
  it('validateEmail mirrors the server rule', () => {
    expect(validateEmail('a@b.co')).toBeNull();
    expect(validateEmail('a b@c.co')).toBe('Neplatný e-mail.');
    expect(validateEmail('a@b')).toBe('Neplatný e-mail.');
    expect(validateEmail('@b.co')).toBe('Neplatný e-mail.');
    expect(validateEmail('a@b.')).toBe('Neplatný e-mail.');
    expect(validateEmail('x'.repeat(255) + '@b.co')).toBe('Neplatný e-mail.');
  });
  it('validateContact returns the first invalid field with a Slovak label message', () => {
    expect(validateContact(emptyContact())).toBeNull();
    expect(validateContact({ ...emptyContact(), email: 'zle' })).toEqual({
      field: 'email',
      message: 'Neplatný e-mail.',
    });
    expect(validateContact({ ...emptyContact(), first_name: 'x'.repeat(65) })?.field).toBe(
      'first_name',
    );
    expect(validateContact({ ...emptyContact(), phone: '1'.repeat(33) })?.message).toContain(
      'Telefón',
    );
  });
  it('stringsToContact / contactToStrings are inverse, trimming and nulling empties', () => {
    const c = stringsToContact({ first_name: '  Fero ', email: '', phone: null });
    expect(c.first_name).toBe('Fero');
    expect(c.email).toBeNull();
    expect(c.phone).toBeNull();
    expect(contactToStrings(c)).toEqual({ ...contactToStrings(null), first_name: 'Fero' });
    expect(contactIsEmpty(emptyContact())).toBe(true);
    expect(contactIsEmpty(c)).toBe(false);
  });
  it('contactName joins the non-empty name parts; contactSummary adds the email', () => {
    const c = stringsToContact({
      title_before: 'Mgr.',
      first_name: 'Fero',
      last_name: 'Hrach',
      title_after: 'PhD.',
      email: 'fero@example.com',
    });
    expect(contactName(c)).toBe('Mgr. Fero Hrach PhD.');
    expect(contactSummary(c)).toBe('Mgr. Fero Hrach PhD. <fero@example.com>');
    expect(contactSummary(null)).toBe('—');
    expect(contactSummary(stringsToContact({ email: 'a@b.co' }))).toBe('a@b.co');
  });
});
