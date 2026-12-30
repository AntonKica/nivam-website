// Pure view-model for the admin user-management pages (docs/007-user-mgmt,
// docs/008-csv-import). Guarded by user-management-view.spec.ts.
import type {
  CreateUserRequest,
  LeaderEntryRequest,
  PosCategoryRow,
  RoleAssignmentRow,
  RoleCode,
  RoleMappingEntryRequest,
  RoleMappingRequest,
  UserAction,
  UserRow,
  UserState,
  UserType,
} from '../../core/api.models';
import {
  CONTACT_FIELDS,
  contactIsEmpty,
  parseCsv,
  stringsToContact,
  validateContact,
  validateUsername,
  type CsvRowError,
} from '../../core/pure';

/** Actions offered per user state (mirrors the API transition rules, api/src/users.rs). */
export function userActions(state: UserState): UserAction[] {
  switch (state) {
    case 'initial':
      return ['activation-token'];
    case 'pending_activation':
      return ['activation-token', 'disable'];
    case 'active':
      return ['disable'];
    case 'disabled':
      return ['reactivate', 'reset', 'remove', 'activation-token'];
    case 'removed':
      return [];
  }
}

export function actionLabel(action: UserAction): string {
  switch (action) {
    case 'activation-token':
      return 'Nový aktivačný token';
    case 'disable':
      return 'Zablokovať';
    case 'reactivate':
      return 'Odblokovať';
    case 'reset':
      return 'Resetovať (odobrať roly)';
    case 'remove':
      return 'Odstrániť';
  }
}

export function stateLabel(state: UserState): string {
  switch (state) {
    case 'initial':
      return 'nový';
    case 'pending_activation':
      return 'čaká na aktiváciu';
    case 'active':
      return 'aktívny';
    case 'disabled':
      return 'zablokovaný';
    case 'removed':
      return 'odstránený';
  }
}

/** Creation context of a user (app_user.type, migration 0005). */
export function typeLabel(type: UserType): string {
  switch (type) {
    case 'admin':
      return 'administrátor';
    case 'competition_official':
      return 'odborný garant';
  }
}

export function roleLabel(role: RoleCode): string {
  switch (role) {
    case 'administrator':
      return 'administrátor';
    case 'chairman':
      return 'predseda';
    case 'author_leader':
      return 'vedúci autorského kolektívu';
  }
}

/** One-line summary of a user's role assignments, e.g. "predseda MO, vedúci autorského kolektívu MO A,B". */
export function roleSummary(roles: RoleAssignmentRow[]): string {
  if (roles.length === 0) return '—';
  return roles
    .map((r) => {
      const base = r.pos_code ? `${roleLabel(r.role)} ${r.pos_code}` : roleLabel(r.role);
      return r.categories.length > 0 ? `${base} ${r.categories.join(',')}` : base;
    })
    .join('; ');
}

// --- whole role mapping (PUT /api/role-mapping; replace semantics on the collection) ---

/** Id of the pos chairman among `users`, or null. */
export function chairmanIdOf(users: UserRow[], posCode: string): number | null {
  const c = users.find((u) => u.roles.some((r) => r.role === 'chairman' && r.pos_code === posCode));
  return c?.id ?? null;
}

/** Categories `userId` leads in `posCode` (empty when not an author_leader there). */
export function leaderCategoriesOf(users: UserRow[], posCode: string, userId: number): string[] {
  const u = users.find((x) => x.id === userId);
  const r = u?.roles.find((x) => x.role === 'author_leader' && x.pos_code === posCode);
  return r?.categories ?? [];
}

export function leadsCategory(
  users: UserRow[],
  posCode: string,
  userId: number,
  category: string,
): boolean {
  return leaderCategoriesOf(users, posCode, userId).includes(category);
}

/** Users that may hold pos-scoped roles (`app_user.type == 'competition_official'`; admins get 403). */
export function assignableUsers(users: UserRow[]): UserRow[] {
  return users.filter((u) => u.type === 'competition_official');
}

export function usernameOf(users: UserRow[], userId: number): string {
  return users.find((u) => u.id === userId)?.username ?? `#${userId}`;
}

/** Categories available for a pos (from /api/enum/pos-category), sorted. */
export function categoriesOfPos(all: PosCategoryRow[], posCode: string): string[] {
  return all
    .filter((c) => c.pos_code === posCode)
    .map((c) => c.category_code)
    .sort();
}

/** One pos entry of a whole-mapping payload, derived from `users`' pos-scoped roles. */
export function entryFromUsers(users: UserRow[], posCode: string): RoleMappingEntryRequest {
  const leaders: LeaderEntryRequest[] = [];
  for (const u of users) {
    const r = u.roles.find((x) => x.role === 'author_leader' && x.pos_code === posCode);
    if (r) leaders.push({ user_id: u.id, categories: [...r.categories] });
  }
  return { pos_code: posCode, chairman: chairmanIdOf(users, posCode), leaders };
}

