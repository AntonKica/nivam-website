// Pure, DOM-free logic of the nivam client, ported 1:1 from legacy/src/pure.js
// (only `this` was replaced by explicit arguments). Guarded by pure.spec.ts —
// the same characterization tests that guard the legacy module.
//
// Filename convention (mirrors api/src/util.rs::document_name):
//   {abbrev}{volume}{round}{category_code_document}[{part}]{type}{yy}[m].{ext}

export interface Pos {
  code: string;
  name?: string;
  abbrev?: string | null;
  volume?: number;
}

export interface EnumCode {
  code: string;
  name?: string;
}

export interface CategoryDoc {
  pos_code: string;
  category_code: string;
  category_code_document: string;
}

/** Named capture groups of the filename regex. */
export interface RawGroups {
  abbrev: string;
  volume: string;
  round: string;
  category_code_document?: string;
  part?: string;
  type: string;
  yy: string;
  m?: string;
  ext: string;
}

export interface ParsedFilename {
  part: string;
  type: string;
  is_hungarian: boolean;
  ext: string;
  category_code_document: string;
  raw: RawGroups;
}

export interface EntryAttrs {
  category?: string;
  part: string;
  type: string;
  is_hungarian: boolean;
  ext: string;
}

/** A file staged for upload; only `file.size` is used by validation. */
export interface Entry {
  attrs: EntryAttrs;
  parsed: ParsedFilename | null;
  file: { size: number };
}

/** A document row as returned by /api/document/... (optionally tagged with category_code). */
export interface SubmittedRow {
  category_code?: string;
  document_part: string | null;
  document_type: string;
  is_hungarian: boolean;
  document_ext: string;
}

export interface ValidateCtx {
  posInfo: Pos | null;
  round: string;
  yy: string;
  expectedDocCode: (attrs: EntryAttrs, parsed: ParsedFilename) => string;
}

export interface ValidateResult {
  errors: string[];
  warnings: string[];
}

export interface NameCtx {
  posInfo: Pos | null;
  round: string;
  yy: string;
  categoryDocs?: CategoryDoc[];
  categoryDocCode?: string;
}

export interface TimelineEntry {
  starts_on: string;
  ends_on: string | null;
  is_do: boolean;
  received_on: string | null;
  distributed_on: string | null;
  pos_code: string;
  round_code: string;
  category_code: string;
}

export interface BucketDef<T extends TimelineEntry = TimelineEntry> {
  key: string;
  label: string;
  rows: T[];
}

export type ViewItem<T extends TimelineEntry = TimelineEntry> =
  { type: 'sec'; key: string; sec: BucketDef<T> } | { type: 'row'; key: string; e: T };

const escRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const altOf = (arr: EnumCode[]) =>
  arr
    .map((c) => c.code)
    .sort((a, b) => b.length - a.length)
    .join('|');

export function buildFilenameRx(
  poses: Pos[],
  roundCodes: EnumCode[],
  partCodes: EnumCode[],
  typeCodes: EnumCode[],
  categoryDocs: CategoryDoc[],
): RegExp {
  // longest codes first so a prefix code never shadows a longer one
  const catAlt = categoryDocs
    .map((c) => c.category_code_document)
    .filter(Boolean)
    .sort((a, b) => b.length - a.length)
    .map(escRe)
    .join('|');
  // anchor the abbreviation to real pos abbreviations (longest first) so a
  // greedy letter run can't swallow a category/part letter, e.g. "CH..."
  const abbrevAlt = poses
    .map((p) => p.abbrev)
    .filter((a): a is string => !!a)
    .sort((a, b) => b.length - a.length)
    .map(escRe)
    .join('|');
  return new RegExp(
    '^(?<abbrev>' +
      abbrevAlt +
      ')(?<volume>\\d+)(?<round>' +
      altOf(roundCodes) +
      ')' +
      '(?<category_code_document>' +
      catAlt +
      ')?(?:(?<part>' +
      altOf(partCodes) +
      '))?' +
      '(?<type>' +
      altOf(typeCodes) +
      ')(?<yy>\\d{2})(?<m>m)?' +
      '\\.(?<ext>[A-Za-z0-9]+)$',
  );
}

export function parseFilename(rx: RegExp | null, name: string): ParsedFilename | null {
  const m = rx ? rx.exec(name) : null;
  if (!m || !m.groups) return null;
  const g = m.groups as unknown as RawGroups;
  return {
    part: g.part || '',
    type: g.type,
    is_hungarian: !!g.m,
    ext: g.ext.toLowerCase(),
    category_code_document: g.category_code_document || '',
    raw: g,
  };
}

export function extOf(name: string): string {
  const i = name.lastIndexOf('.');
  return i === -1 ? '' : name.slice(i + 1).toLowerCase();
}

