// Characterization tests for terminovnik-view.ts — ports of the legacy
// 'terminovnik' Alpine component behavior (legacy/src/main.js).
import { describe, it, expect } from 'vitest';
import type { Pos } from '../core/pure';
import type { TerminovnikCell, TerminovnikResponse } from '../core/api.models';
import {
  cellLabel,
  cellTitle,
  flattenTerminovnik,
  schoolYearLabel,
  sortRounds,
  type TermRow,
} from './terminovnik-view';

const cell = (over: Partial<TerminovnikCell>): TerminovnikCell => ({
  round_code: 'dk',
  text: '',
  href: '',
  received_on: null,
  distributed_on: null,
  ...over,
});

describe('sortRounds', () => {
  it('orders by ROUND_ORDER, unknown codes last, label capitalized', () => {
    const heads = sortRounds([
      { code: 'ck', name: 'celoslovenské kolo' },
      { code: 'xx', name: 'iné' },
      { code: 'dk', name: 'domáce kolo' },
      { code: 'sk', name: 'školské kolo' },
    ]);
    expect(heads.map((h) => h.code)).toEqual(['dk', 'sk', 'ck', 'xx']);
    expect(heads[0].label).toBe('Domáce kolo');
  });
});

describe('flattenTerminovnik', () => {
  const poses: Pos[] = [{ code: 'mo', name: 'MO', abbrev: 'M', volume: 76 }];
  const data: TerminovnikResponse = {
    groups: [
      {
        pos_code: 'mo',
        categories: [
          {
            category_code: 'A',
            cells: [cell({ text: '1.1.2027', href: '/podklady/mo/dk/A', received_on: '5.1.2027' })],
          },
          { category_code: 'AB', cells: [] },
        ],
      },
    ],
  };
  const heads = sortRounds([
    { code: 'dk', name: 'domáce kolo' },
    { code: 'sk', name: 'školské kolo' },
  ]);
  const rows = flattenTerminovnik(data, poses, heads);

  it('emits a pos row with whole-round cells, then cat rows aligned to the round heads', () => {
    const pos = rows[0] as Extract<TermRow, { kind: 'pos' }>;
    expect(pos.kind).toBe('pos');
    expect(pos.pos_code).toBe('mo');
    expect(pos.title).toBe('MO – 76. ročník');
    expect(pos.cells.map((c) => c.round_code)).toEqual(['dk', 'sk']);
    expect(pos.cells[0].text).toBe('');

    const catA = rows[1] as Extract<TermRow, { kind: 'cat' }>;
    expect(catA.label).toBe('Kategória A');
    expect(catA.cells[0]).toMatchObject({
      round_code: 'dk',
      text: '1.1.2027',
      received_on: '5.1.2027',
    });
    // missing round gets an empty cell
    expect(catA.cells[1]).toEqual({
      round_code: 'sk',
      text: '',
      href: '',
      received_on: null,
      distributed_on: null,
    });

    const catAB = rows[2] as Extract<TermRow, { kind: 'cat' }>;
    expect(catAB.label).toBe('Kategórie AB');
  });

  it('falls back to the pos code when the pos enum row is missing', () => {
    const rows2 = flattenTerminovnik(data, [], heads);
    const pos = rows2[0] as Extract<TermRow, { kind: 'pos' }>;
    expect(pos.title).toBe('mo – . ročník');
  });
});

describe('cellLabel / cellTitle', () => {
  it('empty cell renders nothing', () => {
    expect(cellLabel(cell({}))).toBe('');
  });

  it('text with no submissions shows [--]', () => {
    expect(cellLabel(cell({ text: '1.1.2027' }))).toBe('1.1.2027 [--]');
  });

  it('received only shows [P-]', () => {
    expect(cellLabel(cell({ text: '1.1.2027', received_on: '5.1.2027' }))).toBe('1.1.2027 [P-]');
  });

  it('both shows [PD]; title lists both dates with dashes', () => {
    const c = cell({ text: 'x', received_on: '5.1.2027', distributed_on: '9.1.2027' });
    expect(cellLabel(c)).toBe('x [PD]');
    expect(cellTitle(c)).toBe('Prijaté: 5.1.2027\nDistribuované: 9.1.2027');
    expect(cellTitle(cell({}))).toBe('Prijaté: -\nDistribuované: -');
  });
});

describe('schoolYearLabel', () => {
  it('maps the school-year yy to the "YYYY/YYYY" label', () => {
    expect(schoolYearLabel('27')).toBe('2026/2027');
    expect(schoolYearLabel('05')).toBe('2004/2005');
  });
});
