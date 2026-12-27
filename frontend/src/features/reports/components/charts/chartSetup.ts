import {
  ArcElement,
  BarElement,
  CategoryScale,
  Chart,
  Filler,
  Legend,
  LinearScale,
  LineElement,
  PointElement,
  Tooltip,
} from 'chart.js';

Chart.register(
  ArcElement,
  BarElement,
  CategoryScale,
  Filler,
  Legend,
  LinearScale,
  LineElement,
  PointElement,
  Tooltip,
);

export const COLORS = {
  blue: '#2a78d6',
  orange: '#eb6834',
  red: '#d03b3b',
  grey: '#b7b6b0',
};

// Colour-blind-safe order. Past the eighth series, grey: the legend still names each one.
const PALETTE = [
  '#2a78d6',
  '#1baf7a',
  '#eda100',
  '#008300',
  '#4a3aa7',
  '#e34948',
  '#e87ba4',
  '#eb6834',
];

export const colorAt = (index: number) => PALETTE[index] ?? COLORS.grey;

export const money = (value: number) =>
  value.toLocaleString('en-US', { style: 'currency', currency: 'USD' });