// map the parsed category_code_document back to category_code
export function categoryOfParsed(categoryDocs: CategoryDoc[], p: ParsedFilename | null): string {
  if (!p) return '';
  const docCode = p.category_code_document || '';
  const c = categoryDocs.find((c) => c.category_code_document === docCode);
  return c ? c.category_code : '';
}

export function docCodeOf(categoryDocs: CategoryDoc[], categoryCode: string): string {
  const c = categoryDocs.find((c) => c.category_code === categoryCode);
  return c ? c.category_code_document || '' : '';
}

export function entryKey(attrs: EntryAttrs, withCategory: boolean): string {
  const f: (string | boolean | null | undefined)[] = [
    attrs.part,
    attrs.type,
    attrs.is_hungarian,
    attrs.ext,
  ];
  if (withCategory) f.unshift(attrs.category);
  return f.join('|');
}

export function submittedKey(s: SubmittedRow, withCategory: boolean): string {
  const f: (string | boolean | null | undefined)[] = [
    s.document_part,
    s.document_type,
    s.is_hungarian,
    s.document_ext,
  ];
  if (withCategory) f.unshift(s.category_code);
  return f.join('|');
}

export function existingKeys(submitted: SubmittedRow[], withCategory: boolean): Set<string> {
  return new Set(submitted.map((s) => submittedKey(s, withCategory)));
}

export function duplicateKeys(entries: Entry[], withCategory: boolean): Set<string> {
  const counts = new Map<string, number>();
  for (const e of entries) {
    const k = entryKey(e.attrs, withCategory);
    counts.set(k, (counts.get(k) || 0) + 1);
  }
  return new Set([...counts].filter(([, n]) => n > 1).map(([k]) => k));
}

// withCategory=false: 'documents' page (fixed category); true: 'documents_round'.
export function validateEntry(
  ctx: ValidateCtx,
  e: Entry,
  entries: Entry[],
  submitted: SubmittedRow[],
  withCategory: boolean,
): ValidateResult {
  const errors: string[] = [];
  const warnings: string[] = [];
  if (withCategory && !e.attrs.category) errors.push('kategória je povinná');
  if (!e.parsed) {
    warnings.push('názov nezodpovedá očakávanému vzoru; vyplňte stĺpce ručne');
  } else {
    const p: Partial<Pos> = ctx.posInfo || {};
    const mm: string[] = [];
    if (p.abbrev !== undefined && e.parsed.raw.abbrev !== p.abbrev) mm.push('skratka');
    if (p.volume !== undefined && e.parsed.raw.volume !== String(p.volume)) mm.push('ročník');
    if (e.parsed.raw.round !== ctx.round) mm.push('kolo');
    if (e.parsed.category_code_document !== ctx.expectedDocCode(e.attrs, e.parsed))
      mm.push('kategória');
    if (e.parsed.raw.yy !== ctx.yy) mm.push('šk. rok');
    if (mm.length)
      warnings.push(
        withCategory
          ? 'názov nesúhlasí so zvolenými údajmi (' + mm.join(', ') + ')'
          : 'názov nesúhlasí s kontextom stránky (' + mm.join(', ') + ')',
      );
  }
  const totalSize = entries.reduce((s, x) => s + x.file.size, 0);
  if (totalSize > 100 * 1024 * 1024) errors.push('celková veľkosť súborov presahuje 100 MB');
  if (!e.attrs.type) errors.push('typ materiálu je povinný');
  if (duplicateKeys(entries, withCategory).has(entryKey(e.attrs, withCategory)))
    errors.push(
      withCategory
        ? 'duplicita: rovnaká kombinácia kategória/časť/typ/maďarský/prípona je už v zozname'
        : 'duplicita: rovnaká kombinácia časť/typ/maďarský/prípona je už v zozname',
    );
  if (existingKeys(submitted, withCategory).has(entryKey(e.attrs, withCategory)))
    errors.push('dokument už bol odovzdaný');
  return { errors, warnings };
}

export function nameFromAttrs(ctx: NameCtx, attrs: EntryAttrs, withCategory: boolean): string {
  const p: Partial<Pos> = ctx.posInfo || {};
  const docCode = withCategory
    ? docCodeOf(ctx.categoryDocs || [], attrs.category || '')
    : ctx.categoryDocCode;
  return (
    (p.abbrev || '') +
    (p.volume !== undefined ? p.volume : '') +
    ctx.round +
    docCode +
    (attrs.part || '') +
    (attrs.type || '') +
    ctx.yy +
    (attrs.is_hungarian ? 'm' : '') +
    '.' +
    (attrs.ext || '')
  );
}

