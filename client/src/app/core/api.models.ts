// Wire types for the /api contract, mirroring the serde structs in api/src/*.rs
// (router: api/src/app.rs::build_app). Shapes shared with the pure logic extend
// the interfaces from ./pure, so API responses stay assignable to pure.ts inputs.
//
// Date formats differ per endpoint: round-info/terminovnik cells carry "D.M.YYYY"
// strings (api/src/util.rs::fmt_date), timeline carries ISO "YYYY-MM-DD", and
// updated_on carries a formatted timestamp (fmt_ts).
import type { CategoryDoc, Pos, TimelineEntry as PureTimelineEntry } from './pure';

export interface HealthResponse {
  status: string;
}

// Field name `password_hash` is part of the API contract (it carries plaintext).
export interface LoginRequest {
  username: string;
  password_hash: string;
}
export interface LoginResponse {
  username: string;
}
export interface MeResponse {
  username: string;
}

/** Row of the `pos` lookup table (/api/enum/pos). */
export interface PosRow extends Pos {
  code: string;
  human_code: string;
  name: string;
  abbrev: string | null;
  volume: number;
  activity_code: number | null;
}

/** Row of the `round` lookup table (/api/enum/round). */
export interface RoundRow {
  code: string;
  human_code: string;
  name: string;
}

/** Row of competition_document_part / competition_document_type. */
export interface CodeNameRow {
  code: string;
  name: string;
}

/** Row of pos_category (/api/enum/pos-category). */
export type PosCategoryRow = CategoryDoc;

export interface TerminovnikCell {
  round_code: string;
  text: string;
  href: string;
  received_on: string | null;
  distributed_on: string | null;
}
export interface TerminovnikCategoryRow {
  category_code: string;
  cells: TerminovnikCell[];
}
export interface TerminovnikPosGroup {
  pos_code: string;
  categories: TerminovnikCategoryRow[];
}
export interface TerminovnikResponse {
  groups: TerminovnikPosGroup[];
}

export interface PodkladyResponse {
  title: string;
  round_label: string;
  category_code: string;
  termin: string;
}

export interface DocumentRow {
  pos_code: string;
  round_code: string;
  category_code: string;
  document_part: string;
  document_type: string;
  document_ext: string;
  is_hungarian: boolean;
  original_name: string;
  updated_on: string;
}

/** One element of the `metadata` JSON array in a submit request. */
export interface SubmitMeta {
  file_index: number;
  document_part: string | null;
  document_type: string;
  document_ext: string;
  is_hungarian: boolean;
}
export interface SubmitResponse {
  saved: string[];
}
export interface DocumentDelete {
  document_part: string;
  document_type: string;
  document_ext: string;
  is_hungarian: boolean;
}

export interface RoundInfo {
  pos_code: string;
  round_code: string;
  category_code: string;
  received_on: string;
  distributed_on: string | null;
  updated_on: string;
}
/** POST body of round-info update; dates are ISO "YYYY-MM-DD" (parsed as NaiveDate). */
export interface RoundInfoUpdate {
  received_on: string;
  distributed_on: string | null;
}
export interface RoundInfoListRow {
  round_code: string;
  category_code: string;
  starts_on: string;
  ends_on: string | null;
  received_on: string | null;
  distributed_on: string | null;
  updated_on: string | null;
}

/** /api/timeline row: the pure TimelineEntry plus human_code and round_label. */
export interface TimelineEntry extends PureTimelineEntry {
  human_code: string;
  round_label: string;
}
