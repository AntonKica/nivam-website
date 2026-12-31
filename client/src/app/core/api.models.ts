// Wire types for the /api contract (routes: api/src/app.rs::build_app).
//
// Generated from the committed OpenAPI snapshot ../api/openapi.json by
// @hey-api/openapi-ts (config: client/openapi-ts.config.ts, docs/011-openapi-codegen):
// src/app/core/api.gen/ is GENERATED — do not edit; rerun `npm run gen:api` after
// refreshing the snapshot (UPDATE_OPENAPI=1 cargo test openapi_snapshot, or
// make api-contract). This module is the thin alias/adaptor layer over the
// generated types: identical names are re-exported, renamed ones are aliased
// below, and shapes without an OpenAPI schema stay hand-written (enum lookup
// rows, multipart metadata, UserAction). Shapes shared with the pure logic
// keep extending the interfaces from ./pure, so API responses stay assignable
// to pure.ts inputs.
//
// Date formats differ per endpoint: round-info/terminovnik cells carry
// "D.M.YYYY" strings (api/src/util.rs::fmt_date), timeline carries ISO
// "YYYY-MM-DD", and updated_on carries a formatted timestamp (fmt_ts) — see
// the JSDoc on the generated types.
import type { CategoryDoc, Pos } from './pure';
import type {
  CategoryRow,
  Cell,
  PosGroup,
  Role,
  RoleAssignmentResponse,
  RoundInfoResponse,
  RoundInfoRow,
} from './api.gen/index';

export type {
  ActivateRequest,
  ActivationInfo,
  ActivationTokenResponse,
  ChangePasswordRequest,
  CreateUserRequest,
  CreatedUserResponse,
  DocumentDelete,
  DocumentRow,
  HealthResponse,
  LeaderEntryRequest,
  LeaderEntryResponse,
  LoginRequest,
  LoginResponse,
  MeResponse,
  PodkladyResponse,
  RoleAssignment,
  RoleMappingEntryRequest,
  RoleMappingEntryResponse,
  RoleMappingRequest,
  RoleMappingResponse,
  RoundInfoUpdate,
  RowError,
  SubmitResponse,
  TerminovnikResponse,
  TimelineEntry,
  UpdateMeRequest,
  UserRef,
  UserRow,
  UserState,
  UserType,
} from './api.gen/index';
export type { ContactInfo } from './pure';

/** Hardcoded role enum (ADR-004), serde snake_case on the wire. */
export type RoleCode = Role;
/** Role assignment row inside UserRow/CreatedUserResponse. */
export type RoleAssignmentRow = RoleAssignmentResponse;
/** One submission-info row (GET/POST round-info). */
export type RoundInfo = RoundInfoResponse;
/** Round-info list row (GET /api/round-info/{pos}). */
export type RoundInfoListRow = RoundInfoRow;
/** One round cell of the terminovnik grid. */
export type TerminovnikCell = Cell;
/** One category row of the terminovnik grid. */
export type TerminovnikCategoryRow = CategoryRow;
/** One pos group of the terminovnik grid. */
export type TerminovnikPosGroup = PosGroup;

// --- shapes without an OpenAPI schema (hand-written) ---

/** Admin state actions on /api/users/{id}/... (docs/007-user-mgmt). */
export type UserAction = 'activation-token' | 'disable' | 'reactivate' | 'reset' | 'remove';

/** Row of the `pos` lookup table (/api/enum/pos); enum_lookup is untyped in the spec. */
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

/** One element of the `metadata` JSON array in the multipart submit request. */
export interface SubmitMeta {
  file_index: number;
  document_part: string | null;
  document_type: string;
  document_ext: string;
  is_hungarian: boolean;
}
