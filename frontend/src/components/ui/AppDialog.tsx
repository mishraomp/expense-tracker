import type { ReactNode } from 'react';
import { Dialog, DialogHeader } from '@astryxdesign/core/Dialog';
import { Layout, LayoutContent } from '@astryxdesign/core/Layout';

interface AppDialogProps {
  isOpen: boolean;
  onClose: () => void;
  title: string;
  width?: string;
  children: ReactNode;
}

/** A dialog for forms: a backdrop click does not discard what was typed. */
export function AppDialog({ isOpen, onClose, title, width = '36rem', children }: AppDialogProps) {
  const onOpenChange = (open: boolean) => {
    if (!open) onClose();
  };
  return (
    <Dialog isOpen={isOpen} onOpenChange={onOpenChange} purpose="form" width={width}>
      <Layout
        header={<DialogHeader title={title} onOpenChange={onOpenChange} />}
        content={<LayoutContent>{children}</LayoutContent>}
      />
    </Dialog>
  );
}
