import type { AnchorHTMLAttributes, Ref } from 'react';
import { Link } from '@tanstack/react-router';

/** Lets Astryx links and menu items navigate with the app router. */
export function RouterLink({
  href,
  ref,
  ...props
}: AnchorHTMLAttributes<HTMLAnchorElement> & { ref?: Ref<HTMLAnchorElement> }) {
  if (href?.startsWith('/')) return <Link to={href} ref={ref} {...props} />;
  return <a href={href} ref={ref} {...props} />;
}
