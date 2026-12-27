// Characterization tests for podklady-view.ts — ports of the legacy
// 'podklady' / 'podklady_round' Alpine components (legacy/src/main.js).
import { describe, it, expect } from 'vitest';
import type { PosRow, RoundInfoListRow, RoundRow } from '../core/api.models';
import { orDash, podkladyHeading, rowsForRound, termText } from './podklady-view';

const pos: PosRow = {
  code: 'mo',
  human_code: 'MO',
  name: 'Matematická olympiáda',
  abbrev: 'M',
  volume: 76,
  activity_code: null,
};
const round: RoundRow = { code: 'dk', human_code: 'DK', name: 'domáce kolo' };

describe('podkladyHeading', () => {
  it('composes name/volume and round name', () => {
    expect(podkladyHeading(pos, round, 'mo', 'dk')).toBe(
      'Matematická olympiáda – 76. ročník, domáce kolo',
    );
  });

  it('falls back to the raw codes when enum rows are missing', () => {
    expect(podkladyHeading(undefined, undefined, 'mo', 'dk')).toBe('mo, dk');
    expect(podkladyHeading(pos, undefined, 'mo', 'xx')).toBe(
      'Matematická olympiáda – 76. ročník, xx',
    );
  });
});

describe('rowsForRound', () => {
  const all: RoundInfoListRow[] = [
    {
      round_code: 'dk',
      category_code: 'A',
      starts_on: '1.1.2027',
      ends_on: null,
      received_on: null,
      distributed_on: null,
      updated_on: null,
    },
    {
      round_code: 'sk',
      category_code: 'A',
      starts_on: '2.2.2027',
      ends_on: null,
      received_on: null,
      distributed_on: null,
      updated_on: null,
    },
    {
      round_code: 'dk',
      category_code: 'B',
      starts_on: '1.1.2027',
      ends_on: '8.1.2027',
      received_on: '5.1.2027',
      distributed_on: null,
      updated_on: '6.1.2027 10:00',
    },
  ];

  it('keeps only rows of the given round, in order', () => {
    expect(rowsForRound(all, 'dk').map((r) => r.category_code)).toEqual(['A', 'B']);
    expect(rowsForRound(all, 'ck')).toEqual([]);
  });
});

describe('termText / orDash', () => {
  it('joins start and end with –, or start alone', () => {
    expect(termText({ starts_on: '1.1.2027', ends_on: '8.1.2027' })).toBe('1.1.2027 – 8.1.2027');
    expect(termText({ starts_on: '1.1.2027', ends_on: null })).toBe('1.1.2027');
  });

  it('orDash renders null/empty as -', () => {
    expect(orDash(null)).toBe('-');
    expect(orDash('')).toBe('-');
    expect(orDash('5.1.2027')).toBe('5.1.2027');
  });
});
