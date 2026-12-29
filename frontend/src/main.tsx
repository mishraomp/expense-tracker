import { RouterProvider, createRouter } from '@tanstack/react-router';
import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import * as ReactDOM from 'react-dom/client';

import '@/styles/index.css';
import '@/styles/theme.scss';
import { AppTheme } from '@/components/ui/AppTheme';
import 'bootstrap-icons/font/bootstrap-icons.css';

// Import the generated route tree
import { routeTree } from './routeTree.gen';
import { useAuthStore } from '@/stores/auth';
import { queryClient } from './services/queryClient';

// Create a new router instance
const router = createRouter({ routeTree });

// Register the router instance for type safety
declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}

const renderApp = () => {
  ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <AppTheme>
          <RouterProvider router={router} />
        </AppTheme>
      </QueryClientProvider>
    </StrictMode>,
  );
};

// Initialize authentication
const authStore = useAuthStore.getState();
authStore.init().then(() => {
  renderApp();
});
