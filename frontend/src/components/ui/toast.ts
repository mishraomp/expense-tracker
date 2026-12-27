import type { ShowToastFn } from '@astryxdesign/core/Toast';

/*
 * Lets code outside React components show Astryx toasts. ToastBridge registers
 * the function once the theme is on screen.
 */
let show: ShowToastFn | undefined;

export const registerToast = (next: ShowToastFn | undefined) => {
  show = next;
};

export const toast = {
  success: (body: string) => {
    show?.({ body, uniqueID: body });
  },
  error: (body: string) => {
    show?.({ body, uniqueID: body, type: 'error' });
  },
};
