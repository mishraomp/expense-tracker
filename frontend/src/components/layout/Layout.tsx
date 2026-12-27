import { type ReactNode, useMemo, useState } from 'react';
import { useRouterState } from '@tanstack/react-router';
import { AppShell } from '@astryxdesign/core/AppShell';
import { Avatar } from '@astryxdesign/core/Avatar';
import { Badge } from '@astryxdesign/core/Badge';
import { Button } from '@astryxdesign/core/Button';
import { SideNav, SideNavHeading, SideNavItem, SideNavSection } from '@astryxdesign/core/SideNav';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Text } from '@astryxdesign/core/Text';
import { AppDialog } from '@/components/ui/AppDialog';
import { ThemeSwitch } from '@/components/ui/ThemeSwitch';
import { useAuthStore } from '@/stores/auth';

// "/" shows the expenses screen too.
const PAGES = [
  { href: '/expenses', label: 'Expenses', icon: 'bi-receipt' },
  { href: '/incomes', label: 'Income', icon: 'bi-cash-stack' },
  { href: '/reports', label: 'Reports', icon: 'bi-bar-chart' },
  { href: '/budgets', label: 'Budgets', icon: 'bi-wallet2' },
  { href: '/categories', label: 'Categories', icon: 'bi-grid' },
  { href: '/tags', label: 'Tags', icon: 'bi-tags' },
  { href: '/import', label: 'Import', icon: 'bi-upload' },
];

interface LayoutProps {
  children: ReactNode;
}

export function Layout({ children }: LayoutProps) {
  const { isAuthenticated, username, logout, userInfo } = useAuthStore();
  const [showUserModal, setShowUserModal] = useState(false);

  const pathname = useRouterState({ select: (state) => state.location.pathname });

  const initials = useMemo(() => {
    const name = username() || '';
    return (
      name
        .split(' ')
        .filter(Boolean)
        .slice(0, 2)
        .map((n) => n[0]?.toUpperCase())
        .join('') || '?'
    );
  }, [username]);

  const current = pathname === '/' ? '/expenses' : pathname;

  const sideNav = (
    <SideNav
      header={<SideNavHeading heading="Expense Tracker" headingHref="/" />}
      footer={
        <VStack gap={2}>
          <ThemeSwitch />
          {isAuthenticated && (
            <>
              <Button
                label={username() ?? 'Account'}
                variant="ghost"
                icon={<Avatar name={username() ?? '?'} size="sm" />}
                onClick={() => setShowUserModal(true)}
              />
              <Button label="Logout" variant="secondary" onClick={() => logout()} />
            </>
          )}
        </VStack>
      }
    >
      <SideNavSection title="Main" isHeaderHidden>
        {PAGES.map((page) => (
          <SideNavItem
            key={page.href}
            label={page.label}
            href={page.href}
            icon={<i className={`bi ${page.icon}`} aria-hidden="true" />}
            isSelected={current === page.href}
          />
        ))}
      </SideNavSection>
    </SideNav>
  );

  return (
    <>
      <AppShell sideNav={sideNav} contentPadding={5} height="auto">
        {children}
      </AppShell>

      <AppDialog
        isOpen={isAuthenticated && showUserModal}
        onClose={() => setShowUserModal(false)}
        title="Account"
        width="28rem"
      >
        <VStack gap={4}>
          <HStack gap={3} vAlign="center">
            <Text type="large" weight="semibold">
              {initials}
            </Text>
            <VStack>
              <Text weight="semibold">{userInfo.displayName || userInfo.username}</Text>
              <Text type="supporting">{userInfo.email}</Text>
            </VStack>
          </HStack>
          {userInfo.roles && userInfo.roles.length > 0 && (
            <HStack gap={2} wrap="wrap">
              {userInfo.roles.map((r) => (
                <Badge key={r} label={r} />
              ))}
            </HStack>
          )}
          <HStack justify="end" gap={2}>
            <Button label="Close" variant="secondary" onClick={() => setShowUserModal(false)} />
            <Button label="Logout" variant="primary" onClick={() => logout()} />
          </HStack>
        </VStack>
      </AppDialog>
    </>
  );
}
