import OAuthCallbackPage from '@/features/auth/OAuthCallbackPage';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/oauth/callback')({
  component: OAuthCallbackPage,
});
