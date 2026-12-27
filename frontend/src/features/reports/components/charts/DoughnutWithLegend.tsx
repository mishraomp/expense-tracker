import { Doughnut } from 'react-chartjs-2';
import { money } from './chartSetup';

export interface Slice {
  id: string;
  label: string;
  amount: number;
  color: string;
}

interface Props {
  slices: Slice[];
  label: string;
  onSelect?: (id: string) => void;
}

export function DoughnutWithLegend({ slices, label, onSelect }: Props) {
  const total = slices.reduce((sum, s) => sum + s.amount, 0);
  const share = (amount: number) => `${total ? ((amount / total) * 100).toFixed(1) : '0.0'}%`;

  return (
    <div className="row g-3 align-items-start">
      <div className="col-lg-7">
        <div className={`chart-box ${onSelect ? 'is-clickable' : ''}`}>
          <Doughnut
            aria-label={label}
            data={{
              labels: slices.map((s) => s.label),
              datasets: [
                {
                  data: slices.map((s) => s.amount),
                  backgroundColor: slices.map((s) => s.color),
                  borderColor: '#fff',
                  borderWidth: 2,
                },
              ],
            }}
            options={{
              maintainAspectRatio: false,
              onClick: (_event, elements) => {
                if (elements.length) onSelect?.(slices[elements[0].index].id);
              },
              plugins: {
                legend: { display: false },
                tooltip: {
                  callbacks: {
                    label: (item) => ` ${money(item.parsed)} (${share(item.parsed)})`,
                  },
                },
              },
            }}
          />
        </div>
      </div>
      {/* HTML legend: each name is a real button, so the keyboard can open it too. */}
      <ul className="col-lg-5 list-unstyled chart-legend small mb-0">
        {slices.map((s) => {
          const content = (
            <>
              <span className="chart-swatch" style={{ backgroundColor: s.color }} />
              {s.label}: {money(s.amount)} ({share(s.amount)})
            </>
          );
          return (
            <li key={s.id}>
              {onSelect ? (
                <button
                  type="button"
                  className="btn btn-link btn-sm text-reset text-start p-1"
                  onClick={() => onSelect(s.id)}
                >
                  {content}
                </button>
              ) : (
                <span className="d-inline-block p-1">{content}</span>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
