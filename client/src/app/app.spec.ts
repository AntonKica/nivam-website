import { describe, it, expect } from 'vitest';
import '@angular/compiler'; // JIT compiler for partially-compiled Angular libs under vitest
import { App } from './app';
import { CLIENT_BUILD } from './core/version';
// @ts-expect-error vite raw import (plain vitest has no Angular resource plugin, so
// templateUrl cannot be resolved in TestBed — assert against the real template source)
import template from './app.html?raw';

describe('App build footer', () => {
  it('exposes the generated CLIENT_BUILD with a well-formed id', () => {
    const app = new App() as unknown as { build: typeof CLIENT_BUILD };
    expect(app.build).toBe(CLIENT_BUILD);
    expect(CLIENT_BUILD.id).toBe(`${CLIENT_BUILD.git}-${CLIENT_BUILD.built}`);
    expect(CLIENT_BUILD.built).toMatch(/^\d{12}$/); // YYYYMMDDHHMM UTC
  });

  it('footer template renders version and build id', () => {
    expect(template).toContain('v{{ build.version }}');
    expect(template).toContain('{{ build.id }}');
  });
});