// School year yy: Sep–Dec rolls over to next calendar year ("27" in 2026/27).
export function yyOf(d?: Date): string {
  const n = d || new Date();
  const ending = n.getMonth() >= 8 ? n.getFullYear() + 1 : n.getFullYear();
  return String(ending % 100).padStart(2, '0');
}

// "5.3.2026" -> "2026-03-05" (for <input type="date">)
export function toIso(s: string): string {
  if (!s) return '';
  const [d, m, y] = s.split('.');
  return `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
}

// "2026-03-05" -> "5.3.2026"
export function fmtD(iso: string): string {
  const [y, m, d] = iso.split('-');
  return `${+d}.${+m}.${y}`;
}

// same rules as the server terminovnik cell_text: "do X", "do X/Y", "X–Y", "X"
export function dateText(e: { starts_on: string; ends_on: string | null; is_do: boolean }): string {
  const start = fmtD(e.starts_on);
  const end = e.ends_on ? fmtD(e.ends_on) : '';
  if (e.is_do) return end ? `do ${start}/${end}` : `do ${start}`;
  return end ? `${start}–${end}` : start;
}

export function statusText(e: {
  received_on: string | null;
  distributed_on: string | null;
}): string {
  return `[${e.received_on ? 'P' : '-'}${e.distributed_on ? 'D' : '-'}]`;
}

// Flat view list for the timeline: {type:'sec'} header item followed by its
// {type:'row'} items. Buckets by starts_on: past (< today), d10 (today..+10d),
// d20 (+10..+20d), future.
export function bucketView<T extends TimelineEntry>(entries: T[], now?: Date): ViewItem<T>[] {
  const DAY = 86400000;
  const today = now ? new Date(now.getTime()) : new Date();
  today.setHours(0, 0, 0, 0);
  const t = today.getTime();
  const parseIso = (s: string) => {
    const [y, m, d] = s.split('-').map(Number);
    return new Date(y, m - 1, d).getTime();
  };
  const buckets: Record<'past' | 'd10' | 'd20' | 'future', T[]> = {
    d10: [],
    d20: [],
    future: [],
    past: [],
  };
  for (const e of entries) {
    const s = parseIso(e.starts_on);
    if (s < t) buckets.past.push(e);
    else if (s <= t + 10 * DAY) buckets.d10.push(e);
    else if (s <= t + 20 * DAY) buckets.d20.push(e);
    else buckets.future.push(e);
  }
  // chronological order: past first, then upcoming windows
  const defs: BucketDef<T>[] = [
    { key: 'past', label: 'Minulé', rows: buckets.past },
    { key: 'd10', label: 'Dnes – +10 dní', rows: buckets.d10 },
    { key: 'd20', label: '+10 – +20 dní', rows: buckets.d20 },
    { key: 'future', label: '+20 dní a viac', rows: buckets.future },
  ];
  const out: ViewItem<T>[] = [];
  for (const sec of defs) {
    if (!sec.rows.length) continue;
    out.push({ type: 'sec', key: sec.key, sec });
    for (const e of sec.rows) {
      out.push({ type: 'row', key: e.pos_code + '|' + e.round_code + '|' + e.category_code, e });
    }
  }
  return out;
}

export function submittedGroups(
  submitted: SubmittedRow[],
): { category: string | undefined; rows: SubmittedRow[] }[] {
  const m = new Map<string | undefined, SubmittedRow[]>();
  for (const s of submitted) {
    if (!m.has(s.category_code)) m.set(s.category_code, []);
    m.get(s.category_code)!.push(s);
  }
  return [...m.entries()].map(([category, rows]) => ({ category, rows }));
}

// --- user management (docs/007-user-mgmt); mirrors the API validation in api/src/users.rs ---
// (the API is authoritative; these client checks are advisory, for form feedback)

export const USERNAME_MIN = 3;
export const USERNAME_MAX = 64;
export const PASSWORD_MIN = 8;
export const PASSWORD_MAX = 128;

const USERNAME_RX = /^[a-z0-9._-]+$/;

/** null = valid; otherwise a Slovak error message. */
export function validateUsername(username: string): string | null {
  if (
    username.length < USERNAME_MIN ||
    username.length > USERNAME_MAX ||
    !USERNAME_RX.test(username)
  ) {
    return `Meno musí mať ${USERNAME_MIN}–${USERNAME_MAX} znakov z [a-z0-9._-]`;
  }
  return null;
}

/** null = valid; otherwise a Slovak error message. */
export function validatePassword(password: string): string | null {
  if (password.length < PASSWORD_MIN || password.length > PASSWORD_MAX) {
    return `Heslo musí mať ${PASSWORD_MIN}–${PASSWORD_MAX} znakov`;
  }
  return null;
}

/** Whether the role list contains the global administrator role (admin route guard). */
export function isAdmin(roles: { role: string }[]): boolean {
  return roles.some((r) => r.role === 'administrator');
}
