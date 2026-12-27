import { beforeEach, describe, expect, it, vi } from 'vitest';

const load = async () => (await import('@/stores/theme')).useThemeStore;

describe('theme store', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.resetModules();
  });

  it('follows the system until the user chooses', async () => {
    expect((await load()).getState().mode).toBe('system');
  });

  it('keeps the choice across a reload', async () => {
    (await load()).getState().setDark(true);
    vi.resetModules();
    expect((await load()).getState().mode).toBe('dark');
  });

  it('ignores a stored value it does not know', async () => {
    localStorage.setItem('theme-mode', 'purple');
    expect((await load()).getState().mode).toBe('system');
  });
});
