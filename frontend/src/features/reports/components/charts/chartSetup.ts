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
import { isDark, onThemeChange, useThemeStore } from '@/stores/theme';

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

// Canvas text cannot read CSS variables, so set the colours whenever the theme changes.
const light = { color: Chart.defaults.color, borderColor: Chart.defaults.borderColor };

function applyChartTheme() {
  const dark = isDark(useThemeStore.getState().mode);
  Chart.defaults.color = dark ? '#c9ccbd' : light.color;
  Chart.defaults.borderColor = dark ? 'rgba(255, 255, 255, 0.12)' : light.borderColor;
  Object.values(Chart.instances ?? {}).forEach((chart) => chart.update());
}

applyChartTheme();
onThemeChange(applyChartTheme);

export const COLORS = {
  // Charts keep a colour-blind-safe set: two series must not rely on red against green.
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
