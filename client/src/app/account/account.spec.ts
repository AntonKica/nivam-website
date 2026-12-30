// Source-level guards for the /account page (docs/009, docs/010): TestBed cannot resolve
// templateUrl under plain vitest (see app.spec.ts), so assert against the raw sources.
import { describe, it, expect } from 'vitest';
import '@angular/compiler';
// @ts-expect-error vite raw import
import template from './account.html?raw';
// @ts-expect-error vite raw import
import source from './account.ts?raw';

describe('account profile form readonly-until-edit (docs/010)', () => {
  it('profile inputs are readonly outside edit mode', () => {
    expect(template).toContain('[readonly]="!editing()"');
  });
  it('shows "Upraviť" when not editing, "Uložiť zmeny" + "Zrušiť" when editing', () => {
    expect(template).toContain('@if (!editing())');
    expect(template).toContain('(click)="startEdit()"');
    expect(template).toContain('>Upraviť</button>');
    expect(template).toContain('(click)="cancelEdit()"');
    expect(template).toContain('Uložiť zmeny');
    expect(template).toContain('Zrušiť');
  });
  it('the password form is a separate form and stays always editable', () => {
    expect(template).toContain('(ngSubmit)="submit()"');
    expect(template).not.toContain('type="password" [readonly]');
  });
});

describe('account profile edit-mode logic (docs/010)', () => {
  it('tracks edit mode in an "editing" signal, off by default', () => {
    expect(source).toContain('editing = signal(false)');
  });
  it('saveProfile refuses to save outside edit mode and leaves edit mode on success', () => {
    expect(source).toContain('if (!this.editing()) return;');
    expect(source).toContain('this.editing.set(false);');
  });
  it('cancelEdit resets the form from /api/me and leaves edit mode', () => {
    expect(source).toContain('contactToStrings(m.contact)');
  });
});
