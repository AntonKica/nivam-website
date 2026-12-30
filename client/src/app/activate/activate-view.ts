// Pure view-model for the activation page (docs/007-user-mgmt). Guarded by
// activate-view.spec.ts.
import { validatePassword } from '../core/pure';

/** Form validation for the activation page; null = ok. Advisory (API re-checks). */
export function activationFormError(password: string, confirm: string): string | null {
  const v = validatePassword(password);
  if (v) return v;
  if (password !== confirm) return 'Heslá sa nezhodujú';
  return null;
}