/**
 * Whole-mapping replace payload for ALL poses: one entry per pos, derived from the current
 * `users`. Poses not listed here are emptied server-side (docs/008).
 */
export function roleMappingFromUsers(
  users: UserRow[],
  poses: { code: string }[],
): RoleMappingRequest {
  return { poses: poses.map((p) => entryFromUsers(users, p.code)) };
}

// --- draft helpers: immutable updates of a RoleMappingRequest, addressed by pos_code ---

/** The draft's entry for `posCode` (empty entry when the pos is not listed). */
export function entryOf(draft: RoleMappingRequest, posCode: string): RoleMappingEntryRequest {
  return (
    draft.poses.find((p) => p.pos_code === posCode) ?? {
      pos_code: posCode,
      chairman: null,
      leaders: [],
    }
  );
}

function withEntry(
  draft: RoleMappingRequest,
  posCode: string,
  entry: RoleMappingEntryRequest,
): RoleMappingRequest {
  return { poses: [...draft.poses.filter((p) => p.pos_code !== posCode), entry] };
}

/** Copy of `draft` with the pos chairman set to `userId` (null = none). */
export function withChairman(
  draft: RoleMappingRequest,
  posCode: string,
  userId: number | null,
): RoleMappingRequest {
  return withEntry(draft, posCode, { ...entryOf(draft, posCode), chairman: userId });
}

export function withoutChairman(draft: RoleMappingRequest, posCode: string): RoleMappingRequest {
  return withChairman(draft, posCode, null);
}

/** Whether `userId` leads `category` in `posCode` in a staged draft (edit mode). */
export function draftLeads(
  draft: RoleMappingRequest,
  posCode: string,
  userId: number,
  category: string,
): boolean {
  const cats = entryOf(draft, posCode).leaders.find((l) => l.user_id === userId)?.categories ?? [];
  return cats.includes(category);
}

/** Copy of `draft` with `category` added to `userId`'s leader entry in `posCode` (entry created if missing). */
export function withLeaderCategory(
  draft: RoleMappingRequest,
  posCode: string,
  userId: number,
  category: string,
): RoleMappingRequest {
  const entry = entryOf(draft, posCode);
  const leaders = entry.leaders.map((l) => ({ ...l, categories: [...l.categories] }));
  const e = leaders.find((l) => l.user_id === userId);
  if (e) {
    if (!e.categories.includes(category)) e.categories.push(category);
  } else {
    leaders.push({ user_id: userId, categories: [category] });
  }
  return withEntry(draft, posCode, { ...entry, leaders });
}

/** Copy of `draft` with `category` removed from `userId` in `posCode`; drops the entry when it becomes empty. */
export function withoutLeaderCategory(
  draft: RoleMappingRequest,
  posCode: string,
  userId: number,
  category: string,
): RoleMappingRequest {
  const entry = entryOf(draft, posCode);
  const leaders = entry.leaders
    .map((l) => ({ ...l, categories: l.categories.filter((c) => c !== category) }))
    .filter((l) => l.categories.length > 0);
  return withEntry(draft, posCode, { ...entry, leaders });
}

/** Copy of `draft` with leader row `index` in `posCode` swapped to `userId`. */
export function withLeaderUser(
  draft: RoleMappingRequest,
  posCode: string,
  index: number,
  userId: number,
): RoleMappingRequest {
  const entry = entryOf(draft, posCode);
  const leaders = entry.leaders.map((l, i) => (i === index ? { ...l, user_id: userId } : l));
  return withEntry(draft, posCode, { ...entry, leaders });
}

/** Copy of `draft` without leader row `index` in `posCode`. */
export function removeLeaderAt(
  draft: RoleMappingRequest,
  posCode: string,
  index: number,
): RoleMappingRequest {
  const entry = entryOf(draft, posCode);
  return withEntry(draft, posCode, {
    ...entry,
    leaders: entry.leaders.filter((_, i) => i !== index),
  });
}

/** Copy of `draft` with a new empty leader row for `userId` appended in `posCode`. */
export function appendLeader(
  draft: RoleMappingRequest,
  posCode: string,
  userId: number,
): RoleMappingRequest {
  const entry = entryOf(draft, posCode);
  return withEntry(draft, posCode, {
    ...entry,
    leaders: [...entry.leaders, { user_id: userId, categories: [] }],
  });
}

