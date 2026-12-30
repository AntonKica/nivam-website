// Source-level guards for the global auth bar (docs/009): TestBed cannot resolve
// templateUrl under plain vitest (see app.spec.ts), so assert against the raw sources.
import { describe, it, expect } from 'vitest';
import '@angular/compiler';
// @ts-expect-error vite raw import
import template from './auth-bar.html?raw';
// @ts-expect-error vite raw import
import source from './auth-bar.ts?raw';

describe('auth-bar template (docs/009)', () => {
  it('renders the logged-in format: user, konto/logout links, type and role labels', () => {
    expect(template).toContain('Prihlásený:');
    expect(template).toContain('{{ m.username }}');
    expect(template).toContain('routerLink="/account"');
    expect(template).toContain('routerLink="/logout"');
    expect(template).toContain('typeLabel(m.type)');
    expect(template).toContain('roleText(m.roles)');
  });
  it('renders the logged-out format with a login link', () => {
    expect(template).toContain('Neprihlásený');
    expect(template).toContain('routerLink="/login"');
  });
  it('always shows the NIVaM home link to / (docs/009 (b))', () => {
    expect(template).toContain('routerLink="/"');
    expect(template).toContain('>NIVaM</a>');
  });
  it('no longer carries the admin link (moved to the home page, docs/009)', () => {
    expect(template).not.toContain('/admin/user-management');
  });
});

describe('auth-bar session refresh (docs/009 bugfix, docs/010 MeStore)', () => {
  it('reloads /api/me on every navigation end via the shared MeStore (login/logout do not recreate the root bar)', () => {
    expect(source).toContain('NavigationEnd');
    expect(source).toContain('meStore.reload()');
    expect(source).toContain('MeStore');
  });
});
