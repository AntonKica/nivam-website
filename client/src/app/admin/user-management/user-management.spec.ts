// Source-level guard for the create-user template: TestBed cannot resolve templateUrl under
// plain vitest, so assert against the raw HTML (see app.spec.ts).
import { describe, it, expect } from 'vitest';
import '@angular/compiler';
// @ts-expect-error vite raw import
import template from './user-management.html?raw';

describe('user-management create-user rows', () => {
  it('aliases the outer row index before entering the nested contact-field loop', () => {
    expect(template).toContain('@for (r of rows; track $index; let i = $index)');
    expect(template).toContain('[(ngModel)]="r.username"');
    expect(template).toContain('name="row-{{ i }}"');
  });

  it('binds nested contact inputs through the outer row, not the inner $index', () => {
    expect(template).toContain('[(ngModel)]="r.contact![f]"');
    expect(template).toContain(`[name]="'row-' + i + '-' + f"`);
    expect(template).not.toContain('[(ngModel)]="rows[$index].contact![f]"');
    expect(template).not.toContain(`[name]="'row-' + $index + '-' + f"`);
  });
});