/** First assignable user not claimed by ANY pos of the draft (one pos per user, enforced server-side). */
export function nextAppendableUser(draft: RoleMappingRequest, users: UserRow[]): UserRow | null {
  const claimed = new Set<number>();
  for (const p of draft.poses) {
    if (p.chairman !== null) claimed.add(p.chairman);
    for (const l of p.leaders) claimed.add(l.user_id);
  }
  return assignableUsers(users).find((u) => !claimed.has(u.id)) ?? null;
}

// --- csv import (docs/008-csv-import): dialect comma / RFC 4180 / UTF-8 (BOM stripped) ---

export const USER_CSV_HEADER = ['username'];
/** Optional contact columns of the user csv (docs/010); an absent header column imports as empty. */
export const USER_CSV_CONTACT_COLUMNS = [...CONTACT_FIELDS];
export const ROLE_MAPPING_CSV_HEADER = ['username', 'pos_code', 'category_list', 'is_chairman'];
export const USER_CSV_TEMPLATE =
  'username,title_before,first_name,middle_name,last_name,title_after,email,phone\n' +
  'example_user,,,Example,,,User,,example@example.com,+421900000000\n';
export const ROLE_MAPPING_CSV_TEMPLATE =
  'username,pos_code,category_list,is_chairman\nexample_user,mo,"A B",false\nexample_chairman,mo,,true\n';

export interface UserCsvResult {
  users: CreateUserRequest[];
  fileError: string | null;
  errors: CsvRowError[];
}

/**
 * Parse the user csv (required header `username`, optional contact columns — docs/010):
 * per-row username validation, in-file duplicates and contact validation. `users` is
 * filled even when there are row errors — the whole file is rejected on any error.
 * Parsed rows carry a `contact` only when at least one contact field is non-empty.
 */
export function parseUserCsv(text: string): UserCsvResult {
  const parsed = parseCsv(text, USER_CSV_HEADER, USER_CSV_CONTACT_COLUMNS);
  const errors: CsvRowError[] = [...parsed.errors];
  const users: CreateUserRequest[] = [];
  const seen = new Map<string, number>();
  if (!parsed.fileError) {
    parsed.rows.forEach((r, idx) => {
      const row = idx + 2; // file line: header is row 1
      const username = r[0].trim();
      const invalid = validateUsername(username);
      if (invalid) {
        errors.push({ row, field: 'username', message: invalid });
        return;
      }
      const first = seen.get(username);
      if (first !== undefined) {
        errors.push({
          row,
          field: 'username',
          message: `duplicitné meno v súbore (prvý výskyt na riadku ${first})`,
        });
        return;
      }
      // docs/010: the optional contact columns follow `username` in the parsed row
      const contact = stringsToContact(
        Object.fromEntries(USER_CSV_CONTACT_COLUMNS.map((f, i) => [f, r[1 + i]])),
      );
      const cErr = validateContact(contact);
      if (cErr) {
        errors.push({ row, field: `contact.${cErr.field}`, message: cErr.message });
        return;
      }
      seen.set(username, row);
      users.push(contactIsEmpty(contact) ? { username } : { username, contact });
    });
  }
  return { users, fileError: parsed.fileError, errors };
}

/**
 * Form rows → POST /api/users body (docs/010): trimmed usernames; an all-empty contact is
 * sent as no `contact` field at all (the API would not create a pii_contact row anyway).
 */
export function rowsToCreateRequests(rows: CreateUserRequest[]): CreateUserRequest[] {
  return rows.map((r) => {
    const username = r.username.trim();
    const contact = r.contact ? stringsToContact(r.contact) : null;
    return contact && !contactIsEmpty(contact) ? { username, contact } : { username };
  });
}

/**
 * Validate the editable user-creation rows of the single form on /admin/user-management
 * (row = 1-based list index — the same numbering the server uses in 422 `errors`):
 * username rules + duplicates within the list + contact validation (docs/010).
 */
export function validateUserRows(rows: CreateUserRequest[]): CsvRowError[] {
  const errors: CsvRowError[] = [];
  const seen = new Map<string, number>();
  rows.forEach((item, idx) => {
    const row = idx + 1;
    const username = item.username.trim();
    const invalid = validateUsername(username);
    if (invalid) {
      errors.push({ row, field: 'username', message: invalid });
      return;
    }
    const first = seen.get(username);
    if (first !== undefined) {
      errors.push({
        row,
        field: 'username',
        message: `duplicitné meno v zozname (prvý výskyt na riadku ${first})`,
      });
      return;
    }
    seen.set(username, row);
    if (item.contact) {
      const cErr = validateContact(stringsToContact(item.contact));
      if (cErr) errors.push({ row, field: `contact.${cErr.field}`, message: cErr.message });
    }
  });
  return errors;
}

export interface RoleMappingCsvContext {
  /** Assignable users (`type == 'competition_official'`), looked up by username. */
  users: UserRow[];
  posCodes: string[];
  categoriesOfPos: (posCode: string) => string[];
}

