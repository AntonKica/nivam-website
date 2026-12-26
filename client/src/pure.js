// Pure, DOM-free logic shared by the Alpine components in main.js.
// Extracted from main.js (only `this` replaced by explicit arguments) so it can
// be unit-tested with vitest (client/test/) and later ported into the Angular
// client against the same tests.
//
// Filename convention (mirrors api/src/util.rs::document_name):
//   {abbrev}{volume}{round}{category_code_document}[{part}]{type}{yy}[m].{ext}

const escRe = s => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const altOf = arr => arr.map(c => c.code).sort((a, b) => b.length - a.length).join('|');

export function buildFilenameRx(poses, roundCodes, partCodes, typeCodes, categoryDocs) {
  // longest codes first so a prefix code never shadows a longer one
  const catAlt = categoryDocs
    .map(c => c.category_code_document)
    .filter(Boolean)
    .sort((a, b) => b.length - a.length)
    .map(escRe)
    .join('|');
  // anchor the abbreviation to real pos abbreviations (longest first) so a
  // greedy letter run can't swallow a category/part letter, e.g. "CH..."
  const abbrevAlt = poses.map(p => p.abbrev).filter(Boolean)
    .sort((a, b) => b.length - a.length)
    .map(escRe)
    .join('|');
  return new RegExp(
    '^(?<abbrev>' + abbrevAlt + ')(?<volume>\\d+)(?<round>' + altOf(roundCodes) + ')' +
    '(?<category_code_document>' + catAlt + ')?(?:(?<part>' + altOf(partCodes) + '))?' +
    '(?<type>' + altOf(typeCodes) + ')(?<yy>\\d{2})(?<m>m)?' +
    '\\.(?<ext>[A-Za-z0-9]+)$'
  );
}

export function parseFilename(rx, name) {
  const m = rx ? rx.exec(name) : null;
  if (!m) return null;
  return {
    part: m.groups.part || '',
    type: m.groups.type,
    is_hungarian: !!m.groups.m,
    ext: m.groups.ext.toLowerCase(),
    category_code_document: m.groups.category_code_document || '',
    raw: m.groups,
  };
}

export function extOf(name) {
  const i = name.lastIndexOf('.');
  return i === -1 ? '' : name.slice(i + 1).toLowerCase();
}

// map the parsed category_code_document back to category_code
export function categoryOfParsed(categoryDocs, p) {
  if (!p) return '';
  const docCode = p.category_code_document || '';
  const c = categoryDocs.find(c => c.category_code_document === docCode);
  return c ? c.category_code : '';
}

export function docCodeOf(categoryDocs, categoryCode) {
  const c = categoryDocs.find(c => c.category_code === categoryCode);
  return c ? (c.category_code_document || '') : '';
}

export function entryKey(attrs, withCategory) {
  const f = [attrs.part, attrs.type, attrs.is_hungarian, attrs.ext];
  if (withCategory) f.unshift(attrs.category);
  return f.join('|');
}

export function submittedKey(s, withCategory) {
  const f = [s.document_part, s.document_type, s.is_hungarian, s.document_ext];
  if (withCategory) f.unshift(s.category_code);
  return f.join('|');
}

export function existingKeys(submitted, withCategory) {
  return new Set(submitted.map(s => submittedKey(s, withCategory)));
}

export function duplicateKeys(entries, withCategory) {
  const counts = new Map();
  for (const e of entries) {
    const k = entryKey(e.attrs, withCategory);
    counts.set(k, (counts.get(k) || 0) + 1);
  }
  return new Set([...counts].filter(([, n]) => n > 1).map(([k]) => k));
}

// ctx: { posInfo, round, yy, expectedDocCode(attrs, parsed) -> string }
// withCategory=false: 'documents' page (fixed category); true: 'documents_round'.
export function validateEntry(ctx, e, entries, submitted, withCategory) {
  const errors = [], warnings = [];
  if (withCategory && !e.attrs.category) errors.push('kategória je povinná');
  if (!e.parsed) {
    warnings.push('názov nezodpovedá očakávanému vzoru; vyplňte stĺpce ručne');
  } else {
    const p = ctx.posInfo || {};
    const mm = [];
    if (p.abbrev !== undefined && e.parsed.raw.abbrev !== p.abbrev) mm.push('skratka');
    if (p.volume !== undefined && e.parsed.raw.volume !== String(p.volume)) mm.push('ročník');
    if (e.parsed.raw.round !== ctx.round) mm.push('kolo');
    if (e.parsed.category_code_document !== ctx.expectedDocCode(e.attrs, e.parsed)) mm.push('kategória');
    if (e.parsed.raw.yy !== ctx.yy) mm.push('šk. rok');
    if (mm.length) warnings.push(withCategory
      ? 'názov nesúhlasí so zvolenými údajmi (' + mm.join(', ') + ')'
      : 'názov nesúhlasí s kontextom stránky (' + mm.join(', ') + ')');
  }
  const totalSize = entries.reduce((s, x) => s + x.file.size, 0);
  if (totalSize > 100 * 1024 * 1024) errors.push('celková veľkosť súborov presahuje 100 MB');
  if (!e.attrs.type) errors.push('typ materiálu je povinný');
  if (duplicateKeys(entries, withCategory).has(entryKey(e.attrs, withCategory)))
    errors.push(withCategory
      ? 'duplicita: rovnaká kombinácia kategória/časť/typ/maďarský/prípona je už v zozname'
      : 'duplicita: rovnaká kombinácia časť/typ/maďarský/prípona je už v zozname');
  if (existingKeys(submitted, withCategory).has(entryKey(e.attrs, withCategory)))
    errors.push('dokument už bol odovzdaný');
  return { errors, warnings };
}

