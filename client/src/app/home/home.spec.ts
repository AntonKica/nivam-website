// Source-level guards for the home page (docs/009): TestBed cannot resolve templateUrl
// under plain vitest (see app.spec.ts), so assert against the raw template source.
import { describe, it, expect } from 'vitest';
import '@angular/compiler';
// @ts-expect-error vite raw import
import template from './home.html?raw';

describe('home page template (docs/009)', () => {
  it('has the app heading with the dynamic school year', () => {
    expect(template).toContain(
      'Správa súťažných podkladov predmetových olympiád a súťaží v školskom roku',
    );
    expect(template).toContain('{{ schoolYear }}');
  });
  it('lists terminovnik, timeline and account under "Dostupné stránky"', () => {
    expect(template).toContain('Dostupné stránky');
    expect(template).toContain('routerLink="/terminovnik"');
    expect(template).toContain('routerLink="/timeline"');
    expect(template).toContain('routerLink="/account"');
  });
  it('shows the admin link only for admins (moved here from the auth bar)', () => {
    expect(template).toContain('@if (admin())');
    expect(template).toContain('routerLink="/admin/user-management"');
    expect(template).toContain('Správa používateľov');
  });
});
