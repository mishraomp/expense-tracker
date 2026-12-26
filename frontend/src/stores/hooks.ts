import { useEffect } from 'react';
import { useAuthStore } from '@/stores/auth';

/**
 * Hook to look for an open session on app startup
 */
export const useAuthInit = () => {
  const init = useAuthStore((state) => state.init);
  const isInitialized = useAuthStore((state) => state.isInitialized);
  const isLoading = useAuthStore((state) => state.isLoading);
  const error = useAuthStore((state) => state.error);

  useEffect(() => {
    if (!isInitialized) {
      void init();
    }
  }, [init, isInitialized]);

  return { isInitialized, isLoading, error };
};

/**
 * Hook to get auth state and actions
 */
export const useAuth = () => {
  const store = useAuthStore();

  return {
    // State
    isAuthenticated: store.isAuthenticated,
    isLoading: store.isLoading,
    error: store.error,
    userInfo: store.userInfo,

    // Computed
    isLoggedIn: store.isLoggedIn(),
    username: store.username(),

    // Actions
    login: store.login,
    logout: store.logout,
    hasRole: store.hasRole,
  };
};
