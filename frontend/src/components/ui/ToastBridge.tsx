import { useEffect } from 'react';
import { useToast } from '@astryxdesign/core/Toast';
import { registerToast } from './toast';

export function ToastBridge() {
  const show = useToast();

  useEffect(() => {
    registerToast(show);
    return () => registerToast(undefined);
  }, [show]);

  return null;
}
