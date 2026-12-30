// Tests for activate-view.ts (docs/007-user-mgmt).
import { describe, it, expect } from 'vitest';
import { activationFormError } from './activate-view';

describe('activationFormError', () => {
  it('accepts a valid matching password pair', () => {
    expect(activationFormError('heslo-123', 'heslo-123')).toBeNull();
  });
  it('rejects a too-short password', () => {
    expect(activationFormError('short', 'short')).not.toBeNull();
  });
  it('rejects mismatching confirmation', () => {
    expect(activationFormError('heslo-123', 'heslo-124')).toBe('Heslá sa nezhodujú');
  });
});
