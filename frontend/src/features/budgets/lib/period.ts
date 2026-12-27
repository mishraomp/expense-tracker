/** A date range with both ends included. Dates are `YYYY-MM-DD`, so they compare as strings. */
export interface Range {
  start: string;
  end: string;
}

export type PeriodType = 'yearly' | 'monthly' | 'custom';

export const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];

const pad = (value: number) => String(value).padStart(2, '0');

export function yearRange(year: number): Range {
  return { start: `${year}-01-01`, end: `${year}-12-31` };
}

export function monthRange(year: number, month: number): Range {
  // Day 0 of the next month is the last day of this one.
  const lastDay = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return { start: `${year}-${pad(month)}-01`, end: `${year}-${pad(month)}-${pad(lastDay)}` };
}

export function sameRange(a: Range, b: Range): boolean {
  return a.start === b.start && a.end === b.end;
}

export function isInside(inner: Range, outer: Range): boolean {
  return inner.start >= outer.start && inner.end <= outer.end;
}

export function periodOf(range: Range, year: number): { type: PeriodType; month?: number } {
  if (sameRange(range, yearRange(year))) return { type: 'yearly' };
  const month = Number(range.start.slice(5, 7));
  if (sameRange(range, monthRange(year, month))) return { type: 'monthly', month };
  return { type: 'custom' };
}

const dayLabel = (date: string) => {
  const [year, month, day] = date.split('-').map(Number);
  return `${MONTHS[month - 1].slice(0, 3)} ${day}, ${year}`;
};

export function rangeLabel(range: Range): string {
  if (sameRange(range, { start: '1970-01-01', end: '9999-12-31' })) return 'All time';
  const year = Number(range.start.slice(0, 4));
  const period = periodOf(range, year);
  if (period.type === 'yearly') return `Year ${year}`;
  if (period.month) return `${MONTHS[period.month - 1]} ${year}`;
  return `${dayLabel(range.start)} - ${dayLabel(range.end)}`;
}
