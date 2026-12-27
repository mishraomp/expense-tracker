import { Button } from '@astryxdesign/core/Button';
import { EmptyState } from '@astryxdesign/core/EmptyState';

export function NotFound() {
  return (
    <EmptyState
      title="404 - Page Not Found"
      headingLevel={1}
      description="The page you're looking for doesn't exist or has been moved."
      actions={<Button label="Go Home" variant="primary" href="/" />}
    />
  );
}

export default NotFound;
