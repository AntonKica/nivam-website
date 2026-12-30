// Pure view-model for the admin user-management pages (docs/007-user-mgmt).
// Guarded by user-management-view.spec.ts.
import type {
  LeaderEntryRequest,
  PosCategoryRow,
  PosRoleMappingRequest,
  RoleAssignmentRow,
  RoleCode,
  UserAction,
  UserRow,
  UserState,
  UserType,
} from '../../core/api.models';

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

// --- pos role mapping (PUT /api/pos/{pos}/role-mapping, replace semantics) ---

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

/** Whether `userId` leads `category` in a staged pos-mapping draft (edit mode). */
export function draftLeads(req: PosRoleMappingRequest, userId: number, category: string): boolean {
  return (req.leaders.find((l) => l.user_id === userId)?.categories ?? []).includes(category);
}

/**
 * Full replace payload for one pos, derived from the current `users` (their pos-scoped
 * roles only; other poses are not part of the payload and stay untouched server-side).
 */
export function posMappingFromUsers(users: UserRow[], posCode: string): PosRoleMappingRequest {
  const leaders: LeaderEntryRequest[] = [];
  for (const u of users) {
    const r = u.roles.find((x) => x.role === 'author_leader' && x.pos_code === posCode);
    if (r) leaders.push({ user_id: u.id, categories: [...r.categories] });
  }
  return { chairman: chairmanIdOf(users, posCode), leaders };
}

/** Copy of `req` with the pos chairman set to `userId` (null = none). */
export function withChairman(
  req: PosRoleMappingRequest,
  userId: number | null,
): PosRoleMappingRequest {
  return { ...req, chairman: userId };
}

export function withoutChairman(req: PosRoleMappingRequest): PosRoleMappingRequest {
  return withChairman(req, null);
}

/** Copy of `req` with `category` added to `userId`'s leader entry (entry created if missing). */
export function withLeaderCategory(
  req: PosRoleMappingRequest,
  userId: number,
  category: string,
): PosRoleMappingRequest {
  const leaders = req.leaders.map((l) => ({ ...l, categories: [...l.categories] }));
  const entry = leaders.find((l) => l.user_id === userId);
  if (entry) {
    if (!entry.categories.includes(category)) entry.categories.push(category);
  } else {
    leaders.push({ user_id: userId, categories: [category] });
  }
  return { ...req, leaders };
}

/** Copy of `req` with `category` removed from `userId`; drops the entry when it becomes empty. */
export function withoutLeaderCategory(
  req: PosRoleMappingRequest,
  userId: number,
  category: string,
): PosRoleMappingRequest {
  const leaders = req.leaders
    .map((l) => ({ ...l, categories: l.categories.filter((c) => c !== category) }))
    .filter((l) => l.categories.length > 0);
  return { ...req, leaders };
}

/** Users that may hold pos-scoped roles (`app_user.type == 'competition_official'`; admins get 403). */
export function assignableUsers(users: UserRow[]): UserRow[] {
  return users.filter((u) => u.type === 'competition_official');
}

export function usernameOf(users: UserRow[], userId: number): string {
  return users.find((u) => u.id === userId)?.username ?? `#${userId}`;
}

/** Copy of `req` with leader row `index`'s user swapped to `userId`. */
export function withLeaderUser(
  req: PosRoleMappingRequest,
  index: number,
  userId: number,
): PosRoleMappingRequest {
  const leaders = req.leaders.map((l, i) => (i === index ? { ...l, user_id: userId } : l));
  return { ...req, leaders };
}

/** Copy of `req` without leader row `index`. */
export function removeLeaderAt(req: PosRoleMappingRequest, index: number): PosRoleMappingRequest {
  return { ...req, leaders: req.leaders.filter((_, i) => i !== index) };
}

/** Copy of `req` with a new empty leader row for `userId` appended. */
export function appendLeader(req: PosRoleMappingRequest, userId: number): PosRoleMappingRequest {
  return { ...req, leaders: [...req.leaders, { user_id: userId, categories: [] }] };
}

/** First assignable user not already a leader in `req` (for the append-row default), if any. */
export function nextAppendableUser(req: PosRoleMappingRequest, users: UserRow[]): UserRow | null {
  const used = new Set(req.leaders.map((l) => l.user_id));
  return assignableUsers(users).find((u) => !used.has(u.id)) ?? null;
}

/** Categories available for a pos (from /api/enum/pos-category), sorted. */
export function categoriesOfPos(all: PosCategoryRow[], posCode: string): string[] {
  return all
    .filter((c) => c.pos_code === posCode)
    .map((c) => c.category_code)
    .sort();
}
