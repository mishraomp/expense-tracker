import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';
import { ThemeSwitch } from '@/components/ui/ThemeSwitch';
import { useThemeStore } from '@/stores/theme';

describe('ThemeSwitch', () => {
  beforeEach(() => useThemeStore.setState({ mode: 'light' }));

  it('switches to dark and back', () => {
    render(<ThemeSwitch />);
    const toggle = screen.getByRole('switch', { name: 'Dark mode' });

    fireEvent.click(toggle);
    expect(useThemeStore.getState().mode).toBe('dark');

    fireEvent.click(toggle);
    expect(useThemeStore.getState().mode).toBe('light');
  });
});
