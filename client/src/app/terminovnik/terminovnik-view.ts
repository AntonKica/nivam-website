// Pure view-model logic for the terminovnik page, ported from the legacy
// 'terminovnik' Alpine component in legacy/src/main.js (round sorting, row
// flattening, cell labels). DOM-free — unit-tested in terminovnik-view.spec.ts.
import type { EnumCode, Pos } from '../core/pure';
import { statusText } from '../core/pure';
import type { TerminovnikCell, TerminovnikResponse } from '../core/api.models';

const ROUND_ORDER = ['dk', 'sk', 'ok', 'kk', 'ck'];

export interface RoundHead {
  code: string;
  label: string;
}

export interface PosTermRow {
  kind: 'pos';
  key: string;
  pos_code: string;
  title: string;
  cells: TerminovnikCell[]; // whole-round links; only round_code is rendered
}

export interface CatTermRow {
  kind: 'cat';
  key: string;
  pos_code: string;
  category_code: string;
  label: string;
  cells: TerminovnikCell[];
}

export type TermRow = PosTermRow | CatTermRow;

const emptyCell = (round_code: string): TerminovnikCell => ({
  round_code,
  text: '',
  href: '',
  received_on: null,
  distributed_on: null,
});

/** Sort rounds by ROUND_ORDER (unknown codes last, then by code); label = capitalized name. */
export function sortRounds(rounds: EnumCode[]): RoundHead[] {
  return [...rounds]
    .sort((a, b) => {
      const ai = ROUND_ORDER.indexOf(a.code);
      const bi = ROUND_ORDER.indexOf(b.code);
      return (ai < 0 ? 99 : ai) - (bi < 0 ? 99 : bi) || a.code.localeCompare(b.code);
    })
    .map((r) => {
      const name = r.name ?? '';
      return { code: r.code, label: name.charAt(0).toUpperCase() + name.slice(1) };
    });
}

/**
 * Flatten the API groups into single-root table rows: one 'pos' row per POS
 * (with whole-round links), then one 'cat' row per category with cells aligned to
 * the round heads (missing rounds get an empty cell).
 */
export function flattenTerminovnik(
  data: TerminovnikResponse,
  poses: Pos[],
  rounds: RoundHead[],
): TermRow[] {
  const posByCode = new Map(poses.map((p) => [p.code, p]));
  const rows: TermRow[] = [];
  for (const g of data.groups) {
    const pos = posByCode.get(g.pos_code) ?? { code: g.pos_code, name: g.pos_code };
    rows.push({
      kind: 'pos',
      key: 'pos|' + g.pos_code,
      pos_code: g.pos_code,
      title: `${pos.name} – ${pos.volume ?? ''}. ročník`,
      cells: rounds.map((r) => emptyCell(r.code)),
    });
    for (const c of g.categories) {
      const byRound = new Map(c.cells.map((cell) => [cell.round_code, cell]));
      const cells = rounds.map((r) => byRound.get(r.code) ?? emptyCell(r.code));
      const cc = c.category_code;
      rows.push({
        kind: 'cat',
        key: g.pos_code + '|' + cc,
        pos_code: g.pos_code,
        category_code: cc,
        label: cc.length > 1 ? `Kategórie ${cc}` : `Kategória ${cc}`,
        cells,
      });
    }
  }
  return rows;
}

export function cellLabel(c: TerminovnikCell): string {
  if (!c.text && !c.received_on && !c.distributed_on) return '';
  return `${c.text} ${statusText(c)}`;
}

export function cellTitle(c: TerminovnikCell): string {
  return `Prijaté: ${c.received_on || '-'}\nDistribuované: ${c.distributed_on || '-'}`;
}

/** "27" -> "2026/2027" — replaces the hardcoded year in legacy terminovnik.html. */
export function schoolYearLabel(yy: string): string {
  const y = Number(yy);
  const prev = String((y - 1 + 100) % 100).padStart(2, '0');
  return `20${prev}/20${yy.padStart(2, '0')}`;
}
