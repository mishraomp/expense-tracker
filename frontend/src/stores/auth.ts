import { isAxiosError } from 'axios';
import { toast } from '@/components/ui/toast';
import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import { queryClient } from '@/services/queryClient';
import { endSession, getSession, startSession, type SessionUser } from '@/services/session';

// Sign-in with a password. The browser keeps the session in a cookie that scripts cannot read.

interface UserInfo {
  username?: string;
  displayName?: string;
  email?: string;
  roles?: string[];
}

interface AuthState {
  isInitialized: boolean;
  isAuthenticated: boolean;
  isLoading: boolean;
  userInfo: UserInfo;
  error: string | null;

  isLoggedIn: () => boolean;
  username: () => string | undefined;
  hasRole: (roles: string | string[]) => boolean;

  /** Finds out if there is an open session. */
  init: () => Promise<boolean>;
  signIn: (email: string, password: string) => Promise<boolean>;
  /** Shows the sign-in page, because the session has ended. */
  login: () => Promise<void>;
  logout: () => Promise<void>;
}

function signedIn(user: SessionUser) {
  return {
    isAuthenticated: true,
    error: null,
    userInfo: { username: user.email, displayName: user.name, email: user.email },
  };
}

const signedOut = { isAuthenticated: false, userInfo: {} };

function reason(err: unknown): string {
  const message = isAxiosError(err) ? err.response?.data?.message : undefined;
  return typeof message === 'string' ? message : 'The server does not answer. Try again.';
}

export const useAuthStore = create<AuthState>()(
  devtools(
    (set, get) => ({
      isInitialized: false,
      isAuthenticated: false,
      isLoading: false,
      userInfo: {},
      error: null,

      isLoggedIn: () => get().isAuthenticated,
      username: () => get().userInfo.displayName || get().userInfo.username,
      hasRole: () => false,

      init: async () => {
        if (get().isInitialized) return get().isAuthenticated;
        try {
          set(signedIn(await getSession()));
        } catch (err) {
          const notSignedIn = isAxiosError(err) && err.response?.status === 401;
          set({ ...signedOut, error: notSignedIn ? null : reason(err) });
        }
        set({ isInitialized: true });
        return get().isAuthenticated;
      },

      signIn: async (email, password) => {
        try {
          const user = await startSession(email, password);
          queryClient.clear();
          set(signedIn(user));
          return true;
        } catch (err) {
          set({ error: reason(err) });
          return false;
        }
      },

      login: async () => {
        if (!get().isAuthenticated) return;
        queryClient.clear();
        set({ ...signedOut, error: 'Your session has ended. Sign in again.' });
      },

      logout: async () => {
        try {
          await endSession();
        } catch (err) {
          toast.error(`You are still signed in. ${reason(err)}`);
          return;
        }
        set({ ...signedOut, error: null });
        queryClient.clear();
      },
    }),
    { name: 'auth-store' },
  ),
);
