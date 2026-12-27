// Characterization tests for documents-view.ts — ports of the legacy
// 'documents' / 'documents_round' Alpine behavior (legacy/src/main.js).
import { describe, it, expect } from 'vitest';
import { buildFilenameRx, type CategoryDoc, type Pos } from '../core/pure';
import {
  ctxInfoText,
  entryGroups,
  stageFiles,
  toSubmitEntries,
  withoutSubmitted,
  type StagedEntry,
} from './documents-view';

const POSES: Pos[] = [{ code: 'mo', abbrev: 'M', volume: 76 }];
const ROUNDS = [{ code: 'dk' }];
const PARTS = [{ code: 'pr', name: 'príloha' }];
const TYPES = [{ code: 'ul', name: 'úlohy' }];
const CATS: CategoryDoc[] = [{ pos_code: 'mo', category_code: 'A', category_code_document: 'A' }];
const rx = buildFilenameRx(POSES, ROUNDS, PARTS, TYPES, CATS);

const file = (name: string, lastModified = 1) => new File(['x'], name, { lastModified });

describe('ctxInfoText', () => {
  it('includes the category only when given; falls back to the pos code without a pos row', () => {
    expect(ctxInfoText('mo', POSES[0], 'dk', '27', 'A')).toBe(
      'súťaž: mo, skratka: M, ročník: 76, kolo: dk, kategória: A, šk. rok: 2027',
    );
    expect(ctxInfoText('mo', { ...POSES[0], name: 'MO' }, 'dk', '27')).toBe(
      'súťaž: MO, skratka: M, ročník: 76, kolo: dk, šk. rok: 2027',
    );
    expect(ctxInfoText('xx', null, 'sk', '27')).toBe(
      'súťaž: xx, skratka: ?, ročník: ?, kolo: sk, šk. rok: 2027',
    );
  });
});

describe('stageFiles', () => {
  it('prefills attrs from a parseable filename', () => {
    const r = stageFiles([], [file('M76dkAprul27.pdf')], rx, CATS, false, 0);
    expect(r.uidSeq).toBe(1);
    expect(r.skipped).toEqual([]);
    const e = r.entries[0];
    expect(e.uid).toBe(1);
    expect(e.name).toBe('M76dkAprul27.pdf');
    expect(e.parsed).not.toBeNull();
    expect(e.attrs).toEqual({ part: 'pr', type: 'ul', is_hungarian: false, ext: 'pdf' });
  });

  it('maps the parsed category_code_document back to category_code on the round page', () => {
    const r = stageFiles([], [file('M76dkAul27.pdf')], rx, CATS, true, 0);
    expect(r.entries[0].attrs.category).toBe('A');
  });

  it('falls back to empty attrs + extOf for unparseable names', () => {
    const r = stageFiles([], [file('whatever.PDF')], rx, CATS, false, 0);
    expect(r.entries[0].parsed).toBeNull();
    expect(r.entries[0].attrs).toEqual({ part: '', type: '', is_hungarian: false, ext: 'pdf' });
  });

  it('skips files already staged (same name|size|mtime)', () => {
    const f = file('M76dkAul27.pdf', 42);
    const first = stageFiles([], [f], rx, CATS, false, 0);
    const second = stageFiles(
      first.entries,
      [f, file('other.pdf', 42)],
      rx,
      CATS,
      false,
      first.uidSeq,
    );
    expect(second.skipped).toEqual(['M76dkAul27.pdf']);
    expect(second.entries.map((e) => e.name)).toEqual(['M76dkAul27.pdf', 'other.pdf']);
    expect(second.uidSeq).toBe(2);
  });
});

describe('entryGroups / toSubmitEntries / withoutSubmitted', () => {
  const mk = (category: string | undefined, part: string): StagedEntry => ({
    uid: 1,
    idKey: 'k',
    file: file('f.pdf'),
    name: 'f.pdf',
    parsed: null,
    attrs: { category, part, type: 'ul', is_hungarian: false, ext: 'pdf' },
  });

  it('entryGroups groups by category in insertion order', () => {
    const g = entryGroups([mk('B', ''), mk('A', ''), mk('B', 'pr')]);
    expect([...g.keys()]).toEqual(['B', 'A']);
    expect(g.get('B')!.length).toBe(2);
  });

  it('toSubmitEntries maps staged entries to the wire shape', () => {
    expect(toSubmitEntries([mk(undefined, 'pr')])).toEqual([
      {
        file: expect.any(File),
        name: 'f.pdf',
        part: 'pr',
        type: 'ul',
        ext: 'pdf',
        is_hungarian: false,
      },
    ]);
  });

  it('withoutSubmitted keys include the category only when withCategory', () => {
    const rows = [
      {
        category_code: 'A',
        document_part: 'pr',
        document_type: 'ul',
        is_hungarian: false,
        document_ext: 'pdf',
      },
      {
        category_code: 'B',
        document_part: 'pr',
        document_type: 'ul',
        is_hungarian: false,
        document_ext: 'pdf',
      },
    ];
    // with category: only the A row matches rows[0]
    expect(withoutSubmitted(rows, rows[0], true)).toEqual([rows[1]]);
    // without category: both rows share part|type|hungarian|ext
    expect(withoutSubmitted(rows, rows[0], false)).toEqual([]);
  });
});
