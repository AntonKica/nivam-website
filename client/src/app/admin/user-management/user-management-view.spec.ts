// Tests for user-management-view.ts (docs/007-user-mgmt, docs/008-csv-import).
import { describe, it, expect } from 'vitest';
import type { RoleMappingRequest, UserRow } from '../../core/api.models';
import { emptyContact } from '../../core/pure';
import {
  ROLE_MAPPING_CSV_HEADER,
  USER_CSV_CONTACT_COLUMNS,
  USER_CSV_HEADER,
  USER_CSV_TEMPLATE,
  appendLeader,
  assignableUsers,
  categoriesOfPos,
  chairmanIdOf,
  draftLeads,
  entryFromUsers,
  entryOf,
  leaderCategoriesOf,
  leadsCategory,
  nextAppendableUser,
  parseRoleMappingCsv,
  parseUserCsv,
  removeLeaderAt,
  roleMappingFromUsers,
  roleSummary,
  rowsToCreateRequests,
  stateLabel,
  typeLabel,
  userActions,
  usernameOf,
  withChairman,
  withoutChairman,
  withLeaderCategory,
  withLeaderUser,
  withoutLeaderCategory,
  validateUserRows,
} from './user-management-view';

const user = (over: Partial<UserRow>): UserRow => ({
  id: 1,
  username: 'u',
  state: 'active',
  type: 'competition_official',
  created_by: 'admin',
  roles: [],
  contact: null,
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

describe('whole role mapping helpers (PUT /api/role-mapping)', () => {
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

  it('entryFromUsers / roleMappingFromUsers build the whole-mapping payload for ALL poses', () => {
    expect(entryFromUsers(users, 'mo')).toEqual({
      pos_code: 'mo',
      chairman: 2,
      leaders: [{ user_id: 3, categories: ['A'] }],
    });
    expect(roleMappingFromUsers(users, [{ code: 'mo' }, { code: 'fo' }])).toEqual({
      poses: [
        { pos_code: 'mo', chairman: 2, leaders: [{ user_id: 3, categories: ['A'] }] },
        { pos_code: 'fo', chairman: null, leaders: [{ user_id: 3, categories: ['X'] }] },
      ],
    });
  });

  it('entryOf returns an empty entry for a pos missing from the draft', () => {
    const draft: RoleMappingRequest = { poses: [] };
    expect(entryOf(draft, 'mo')).toEqual({ pos_code: 'mo', chairman: null, leaders: [] });
  });

  it('draftLeads reads the staged draft per pos', () => {
    const draft = roleMappingFromUsers(users, [{ code: 'mo' }, { code: 'fo' }]);
    expect(draftLeads(draft, 'mo', 3, 'A')).toBe(true);
    expect(draftLeads(draft, 'mo', 3, 'B')).toBe(false);
    expect(draftLeads(draft, 'fo', 3, 'X')).toBe(true);
    expect(draftLeads(draft, 'fo', 3, 'A')).toBe(false);
  });

  it('withChairman / withoutChairman swap only that pos chairman, other poses untouched', () => {
    const base = roleMappingFromUsers(users, [{ code: 'mo' }, { code: 'fo' }]);
    const changed = withChairman(base, 'mo', 3);
    expect(entryOf(changed, 'mo').chairman).toBe(3);
    expect(entryOf(changed, 'fo')).toEqual(entryOf(base, 'fo'));
    expect(entryOf(withoutChairman(base, 'mo'), 'mo').chairman).toBeNull();
  });

  it('withLeaderCategory adds a category per pos, creating the entry when missing', () => {
    const base: RoleMappingRequest = {
      poses: [{ pos_code: 'mo', chairman: null, leaders: [{ user_id: 3, categories: ['A'] }] }],
    };
    expect(entryOf(withLeaderCategory(base, 'mo', 3, 'B'), 'mo').leaders).toEqual([
      { user_id: 3, categories: ['A', 'B'] },
    ]);
    expect(entryOf(withLeaderCategory(base, 'mo', 3, 'A'), 'mo').leaders).toEqual([
      { user_id: 3, categories: ['A'] },
    ]);
    const otherPos = withLeaderCategory(base, 'fo', 2, 'X');
    expect(entryOf(otherPos, 'fo').leaders).toEqual([{ user_id: 2, categories: ['X'] }]);
    expect(entryOf(otherPos, 'mo').leaders).toEqual([{ user_id: 3, categories: ['A'] }]);
  });

  it('withoutLeaderCategory removes a category and drops empty entries', () => {
    const base: RoleMappingRequest = {
      poses: [
        {
          pos_code: 'mo',
          chairman: null,
          leaders: [
            { user_id: 3, categories: ['A', 'B'] },
            { user_id: 2, categories: ['C'] },
          ],
        },
      ],
    };
    expect(entryOf(withoutLeaderCategory(base, 'mo', 3, 'A'), 'mo').leaders).toEqual([
      { user_id: 3, categories: ['B'] },
      { user_id: 2, categories: ['C'] },
    ]);
    expect(entryOf(withoutLeaderCategory(base, 'mo', 2, 'C'), 'mo').leaders).toEqual([
      { user_id: 3, categories: ['A', 'B'] },
    ]);
  });

  it('withLeaderUser / removeLeaderAt / appendLeader edit rows by index within the pos', () => {
    const base: RoleMappingRequest = {
      poses: [
        {
          pos_code: 'mo',
          chairman: 2,
          leaders: [
            { user_id: 3, categories: ['A'] },
            { user_id: 2, categories: ['B'] },
          ],
        },
      ],
    };
    expect(entryOf(withLeaderUser(base, 'mo', 0, 9), 'mo').leaders).toEqual([
      { user_id: 9, categories: ['A'] },
      { user_id: 2, categories: ['B'] },
    ]);
    expect(entryOf(removeLeaderAt(base, 'mo', 0), 'mo').leaders).toEqual([
      { user_id: 2, categories: ['B'] },
    ]);
    expect(entryOf(appendLeader(base, 'mo', 9), 'mo').leaders).toEqual([
      { user_id: 3, categories: ['A'] },
      { user_id: 2, categories: ['B'] },
      { user_id: 9, categories: [] },
    ]);
  });

  it('assignableUsers / usernameOf', () => {
    const withAdmin = [...users, user({ id: 9, username: 'boss', type: 'admin' })];
    expect(assignableUsers(withAdmin).map((u) => u.id)).toEqual([1, 2, 3]);
    expect(usernameOf(users, 3)).toBe('leader');
    expect(usernameOf(users, 99)).toBe('#99');
  });

  it('nextAppendableUser picks the first assignable user not claimed by ANY pos', () => {
    const withAdmin = [...users, user({ id: 9, username: 'boss', type: 'admin' })];
    const draft: RoleMappingRequest = {
      poses: [{ pos_code: 'mo', chairman: 1, leaders: [] }],
    };
    // 1 is claimed as chairman, 9 is admin-type (skipped) → 2
    expect(nextAppendableUser(draft, withAdmin)?.id).toBe(2);
    const full: RoleMappingRequest = {
      poses: [
        { pos_code: 'mo', chairman: 1, leaders: [{ user_id: 2, categories: ['A'] }] },
        { pos_code: 'fo', chairman: null, leaders: [{ user_id: 3, categories: ['X'] }] },
      ],
    };
    expect(nextAppendableUser(full, withAdmin)).toBeNull();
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

describe('csv headers (docs/008, docs/010)', () => {
  it('match the documented templates', () => {
    expect(USER_CSV_HEADER).toEqual(['username']);
    expect(USER_CSV_CONTACT_COLUMNS).toEqual([
      'title_before',
      'first_name',
      'middle_name',
      'last_name',
      'title_after',
      'email',
      'phone',
    ]);
    expect(USER_CSV_TEMPLATE).toContain(
      'username,title_before,first_name,middle_name,last_name,title_after,email,phone',
    );
    expect(ROLE_MAPPING_CSV_HEADER).toEqual([
      'username',
      'pos_code',
      'category_list',
      'is_chairman',
    ]);
  });
});

describe('parseUserCsv', () => {
  it('parses a valid user csv', () => {
    const r = parseUserCsv('username\nalice\nbob\n');
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.users).toEqual([{ username: 'alice' }, { username: 'bob' }]);
  });
  it('rejects a header missing the required column as fileError', () => {
    const r = parseUserCsv('name\nalice\n');
    expect(r.fileError).toContain('Chýbajú povinné stĺpce: username');
    expect(r.users).toEqual([]);
  });
  it('accepts extra columns in any order (presence-only header check)', () => {
    const r = parseUserCsv('note,username,extra\nx,alice,1\ny,bob,2\n');
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.users).toEqual([{ username: 'alice' }, { username: 'bob' }]);
  });
  it('reports invalid usernames and in-file duplicates per row (file line numbers)', () => {
    const r = parseUserCsv('username\nalice\nBAD NAME\nalice\n');
    expect(r.fileError).toBeNull();
    expect(r.errors.map((e) => e.row)).toEqual([3, 4]);
    expect(r.errors[0].field).toBe('username');
    expect(r.errors[1].message).toContain('duplicitné');
    expect(r.users).toEqual([{ username: 'alice' }]);
  });
  it('ignores extra fields beyond the required column', () => {
    const r = parseUserCsv('username\nalice,extra\n');
    expect(r.errors).toEqual([]);
    expect(r.users).toEqual([{ username: 'alice' }]);
  });
  it('maps the optional contact columns (docs/010) in any header order', () => {
    const header = ['email', 'username', 'last_name', 'first_name'].join(',');
    const r = parseUserCsv(`${header}\nanna@example.com,anna,Kovac,Anna\n`);
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.users).toEqual([
      {
        username: 'anna',
        contact: {
          title_before: null,
          first_name: 'Anna',
          middle_name: null,
          last_name: 'Kovac',
          title_after: null,
          email: 'anna@example.com',
          phone: null,
        },
      },
    ]);
  });
  it('omits the contact when all contact columns are empty (docs/010)', () => {
    const r = parseUserCsv('username,first_name,email\nalice,,\n');
    expect(r.errors).toEqual([]);
    expect(r.users).toEqual([{ username: 'alice' }]);
  });
  it('reports an invalid contact field per row with field contact.* (docs/010)', () => {
    const r = parseUserCsv('username,email\nalice,zle\n');
    expect(r.users).toEqual([]);
    expect(r.errors).toEqual([{ row: 2, field: 'contact.email', message: 'Neplatný e-mail.' }]);
  });
});

describe('parseRoleMappingCsv', () => {
  const ctx = {
    users: [
      user({ id: 2, username: 'veduci' }),
      user({ id: 3, username: 'leader' }),
      user({ id: 4, username: 'novy' }),
    ],
    posCodes: ['mo', 'fo'],
    categoriesOfPos: (pos: string) => (pos === 'mo' ? ['A', 'B'] : ['X']),
  };
  const header = ROLE_MAPPING_CSV_HEADER.join(',');

  it('parses a valid file into a whole mapping (is_chairman is case-insensitive)', () => {
    const text = `${header}\nveduci,mo,,TRUE\nleader,mo,"A B",false\nnovy,fo,X,false\n`;
    const r = parseRoleMappingCsv(text, ctx);
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.mapping).toEqual({
      poses: [
        { pos_code: 'mo', chairman: 2, leaders: [{ user_id: 3, categories: ['A', 'B'] }] },
        { pos_code: 'fo', chairman: null, leaders: [{ user_id: 4, categories: ['X'] }] },
      ],
    });
  });

  it('empties poses that have no rows in the file (replace semantics)', () => {
    const r = parseRoleMappingCsv(`${header}\nveduci,mo,,true\n`, ctx);
    expect(r.errors).toEqual([]);
    expect(r.mapping).toEqual({
      poses: [
        { pos_code: 'mo', chairman: 2, leaders: [] },
        { pos_code: 'fo', chairman: null, leaders: [] },
      ],
    });
  });

  it('rejects the whole file (mapping=null) with per-row errors', () => {
    const text = [
      header,
      'ghost,mo,A,false', // unknown username
      'veduci,xx,,true', // unknown pos
      'veduci,mo,A,yes', // bad is_chairman value
      'leader,mo,"A A",false', // duplicate category in row
      'novy,fo,,false', // neither chairman nor categories
      'novy,fo,ZZ,false', // unknown category
    ].join('\n');
    const r = parseRoleMappingCsv(text, ctx);
    expect(r.fileError).toBeNull();
    expect(r.mapping).toBeNull();
    expect(r.errors.map((e) => e.row)).toEqual([2, 3, 4, 5, 6, 7]);
  });

  it('accepts a row with both is_chairman=true and category_list (chairman + leader in one pos)', () => {
    const text = [header, 'veduci,mo,"A B",true', 'novy,fo,X,false'].join('\n');
    const r = parseRoleMappingCsv(text, ctx);
    expect(r.fileError).toBeNull();
    expect(r.errors).toEqual([]);
    expect(r.mapping).toEqual({
      poses: [
        { pos_code: 'mo', chairman: 2, leaders: [{ user_id: 2, categories: ['A', 'B'] }] },
        { pos_code: 'fo', chairman: null, leaders: [{ user_id: 4, categories: ['X'] }] },
      ],
    });
  });

  it('rejects a second chairman for a pos and a user already claimed by another pos', () => {
    const text = [header, 'veduci,mo,,true', 'novy,mo,,true', 'veduci,fo,X,false'].join('\n');
    const r = parseRoleMappingCsv(text, ctx);
    expect(r.mapping).toBeNull();
    expect(r.errors.map((e) => [e.row, e.field])).toEqual([
      [3, 'is_chairman'],
      [4, 'pos_code'],
    ]);
  });

  it('rejects duplicate (username,pos) rows', () => {
    const text = [header, 'leader,mo,A,false', 'leader,mo,B,false'].join('\n');
    const r = parseRoleMappingCsv(text, ctx);
    expect(r.mapping).toBeNull();
    expect(r.errors).toHaveLength(1);
    expect(r.errors[0].row).toBe(3);
  });

  it('reports rows too short for the required columns', () => {
    const r = parseRoleMappingCsv(`${header}\nleader,mo,A\n`, ctx);
    expect(r.mapping).toBeNull();
    expect(r.errors).toEqual([
      { row: 2, field: '', message: expect.stringContaining('málo stĺpcov') },
    ]);
  });

  it('rejects a header missing required columns as fileError (extra columns are fine)', () => {
    const r = parseRoleMappingCsv('username,pos\nleader,mo\n', ctx);
    expect(r.fileError).toContain('Chýbajú povinné stĺpce');
    expect(r.mapping).toBeNull();
    const ok = parseRoleMappingCsv(
      'extra,username,pos_code,category_list,is_chairman\nx,veduci,mo,,true\n',
      ctx,
    );
    expect(ok.fileError).toBeNull();
    expect(ok.errors).toEqual([]);
  });
});

describe('validateUserRows (single create form, row = 1-based list index)', () => {
  it('accepts valid distinct usernames', () => {
    expect(validateUserRows([{ username: 'alice' }, { username: 'bob_1' }])).toEqual([]);
  });
  it('trims whitespace before validating', () => {
    expect(validateUserRows([{ username: '  alice  ' }])).toEqual([]);
  });
  it('reports invalid usernames and duplicates with 1-based rows', () => {
    const errs = validateUserRows([
      { username: 'alice' },
      { username: 'BAD' },
      { username: 'alice' },
    ]);
    expect(errs.map((e) => e.row)).toEqual([2, 3]);
    expect(errs[0].field).toBe('username');
    expect(errs[1].message).toContain('duplicitné');
    expect(errs[1].message).toContain('riadku 1');
  });
  it('validates the optional contact of a row (docs/010)', () => {
    const errs = validateUserRows([
      { username: 'alice', contact: { ...emptyContact(), email: 'zle' } },
    ]);
    expect(errs).toEqual([{ row: 1, field: 'contact.email', message: 'Neplatný e-mail.' }]);
  });
});

describe('rowsToCreateRequests (docs/010)', () => {
  it('trims usernames and drops an all-empty contact', () => {
    expect(
      rowsToCreateRequests([
        { username: '  alice  ', contact: { ...emptyContact(), first_name: '  ' } },
        { username: 'bob', contact: { ...emptyContact(), email: 'bob@example.com' } },
        { username: 'clovek' },
      ]),
    ).toEqual([
      { username: 'alice' },
      { username: 'bob', contact: { ...emptyContact(), email: 'bob@example.com' } },
      { username: 'clovek' },
    ]);
  });
});
