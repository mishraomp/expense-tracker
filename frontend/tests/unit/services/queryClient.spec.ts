import { describe, it, expect } from 'vitest';
import { queryClient } from '@/services/queryClient';

describe('queryClient', () => {
  it('has the expected default options', () => {
    expect(queryClient.getDefaultOptions().queries).toMatchObject({
      staleTime: 1000 * 60 * 5,
      retry: 1,
      refetchOnWindowFocus: false,
    });
  });
});
