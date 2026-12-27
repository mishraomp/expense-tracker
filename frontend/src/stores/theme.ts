import { create } from 'zustand';

export type ThemeMode = 'light' | 'dark' | 'system';

const KEY = 'theme-mode';

function stored(): ThemeMode {
  try {
    const value = localStorage.getItem(KEY);
    return value === 'light' || value === 'dark' ? value : 'system';
  } catch {
    return 'system';
  }
}

interface ThemeState {
  mode: ThemeMode;
  setDark: (dark: boolean) => void;
}

export const useThemeStore = create<ThemeState>((set) => ({
  mode: stored(),
  setDark: (dark) => {
    const mode = dark ? 'dark' : 'light';
    try {
      localStorage.setItem(KEY, mode);
    } catch {
      // Private browsing: the choice lasts for this visit.
    }
    set({ mode });
  },
}));

const systemDark = () => window.matchMedia?.('(prefers-color-scheme: dark)');

export const isDark = (mode: ThemeMode) =>
  mode === 'dark' || (mode === 'system' && !!systemDark()?.matches);

/** Calls `listener` when the choice or the system setting changes. */
export function onThemeChange(listener: () => void) {
  const query = systemDark();
  query?.addEventListener?.('change', listener);
  const unsubscribe = useThemeStore.subscribe(listener);
  return () => {
    query?.removeEventListener?.('change', listener);
    unsubscribe();
  };
}
