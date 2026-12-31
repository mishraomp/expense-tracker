import { useQuery } from '@tanstack/react-query';
import api from '../../../services/api';

/** Percentages, as the server sends them. */
export interface TaxRates {
  gstRate: number;
  pstRate: number;
}

/** Used until the server answers, and if it cannot. */
export const DEFAULT_TAX_RATES: TaxRates = { gstRate: 5, pstRate: 7 };

export const useTaxRates = (): TaxRates => {
  const { data } = useQuery({
    queryKey: ['tax-rates'],
    queryFn: async (): Promise<TaxRates> => {
      const response = await api.get('/tax-rates');
      return response.data;
    },
    staleTime: 1000 * 60 * 10,
  });
  return data ?? DEFAULT_TAX_RATES;
};
