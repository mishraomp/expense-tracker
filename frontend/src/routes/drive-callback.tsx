import DriveCallbackPage from '@/features/auth/DriveCallbackPage';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/drive-callback')({
  component: DriveCallbackPage,
});
