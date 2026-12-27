import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';
import { TagBadge } from '@/components/tags/TagBadge';
import type { TagInfo } from '@/types/tag';

describe('TagBadge component', () => {
  const mockTag: TagInfo = {
    id: 'tag-1',
    name: 'Hardware',
    colorCode: '#FF5733',
  };

  const mockTagWithoutColor: TagInfo = {
    id: 'tag-2',
    name: 'NoColor',
    colorCode: null,
  };

  it('renders tag name', () => {
    render(<TagBadge tag={mockTag} />);
    expect(screen.getByText('Hardware')).toBeInTheDocument();
  });

  const pill = (name: string) => screen.getByText(name).closest<HTMLElement>('.pill')!;

  it('marks the pill with the colour of the tag', () => {
    render(<TagBadge tag={mockTag} />);
    expect(pill('Hardware').style.getPropertyValue('--pill-color')).toBe('#FF5733');
  });

  it('uses a neutral colour when the tag has none', () => {
    render(<TagBadge tag={mockTagWithoutColor} />);
    expect(pill('NoColor').style.getPropertyValue('--pill-color')).toBe('#8a8f7a');
  });

  it('calls onClick when clicked', () => {
    const handleClick = vi.fn();
    render(<TagBadge tag={mockTag} onClick={handleClick} />);
    fireEvent.click(screen.getByText('Hardware'));
    expect(handleClick).toHaveBeenCalledTimes(1);
  });

  it('renders without remove button by default', () => {
    render(<TagBadge tag={mockTag} />);
    expect(screen.queryByRole('button', { name: /remove/i })).not.toBeInTheDocument();
  });

  it('renders remove button when onRemove provided', () => {
    const handleRemove = vi.fn();
    render(<TagBadge tag={mockTag} onRemove={handleRemove} />);
    expect(screen.getByRole('button', { name: /remove hardware/i })).toBeInTheDocument();
  });

  it('calls onRemove when remove button clicked', () => {
    const handleRemove = vi.fn();
    render(<TagBadge tag={mockTag} onRemove={handleRemove} />);
    fireEvent.click(screen.getByRole('button', { name: /remove hardware/i }));
    expect(handleRemove).toHaveBeenCalledTimes(1);
  });

  it('stops propagation when remove button clicked', () => {
    const handleRemove = vi.fn();
    const handleClick = vi.fn();
    render(<TagBadge tag={mockTag} onClick={handleClick} onRemove={handleRemove} />);
    fireEvent.click(screen.getByRole('button', { name: /remove hardware/i }));
    expect(handleRemove).toHaveBeenCalledTimes(1);
    expect(handleClick).not.toHaveBeenCalled();
  });

  it('is a real button when clickable, so Enter and Space work', () => {
    render(<TagBadge tag={mockTag} onClick={() => {}} />);
    expect(screen.getByRole('button', { name: 'Hardware' }).tagName).toBe('BUTTON');
  });
});