export interface RoleMappingCsvResult {
  /** The parsed whole mapping, or null when the file or any row is invalid. */
  mapping: RoleMappingRequest | null;
  fileError: string | null;
  errors: CsvRowError[];
}

/**
 * Parse the role-mapping csv (required columns `username,pos_code,category_list,is_chairman`
 * — presence-only header check, any order, extra columns ignored).
 * Replace semantics: starts from an empty entry per known pos, so poses absent from the
 * file end up empty. Per-row validation: known username/pos/category, is_chairman in
 * {true,false}, at least one of is_chairman/category_list set — a row MAY set both (the user
 * becomes chairman AND author_leader of that pos; the server accepts that), no duplicate
 * categories, no duplicate (username,pos) rows, one chairman per pos, one pos per user.
 * Returns mapping=null when the file or any row is invalid (whole-file rejection).
 */
export function parseRoleMappingCsv(
  text: string,
  ctx: RoleMappingCsvContext,
): RoleMappingCsvResult {
  const parsed = parseCsv(text, ROLE_MAPPING_CSV_HEADER);
  if (parsed.fileError) {
    return { mapping: null, fileError: parsed.fileError, errors: parsed.errors };
  }
  const errors: CsvRowError[] = [...parsed.errors];
  const entries = new Map<string, RoleMappingEntryRequest>();
  for (const pos of ctx.posCodes) entries.set(pos, { pos_code: pos, chairman: null, leaders: [] });
  const byUsername = new Map(ctx.users.map((u) => [u.username, u]));
  const claimed = new Map<number, string>(); // user_id -> pos_code
  const seenPair = new Set<string>(); // `${username}|${pos_code}`

  parsed.rows.forEach((r, idx) => {
    const row = idx + 2; // file line: header is row 1
    const username = r[0].trim();
    const posCode = r[1].trim();
    const categoryList = r[2].trim();
    const chairmanRaw = r[3].trim().toLowerCase();

    const user = byUsername.get(username);
    if (!user) {
      errors.push({ row, field: 'username', message: `neznámy používateľ '${username}'` });
      return;
    }
    if (!entries.has(posCode)) {
      errors.push({ row, field: 'pos_code', message: `neznáma súťaž '${posCode}'` });
      return;
    }
    if (chairmanRaw !== '' && chairmanRaw !== 'true' && chairmanRaw !== 'false') {
      errors.push({
        row,
        field: 'is_chairman',
        message: `neplatná hodnota '${r[3].trim()}' (očakávané true/false)`,
      });
      return;
    }
    const isChairman = chairmanRaw === 'true';
    const categories = categoryList === '' ? [] : categoryList.split(' ').filter((c) => c !== '');
    if (!isChairman && categories.length === 0) {
      errors.push({
        row,
        field: 'category_list',
        message: 'prázdny riadok: zadajte kategórie alebo is_chairman=true',
      });
      return;
    }
    const posCats = ctx.categoriesOfPos(posCode);
    for (const c of categories) {
      if (!posCats.includes(c)) {
        errors.push({
          row,
          field: 'category_list',
          message: `kategória '${c}' neexistuje v súťaži ${posCode}`,
        });
      }
    }
    const dupCat = categories.find((c, i) => categories.indexOf(c) !== i);
    if (dupCat !== undefined) {
      errors.push({ row, field: 'category_list', message: `duplicitná kategória '${dupCat}'` });
    }
    const pairKey = `${username}|${posCode}`;
    if (seenPair.has(pairKey)) {
      errors.push({
        row,
        field: 'username',
        message: `duplicitný riadok pre '${username}' v ${posCode}`,
      });
      return;
    }
    const claimedPos = claimed.get(user.id);
    if (claimedPos !== undefined && claimedPos !== posCode) {
      errors.push({
        row,
        field: 'pos_code',
        message: `'${username}' je už priradený k súťaži ${claimedPos}`,
      });
      return;
    }
    const entry = entries.get(posCode);
    if (!entry) return; // unreachable: pos existence checked above
    if (isChairman) {
      if (entry.chairman !== null) {
        errors.push({ row, field: 'is_chairman', message: `súťaž ${posCode} už má predsedu` });
        return;
      }
      entry.chairman = user.id;
    }
    if (categories.length > 0) {
      // (username,pos) pairs are unique — duplicates were rejected above
      entry.leaders.push({ user_id: user.id, categories: [...categories] });
    }
    seenPair.add(pairKey);
    claimed.set(user.id, posCode);
  });

  if (errors.length > 0) return { mapping: null, fileError: null, errors };
  return { mapping: { poses: [...entries.values()] }, fileError: null, errors: [] };
}
