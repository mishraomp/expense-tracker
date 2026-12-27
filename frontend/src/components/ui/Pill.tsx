import type { CSSProperties, ReactNode } from 'react';
import { Token } from '@astryxdesign/core/Token';

interface PillProps {
  label: string;
  /** A colour the user picked, shown as a dot and a light tint. */
  color?: string | null;
  icon?: ReactNode;
  size?: 'sm' | 'md';
  className?: string;
  title?: string;
  isActive?: boolean;
  onClick?: () => void;
  onRemove?: () => void;
}

export function Pill({ label, color, icon, className, isActive, onClick, ...rest }: PillProps) {
  return (
    <Token
      {...rest}
      label={label}
      icon={icon ?? <span className="pill__dot" aria-hidden="true" />}
      className={`pill ${isActive ? 'pill--active' : ''} ${className ?? ''}`}
      style={{ '--pill-color': color || '#8a8f7a' } as CSSProperties}
      onClick={onClick && (() => onClick())}
      aria-pressed={isActive}
    />
  );
}
