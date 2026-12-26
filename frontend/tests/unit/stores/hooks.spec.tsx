import { render } from '@testing-library/react';
import { describe, it, expect, vi } from 'vitest';
import { useAuthInit } from '@/stores/hooks';
import { useAuthStore } from '@/stores/auth';

describe('hooks', () => {
  it('useAuthInit looks for an open session', () => {
    const init = vi.fn(async () => true);
    useAuthStore.setState({ init });

    function TestComp() {
      useAuthInit();
      return <div />;
    }

    render(<TestComp />);
    expect(init).toHaveBeenCalled();
  });
});
