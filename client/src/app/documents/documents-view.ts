// Pure view-model helpers for the documents pages, ported from the legacy
// 'documents' / 'documents_round' Alpine components in legacy/src/main.js.
// DOM-free (File/FormData are node globals) — unit-tested in documents-view.spec.ts.
import type { CategoryDoc, Entry, EntryAttrs, Pos, SubmittedRow } from '../core/pure';
import { categoryOfParsed, extOf, parseFilename, submittedKey } from '../core/pure';
import type { SubmitEntry } from '../core/api-wire';

/** A staged upload entry: pure Entry plus uid/idKey/name and the real File. */
export interface StagedEntry extends Entry {
  uid: number;
  idKey: string;
  file: File;
  name: string;
}

/** "súťaž: …, skratka: …, ročník: …, kolo: …[, kategória: …], šk. rok: 20YY" */
export function ctxInfoText(
  posCode: string,
  posInfo: Pos | null,
  round: string,
  yy: string,
  category?: string,
): string {
  const p = posInfo;
  let s =
    'súťaž: ' +
    (p?.name ?? posCode) +
    ', skratka: ' +
    (p?.abbrev ?? '?') +
    ', ročník: ' +
    (p?.volume ?? '?') +
    ', kolo: ' +
    round;
  if (category !== undefined) s += ', kategória: ' + category;
  return s + ', šk. rok: 20' + yy;
}

/**
 * Stage picked files: dedup by name|size|mtime, parse the filename to prefill
 * attrs (category mapped back from category_code_document when withCategory).
 * Returns the new entry list, skipped names and the advanced uid sequence.
 */
export function stageFiles(
  entries: StagedEntry[],
  files: ArrayLike<File>,
  rx: RegExp | null,
  categoryDocs: CategoryDoc[],
  withCategory: boolean,
  uidSeq: number,
): { entries: StagedEntry[]; skipped: string[]; uidSeq: number } {
  const out = [...entries];
  const skipped: string[] = [];
  let seq = uidSeq;
  for (const file of Array.from(files)) {
    const idKey = file.name + '|' + file.size + '|' + file.lastModified;
    if (out.some((e) => e.idKey === idKey)) {
      skipped.push(file.name);
      continue;
    }
    const parsed = parseFilename(rx, file.name);
    const attrs: EntryAttrs = {
      ...(withCategory ? { category: categoryOfParsed(categoryDocs, parsed) } : {}),
      part: parsed ? parsed.part : '',
      type: parsed ? parsed.type : '',
      is_hungarian: parsed ? parsed.is_hungarian : false,
      ext: parsed ? parsed.ext : extOf(file.name),
    };
    out.push({ uid: ++seq, idKey, file, name: file.name, parsed, attrs });
  }
  return { entries: out, skipped, uidSeq: seq };
}

/** Group staged entries by category (insertion order) for the round page's per-category POSTs. */
export function entryGroups(entries: Entry[]): Map<string | undefined, Entry[]> {
  const groups = new Map<string | undefined, Entry[]>();
  for (const e of entries) {
    const cat = e.attrs.category;
    if (!groups.has(cat)) groups.set(cat, []);
    groups.get(cat)!.push(e);
  }
  return groups;
}

/** Map staged entries to the wire SubmitEntry shape (order = file_index order). */
export function toSubmitEntries(entries: StagedEntry[]): SubmitEntry[] {
  return entries.map((e) => ({
    file: e.file,
    name: e.name,
    part: e.attrs.part,
    type: e.attrs.type,
    ext: e.attrs.ext,
    is_hungarian: e.attrs.is_hungarian,
  }));
}

/** Remove the row matching `target` (same key logic as the legacy deleteDoc filter). */
export function withoutSubmitted<T extends SubmittedRow>(
  submitted: T[],
  target: SubmittedRow,
  withCategory: boolean,
): T[] {
  const k = submittedKey(target, withCategory);
  return submitted.filter((s) => submittedKey(s, withCategory) !== k);
}
