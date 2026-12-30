// Tests for user-management-view.ts (docs/007-user-mgmt).
import { describe, it, expect } from 'vitest';
import type { PosRoleMappingRequest, UserRow } from '../../core/api.models';
import {
  appendLeader,
  assignableUsers,
  categoriesOfPos,
  chairmanIdOf,
  draftLeads,
  leaderCategoriesOf,
  leadsCategory,
  nextAppendableUser,
  posMappingFromUsers,
  removeLeaderAt,
  usernameOf,
  withLeaderUser,
  roleSummary,
  stateLabel,
  typeLabel,
  userActions,
  withChairman,
  withoutChairman,
  withLeaderCategory,
  withoutLeaderCategory,
} from './user-management-view';

const user = (over: Partial<UserRow>): UserRow => ({
  id: 1,
  username: 'u',
  state: 'active',
  type: 'competition_official',
  created_by: 'admin',
  roles: [],
  ...over,
});

describe('userActions', () => {
  it('mirrors the API transition rules per state', () => {
    expect(userActions('initial')).toEqual(['activation-token']);
    expect(userActions('pending_activation')).toEqual(['activation-token', 'disable']);
    expect(userActions('active')).toEqual(['disable']);
    expect(userActions('disabled')).toEqual(['reactivate', 'reset', 'remove', 'activation-token']);
    expect(userActions('removed')).toEqual([]);
  });
});

describe('stateLabel / typeLabel / roleSummary', () => {
  it('labels all states', () => {
    expect(stateLabel('active')).toBe('aktívny');
    expect(stateLabel('removed')).toBe('odstránený');
  });
  it('labels user types', () => {
    expect(typeLabel('admin')).toBe('administrátor');
    expect(typeLabel('competition_official')).toBe('odborný garant');
  });
  it('summarizes roles incl. categories', () => {
    expect(roleSummary([])).toBe('—');
    expect(
      roleSummary([
        { role: 'chairman', pos_code: 'mo', categories: [] },
        { role: 'author_leader', pos_code: 'mo', categories: ['A', 'B'] },
      ]),
    ).toBe('predseda mo; vedúci autorského kolektívu mo A,B');
    expect(roleSummary([{ role: 'administrator', pos_code: '', categories: [] }])).toBe(
      'administrátor',
    );
  });
});

