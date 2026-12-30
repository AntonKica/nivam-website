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

/** One resolved pos-info bullet (docs/009): rendered as `<li><b>{key}</b>: {value}</li>`. */
export interface PosInfoItem {
  key: string;
  value: string;
}

/**
 * Resolved pos info for both podklady pages (docs/009), Slovak keys matching the original
 * "Kolo / Kategória / Termín" wording ("{volume}. ročník" heading, "školskom roku" home h1):
 * ročník, kolo, školský rok, kategória (+ termín on the category page). Unknown ročník
 * renders as '—'; a missing kategória/termín is omitted.
 */
export function posInfoItems(a: {
  volume: number | null;
  round: string;
  year: string;
  category: string | null;
  termin?: string | null;
}): PosInfoItem[] {
  const items: PosInfoItem[] = [
    { key: 'ročník', value: a.volume == null ? '—' : `${a.volume}.` },
    { key: 'kolo', value: a.round },
    { key: 'školský rok', value: a.year },
  ];
  if (a.category) items.push({ key: 'kategória', value: a.category });
  if (a.termin) items.push({ key: 'termín', value: a.termin });
  return items;
}
