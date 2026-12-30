// Wire types for the /api contract, mirroring the serde structs in api/src/*.rs
// (router: api/src/app.rs::build_app). Shapes shared with the pure logic extend
// the interfaces from ./pure, so API responses stay assignable to pure.ts inputs.
//
// Date formats differ per endpoint: round-info/terminovnik cells carry "D.M.YYYY"
// strings (api/src/util.rs::fmt_date), timeline carries ISO "YYYY-MM-DD", and
// updated_on carries a formatted timestamp (fmt_ts).
import type { CategoryDoc, ContactInfo, Pos, TimelineEntry as PureTimelineEntry } from './pure';

export type { ContactInfo } from './pure';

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
  id: number;
  username: string;
  /** Creation context of the user (`admin` / `competition_official`; migration 0005). */
  type: UserType;
  /** Role assignments of the logged-in user; the admin route guard checks `administrator`. */
  roles: RoleAssignment[];
  /** Contact data (pii_contact, migration 0006, docs/010); null when the user has none. */
  contact: ContactInfo | null;
}

/** Body of PUT /api/me (docs/010): new username + contact; `contact: null` deletes the row. */
export interface UpdateMeRequest {
  username: string;
  contact?: ContactInfo | null;
}

/** Hardcoded role enum (ADR-004), serde snake_case on the wire. */
export type RoleCode = 'administrator' | 'chairman' | 'author_leader';

/** Creation context of an app_user (migration 0005 `app_user.type`, api/src/auth.rs::UserType). */
export type UserType = 'admin' | 'competition_official';

export interface RoleAssignment {
  role: RoleCode;
  /** `''` = global scope (administrator). */
  pos_code: string;
  /** Led categories under this role (author_leader only; `[]` otherwise) — docs/009 auth bar. */
  categories: string[];
}

/** Body of POST /api/me/password (docs/009 (f)). 204 on success → all sessions invalidated. */
export interface ChangePasswordRequest {
  old_password: string;
  new_password: string;
  confirm_new_password: string;
}

/** User lifecycle state (migration 0005, api/src/auth.rs::UserState). */
export type UserState = 'initial' | 'pending_activation' | 'active' | 'disabled' | 'removed';

export interface RoleAssignmentRow {
  role: RoleCode;
  pos_code: string;
  categories: string[];
}

export interface UserRow {
  id: number;
  username: string;
  state: UserState;
  /** Creation context (wire field `type`); `admin` is seed-only, never via the API. */
  type: UserType;
  created_by: string | null;
  roles: RoleAssignmentRow[];
  /** Contact data (pii_contact, docs/010); read-only here — users edit it via PUT /api/me. */
  contact: ContactInfo | null;
}

/**
 * One item of the POST /api/users LIST body (docs/008, extended by docs/010 with the
 * optional `contact`): deny_unknown_fields server-side.
 */
export interface CreateUserRequest {
  username: string;
  /** Optional contact, written to pii_contact in the same tx. */
  contact?: ContactInfo | null;
}

/** 201 element of POST /api/users: the created user plus its fresh activation token. */
export interface CreatedUserResponse extends UserRow {
  activation_token: string;
}

/** One per-row error of a 422 `validation_failed` body (bulk endpoints, docs/008). */
export interface RowError {
  /** 1-based row number in the submitted list/file. */
  row: number;
  field: string;
  message: string;
}

/** One author-leader entry of a pos role mapping. */
export interface LeaderEntryRequest {
  user_id: number;
  categories: string[];
}

/** One pos entry of the whole-mapping PUT /api/role-mapping body (docs/008). */
export interface RoleMappingEntryRequest {
  pos_code: string;
  /** User id of the pos chairman, or null for none. */
  chairman: number | null;
  leaders: LeaderEntryRequest[];
}

/**
 * Body of PUT /api/role-mapping: the COMPLETE desired mapping of ALL poses
 * (RFC 9110 replace semantics on the collection — poses not listed are emptied).
 */
export interface RoleMappingRequest {
  poses: RoleMappingEntryRequest[];
}

export interface UserRef {
  id: number;
  username: string;
}
export interface LeaderEntryResponse extends LeaderEntryRequest {
  username: string;
}
export interface RoleMappingEntryResponse {
  pos_code: string;
  chairman: UserRef | null;
  leaders: LeaderEntryResponse[];
}
export interface RoleMappingResponse {
  poses: RoleMappingEntryResponse[];
}

/** Admin state actions on /api/users/{id}/... (docs/007-user-mgmt). */
export type UserAction = 'activation-token' | 'disable' | 'reactivate' | 'reset' | 'remove';

export interface ActivationTokenResponse {
  activation_token: string;
}
export interface ActivationInfo {
  username: string;
}
export interface ActivateRequest {
  password: string;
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
