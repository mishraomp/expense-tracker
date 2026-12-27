import { Button } from '@astryxdesign/core/Button';
export function DownloadTemplateButton() {
  const handleDownload = () => {
    // Every column is required. Accepted date formats: MM/DD/YYYY or YYYY-MM-DD.
    // Category, subcategory and tags are matched by name (case-insensitive) and must exist.
    // Separate several tags with ';'.
    const headers = ['date', 'amount', 'description', 'category', 'subcategory', 'tags'];
    const sampleData = [
      ['2024-01-15', '45.50', 'Grocery shopping', 'Food', 'Groceries', 'Costco'],
      ['2024-01-16', '120.00', 'Electric bill', 'Utilities', 'Electricity', 'BC Hydro'],
      ['2024-01-17', '25.99', 'Movie night', 'Entertainment', 'Movies', 'Netflix;Family'],
    ];

    const csvContent = [headers.join(','), ...sampleData.map((row) => row.join(','))].join('\n');

    const blob = new Blob([csvContent], { type: 'text/csv;charset=utf-8;' });
    const link = document.createElement('a');
    const url = URL.createObjectURL(blob);

    link.setAttribute('href', url);
    link.setAttribute('download', 'expense-import-template.csv');
    link.style.visibility = 'hidden';

    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);

    URL.revokeObjectURL(url);
  };

  return (
    <Button
      label="Download Template"
      variant="secondary"
      icon={<i className="bi bi-download" aria-hidden="true" />}
      onClick={handleDownload}
    />
  );
}
