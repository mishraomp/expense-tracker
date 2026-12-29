import { type ReactNode } from 'react';
import { Center } from '@astryxdesign/core/Center';
import { Spinner } from '@astryxdesign/core/Spinner';
import { SignInPage } from '@/features/auth/SignInPage';
import { useAuthStore } from '@/stores/auth';

interface AuthGuardProps {
  children: ReactNode;
}

export function AuthGuard({ children }: AuthGuardProps) {
  const { isInitialized, isAuthenticated, isLoading } = useAuthStore();

  // Show loading while initializing
  if (!isInitialized || isLoading) {
    return (
      <Center height="100dvh">
        <Spinner label="Initializing..." />
      </Center>
    );
  }

  if (!isAuthenticated) {
    return <SignInPage />;
  }

  return <>{children}</>;
}
