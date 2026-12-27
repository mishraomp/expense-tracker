import type { ReactNode } from 'react';
import { LinkProvider } from '@astryxdesign/core/Link';
import { Theme } from '@astryxdesign/core/theme';
import { matchaTheme } from '@astryxdesign/theme-matcha/built';
import { RouterLink } from './RouterLink';
import { ToastBridge } from './ToastBridge';
import { useThemeStore } from '@/stores/theme';

export function AppTheme({ children }: { children: ReactNode }) {
  const mode = useThemeStore((state) => state.mode);
  return (
    <Theme theme={matchaTheme} mode={mode}>
      <LinkProvider component={RouterLink}>{children}</LinkProvider>
      <ToastBridge />
    </Theme>
  );
}
