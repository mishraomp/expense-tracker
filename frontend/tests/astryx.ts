import { screen, waitFor } from '@testing-library/react';

/*
 * Astryx keeps empty live regions with the roles "alert" and "status" for screen
 * readers, so tests must skip them to reach the messages on the page.
 */
const shown = (role: string) => screen.queryAllByRole(role).filter((el) => el.textContent !== '');

export const queryRole = (role: 'alert' | 'status') => shown(role)[0] ?? null;

export function getRole(role: 'alert' | 'status') {
  const [first] = shown(role);
  if (!first) throw new Error(`Nothing on the page has the role "${role}"`);
  return first;
}

export const findRole = (role: 'alert' | 'status') => waitFor(() => getRole(role));
