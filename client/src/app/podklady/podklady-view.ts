// Pure view-model helpers for the podklady pages, ported from the legacy
// 'podklady' and 'podklady_round' Alpine components in legacy/src/main.js.
// DOM-free — unit-tested in podklady-view.spec.ts.
import type { PosRow, RoundInfoListRow, RoundRow } from '../core/api.models';

/** "<pos name> – <volume>. ročník, <round name>" with code fallbacks. */
export function podkladyHeading(
  pos: PosRow | undefined,
  round: RoundRow | undefined,
  posCode: string,
  roundCode: string,
): string {
  return (
    (pos ? `${pos.name} – ${pos.volume}. ročník` : posCode) +
    (round ? `, ${round.name}` : `, ${roundCode}`)
  );
}

/** Rows of one round from the pos-wide round-info list. */
export function rowsForRound(all: RoundInfoListRow[], round: string): RoundInfoListRow[] {
  return all.filter((r) => r.round_code === round);
}

/** "starts_on – ends_on" (server dates are already "D.M.YYYY"). */
export function termText(r: { starts_on: string; ends_on: string | null }): string {
  return r.starts_on + (r.ends_on ? ' – ' + r.ends_on : '');
}

export function orDash(s: string | null): string {
  return s || '-';
}

// posInfoItems / PosInfoItem moved to core/pure.ts (docs/009: shared with the documents pages)
