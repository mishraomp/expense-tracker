import { AxiosError, type AxiosResponse } from 'axios';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { queryClient } from '@/services/queryClient';
import { endSession, getSession, startSession } from '@/services/session';
import { useAuthStore } from '@/stores/auth';

vi.mock('@/services/session', () => ({
  getSession: vi.fn(),
  startSession: vi.fn(),
  endSession: vi.fn(),
}));

const user = { email: 'user@example.com', name: 'User One' };
const refused = (status: number, message: string) =>
  new AxiosError('refused', undefined, undefined, undefined, {
    status,
    data: { message },
  } as AxiosResponse);
const store = () => useAuthStore.getState();

describe('auth store', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    useAuthStore.setState({
      isInitialized: false,
      isAuthenticated: false,
      userInfo: {},
      error: null,
    });
  });

  it('continues an open session', async () => {
    vi.mocked(getSession).mockResolvedValue(user);
    expect(await store().init()).toBe(true);
    expect(store().username()).toBe('User One');
    await store().init();
    expect(getSession).toHaveBeenCalledTimes(1);
  });

  it('shows no error when there is no session', async () => {
    vi.mocked(getSession).mockRejectedValue(refused(401, 'Not signed in'));
    expect(await store().init()).toBe(false);
    expect(store()).toMatchObject({ isInitialized: true, error: null });
  });

  it('says so when the server does not answer', async () => {
    vi.mocked(getSession).mockRejectedValue(new AxiosError('Network Error'));
    await store().init();
    expect(store().error).toContain('does not answer');
  });

  it('signs in, and shows why it cannot', async () => {
    vi.mocked(startSession).mockRejectedValueOnce(refused(401, 'Wrong email or password'));
    expect(await store().signIn('a', 'b')).toBe(false);
    expect(store()).toMatchObject({ isAuthenticated: false, error: 'Wrong email or password' });

    vi.mocked(startSession).mockResolvedValueOnce(user);
    expect(await store().signIn('a', 'b')).toBe(true);
    expect(store()).toMatchObject({ isAuthenticated: true, error: null });
  });

  it('logout removes the data of the user', async () => {
    useAuthStore.setState({ isAuthenticated: true, userInfo: { email: 'x' } });
    queryClient.setQueryData(['expenses'], [1]);
    await store().logout();
    expect(store()).toMatchObject({ isAuthenticated: false, userInfo: {}, error: null });
    expect(queryClient.getQueryData(['expenses'])).toBeUndefined();
    // An answer that was on its way must not say that the session has ended.
    await store().login();
    expect(store().error).toBeNull();
  });

  it('stays signed in when logout fails', async () => {
    useAuthStore.setState({ isAuthenticated: true });
    vi.mocked(endSession).mockRejectedValue(new AxiosError('Network Error'));
    await store().logout();
    expect(store().isAuthenticated).toBe(true);
  });

  it('asks to sign in again when the session has ended', async () => {
    useAuthStore.setState({ isAuthenticated: true });
    await store().login();
    expect(store().isAuthenticated).toBe(false);
    expect(store().error).toContain('session has ended');
  });
});