describe('pos role mapping helpers', () => {
  const users = [
    user({
      id: 1,
      username: 'admin',
      roles: [{ role: 'administrator', pos_code: '', categories: [] }],
    }),
    user({
      id: 2,
      username: 'veduci',
      roles: [{ role: 'chairman', pos_code: 'mo', categories: [] }],
    }),
    user({
      id: 3,
      username: 'leader',
      roles: [
        { role: 'author_leader', pos_code: 'mo', categories: ['A'] },
        { role: 'author_leader', pos_code: 'fo', categories: ['X'] },
      ],
    }),
  ];

  it('chairmanIdOf / leaderCategoriesOf / leadsCategory read the pos-scoped roles', () => {
    expect(chairmanIdOf(users, 'mo')).toBe(2);
    expect(chairmanIdOf(users, 'fo')).toBeNull();
    expect(leaderCategoriesOf(users, 'mo', 3)).toEqual(['A']);
    expect(leaderCategoriesOf(users, 'fo', 3)).toEqual(['X']);
    expect(leaderCategoriesOf(users, 'mo', 2)).toEqual([]);
    expect(leadsCategory(users, 'mo', 3, 'A')).toBe(true);
    expect(leadsCategory(users, 'mo', 3, 'B')).toBe(false);
  });

  it('posMappingFromUsers builds the full replace payload for one pos only', () => {
    expect(posMappingFromUsers(users, 'mo')).toEqual({
      chairman: 2,
      leaders: [{ user_id: 3, categories: ['A'] }],
    });
    expect(posMappingFromUsers(users, 'fo')).toEqual({
      chairman: null,
      leaders: [{ user_id: 3, categories: ['X'] }],
    });
  });

  it('draftLeads reads the staged draft', () => {
    const req: PosRoleMappingRequest = {
      chairman: 2,
      leaders: [{ user_id: 3, categories: ['A'] }],
    };
    expect(draftLeads(req, 3, 'A')).toBe(true);
    expect(draftLeads(req, 3, 'B')).toBe(false);
    expect(draftLeads(req, 2, 'A')).toBe(false);
  });

  it('withChairman / withoutChairman swap only the chairman', () => {
    const base = posMappingFromUsers(users, 'mo');
    expect(withChairman(base, 3)).toEqual({ chairman: 3, leaders: base.leaders });
    expect(withoutChairman(base)).toEqual({ chairman: null, leaders: base.leaders });
  });

  it('withLeaderCategory adds a category, creating the entry when missing', () => {
    const base: PosRoleMappingRequest = {
      chairman: null,
      leaders: [{ user_id: 3, categories: ['A'] }],
    };
    expect(withLeaderCategory(base, 3, 'B').leaders).toEqual([
      { user_id: 3, categories: ['A', 'B'] },
    ]);
    expect(withLeaderCategory(base, 3, 'A').leaders).toEqual([{ user_id: 3, categories: ['A'] }]);
    expect(withLeaderCategory(base, 2, 'C').leaders).toEqual([
      { user_id: 3, categories: ['A'] },
      { user_id: 2, categories: ['C'] },
    ]);
  });

  it('assignableUsers / usernameOf', () => {
    const withAdmin = [...users, user({ id: 9, username: 'boss', type: 'admin' })];
    expect(assignableUsers(withAdmin).map((u) => u.id)).toEqual([1, 2, 3]);
    expect(usernameOf(users, 3)).toBe('leader');
    expect(usernameOf(users, 99)).toBe('#99');
  });

  it('withLeaderUser / removeLeaderAt / appendLeader edit rows by index', () => {
    const base: PosRoleMappingRequest = {
      chairman: 2,
      leaders: [
        { user_id: 3, categories: ['A'] },
        { user_id: 2, categories: ['B'] },
      ],
    };
    expect(withLeaderUser(base, 0, 9).leaders).toEqual([
      { user_id: 9, categories: ['A'] },
      { user_id: 2, categories: ['B'] },
    ]);
    expect(removeLeaderAt(base, 0).leaders).toEqual([{ user_id: 2, categories: ['B'] }]);
    expect(appendLeader(base, 9).leaders).toEqual([
      { user_id: 3, categories: ['A'] },
      { user_id: 2, categories: ['B'] },
      { user_id: 9, categories: [] },
    ]);
  });

  it('nextAppendableUser picks the first assignable user not already leading', () => {
    const withAdmin = [...users, user({ id: 9, username: 'boss', type: 'admin' })];
    const req: PosRoleMappingRequest = {
      chairman: null,
      leaders: [{ user_id: 1, categories: ['A'] }],
    };
    expect(nextAppendableUser(req, withAdmin)?.id).toBe(2); // 9 is admin-type, skipped
    const full: PosRoleMappingRequest = {
      chairman: null,
      leaders: [
        { user_id: 1, categories: ['A'] },
        { user_id: 2, categories: ['B'] },
        { user_id: 3, categories: ['C'] },
      ],
    };
    expect(nextAppendableUser(full, withAdmin)).toBeNull();
  });

  it('withoutLeaderCategory removes a category and drops empty entries', () => {
    const base: PosRoleMappingRequest = {
      chairman: null,
      leaders: [
        { user_id: 3, categories: ['A', 'B'] },
        { user_id: 2, categories: ['C'] },
      ],
    };
    expect(withoutLeaderCategory(base, 3, 'A').leaders).toEqual([
      { user_id: 3, categories: ['B'] },
      { user_id: 2, categories: ['C'] },
    ]);
    expect(withoutLeaderCategory(base, 2, 'C').leaders).toEqual([
      { user_id: 3, categories: ['A', 'B'] },
    ]);
  });
});

describe('categoriesOfPos', () => {
  it('filters and sorts categories of one pos', () => {
    const cats = [
      { pos_code: 'mo', category_code: 'B', category_code_document: 'B' },
      { pos_code: 'mo', category_code: 'A', category_code_document: 'A' },
      { pos_code: 'fo', category_code: 'Z', category_code_document: 'Z' },
    ];
    expect(categoriesOfPos(cats, 'mo')).toEqual(['A', 'B']);
    expect(categoriesOfPos(cats, 'xx')).toEqual([]);
  });
});
