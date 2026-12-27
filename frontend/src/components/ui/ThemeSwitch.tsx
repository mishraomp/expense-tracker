import { useSyncExternalStore } from 'react';
import { Switch } from '@astryxdesign/core/Switch';
import { isDark, onThemeChange, useThemeStore } from '@/stores/theme';

export function ThemeSwitch() {
  const setDark = useThemeStore((state) => state.setDark);
  const dark = useSyncExternalStore(onThemeChange, () => isDark(useThemeStore.getState().mode));
  return <Switch label="Dark mode" value={dark} onChange={setDark} />;
}
