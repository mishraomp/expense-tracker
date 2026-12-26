import { describe, it, expect } from 'vitest';
import api from '@/services/api';
import { useAuthStore } from '@/stores/auth';

describe('api interceptors', () => {
  const rejected = (api as any).interceptors.response.handlers[0].rejected;

  async function loginCalledFor(status: number) {
    let called = false;
    useAuthStore.setState({
      login: async () => {
        called = true;
      },
    });
    await expect(rejected({ response: { status } })).rejects.toBeTruthy();
    return called;
  }

  it('shows the sign-in page on 401', async () => {
    expect(await loginCalledFor(401)).toBe(true);
  });

  it('keeps the session on other errors', async () => {
    expect(await loginCalledFor(403)).toBe(false);
  });
});
