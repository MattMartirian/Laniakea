/**
 * Rough password strength for guidance only. The owner decided weak
 * passwords get a warning, never a block. Not a security measure by itself:
 * Argon2id on the service side is what makes guessing expensive.
 */
export type Strength = 'weak' | 'fair' | 'strong';

export function passwordStrength(password: string): Strength {
  const classes = [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((r) => r.test(password)).length;
  const words = password.trim().split(/\s+/).length;
  if (password.length >= 16 || (words >= 4 && password.length >= 14)) return 'strong';
  if (password.length >= 12 && classes >= 2) return 'fair';
  return 'weak';
}
