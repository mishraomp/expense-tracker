import React from 'react';
import type { TagInfo } from '../../types/tag';
import { Pill } from '../ui/Pill';

export interface TagBadgeProps {
  tag: TagInfo;
  size?: 'sm' | 'md';
  onRemove?: () => void;
  onClick?: () => void;
  isActive?: boolean;
}

/** A tag as a pill, marked with the tag's colour. */
export const TagBadge: React.FC<TagBadgeProps> = ({
  tag,
  size = 'sm',
  onRemove,
  onClick,
  isActive,
}) => (
  <Pill
    label={tag.name}
    color={tag.colorCode}
    size={size}
    className="tag-badge"
    onClick={onClick}
    onRemove={onRemove}
    isActive={isActive}
  />
);

export default TagBadge;
