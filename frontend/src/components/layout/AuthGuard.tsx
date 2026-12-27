import { type ReactNode } from 'react';
import { Banner } from '@astryxdesign/core/Banner';
import { Center } from '@astryxdesign/core/Center';
import { Spinner } from '@astryxdesign/core/Spinner';
import { SignInPage } from '@/features/auth/SignInPage';
import { useAuthStore } from '@/stores/auth';

interface AuthGuardProps {
  children: ReactNode;
  requiredRoles?: string[];
}

export function AuthGuard({ children, requiredRoles }: AuthGuardProps) {
  const { isInitialized, isAuthenticated, isLoading, hasRole } = useAuthStore();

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

  // Check role-based access if roles are specified
  if (requiredRoles && requiredRoles.length > 0) {
    const hasRequiredRole = hasRole(requiredRoles);

    if (!hasRequiredRole) {
      return (
        <Center height="100dvh">
          <Banner
            status="warning"
            title="Access Denied"
            description={`You don't have the required permissions to access this page. Required roles: ${requiredRoles.join(', ')}`}
          />
        </Center>
      );
    }
  }

  return <>{children}</>;
}