// ctx: { posInfo, round, yy, categoryDocs, categoryDocCode }
export function nameFromAttrs(ctx, attrs, withCategory) {
  const p = ctx.posInfo || {};
  const docCode = withCategory ? docCodeOf(ctx.categoryDocs, attrs.category) : ctx.categoryDocCode;
  return (p.abbrev || '') + (p.volume !== undefined ? p.volume : '') +
    ctx.round + docCode +
    (attrs.part || '') + (attrs.type || '') + ctx.yy +
    (attrs.is_hungarian ? 'm' : '') + '.' + (attrs.ext || '');
}

// School year yy: Sep–Dec rolls over to next calendar year ("27" in 2026/27).
export function yyOf(d) {
  const n = d || new Date();
  const ending = n.getMonth() >= 8 ? n.getFullYear() + 1 : n.getFullYear();
  return String(ending % 100).padStart(2, '0');
}

// "5.3.2026" -> "2026-03-05" (for <input type="date">)
export function toIso(s) {
  if (!s) return '';
  const [d, m, y] = s.split('.');
  return `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
}

// "2026-03-05" -> "5.3.2026"
export function fmtD(iso) {
  const [y, m, d] = iso.split('-');
  return `${+d}.${+m}.${y}`;
}

// same rules as the server terminovnik cell_text: "do X", "do X/Y", "X–Y", "X"
export function dateText(e) {
  const start = fmtD(e.starts_on);
  const end = e.ends_on ? fmtD(e.ends_on) : '';
  if (e.is_do) return end ? `do ${start}/${end}` : `do ${start}`;
  return end ? `${start}–${end}` : start;
}

export function statusText(e) {
  return `[${e.received_on ? 'P' : '-'}${e.distributed_on ? 'D' : '-'}]`;
}

// Flat view list for the timeline: {type:'sec'} header item followed by its
// {type:'row'} items; one x-for over a single-root <tr> per item (x-for
// templates with multiple roots are ignored by Alpine).
// Buckets by starts_on: past (< today), d10 (today..+10d), d20 (+10..+20d), future.
export function bucketView(entries, now) {
  const DAY = 86400000;
  const today = now ? new Date(now.getTime()) : new Date();
  today.setHours(0, 0, 0, 0);
  const t = today.getTime();
  const parseIso = s => {
    const [y, m, d] = s.split('-').map(Number);
    return new Date(y, m - 1, d).getTime();
  };
  const buckets = { d10: [], d20: [], future: [], past: [] };
  for (const e of entries) {
    const s = parseIso(e.starts_on);
    if (s < t) buckets.past.push(e);
    else if (s <= t + 10 * DAY) buckets.d10.push(e);
    else if (s <= t + 20 * DAY) buckets.d20.push(e);
    else buckets.future.push(e);
  }
  // chronological order: past first, then upcoming windows
  const defs = [
    { key: 'past', label: 'Minulé', rows: buckets.past },
    { key: 'd10', label: 'Dnes – +10 dní', rows: buckets.d10 },
    { key: 'd20', label: '+10 – +20 dní', rows: buckets.d20 },
    { key: 'future', label: '+20 dní a viac', rows: buckets.future },
  ];
  const out = [];
  for (const sec of defs) {
    if (!sec.rows.length) continue;
    out.push({ type: 'sec', key: sec.key, sec });
    for (const e of sec.rows) {
      out.push({ type: 'row', key: e.pos_code + '|' + e.round_code + '|' + e.category_code, e });
    }
  }
  return out;
}

export function submittedGroups(submitted) {
  const m = new Map();
  for (const s of submitted) {
    if (!m.has(s.category_code)) m.set(s.category_code, []);
    m.get(s.category_code).push(s);
  }
  return [...m.entries()].map(([category, rows]) => ({ category, rows }));
}
