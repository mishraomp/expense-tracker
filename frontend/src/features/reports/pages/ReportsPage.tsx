import { Badge } from '@astryxdesign/core/Badge';
import { Banner } from '@astryxdesign/core/Banner';
import { Card } from '@astryxdesign/core/Card';
import { Grid } from '@astryxdesign/core/Grid';
import { Spinner } from '@astryxdesign/core/Spinner';
import { HStack, VStack } from '@astryxdesign/core/Stack';
import { Tab, TabList } from '@astryxdesign/core/TabList';
import {
  Table,
  TableBody,
  TableCell,
  TableHeader,
  TableHeaderCell,
  TableRow,
} from '@astryxdesign/core/Table';
import { Text } from '@astryxdesign/core/Text';
import { SelectField } from '@/components/ui/Field';
import { PageHeader } from '@/components/ui/PageHeader';
import { useState, useCallback } from 'react';
import { toYYYYMMDD } from '@/services/date';
import { useCategories } from '@/features/expenses/api/categoryApi';
import { useTags } from '@/features/expenses/api/tagApi';
import { TagSelector } from '@/components/tags';
import { ExcludeTagsFilter } from '@/components/tags/ExcludeTagsFilter';
import { TagBadge } from '@/components/tags/TagBadge';
import { SpendingOverTimeChart } from '../components/SpendingOverTimeChart';
import { CategoryBreakdownChart } from '../components/CategoryBreakdownChart';
import { SubcategoryBreakdownChart } from '../components/SubcategoryBreakdownChart';
import { SubcategoryLineItemsModal } from '../components/SubcategoryLineItemsModal';
import { DateRangeFilter } from '../components/DateRangeFilter';
import { BudgetChart } from '../components/BudgetChart';
import { CategoryTagsChart } from '../components/CategoryTagsChart';
import {
  useSpendingOverTime,
  useSpendingByCategory,
  useSpendingByCategoryTags,
  useSpendingBySubcategory,
  useCategoryBudgetReport,
  useSubcategoryBudgetReport,
  // useIncomeVsExpense imported in child report component
} from '../hooks/useReports';
import { CategoryBudgetReportTable, SubcategoryBudgetReportTable } from '../components';
import { IncomeVsExpenseReport } from '../components/IncomeVsExpenseReport';
import type { SubcategoryBreakdownItem } from '../types/reports.types';

type ReportType =
  | 'spending-over-time'
  | 'spending-by-category'
  | 'spending-by-category-tags'
  | 'spending-by-subcategory'
  | 'category-budget'
  | 'subcategory-budget'
  | 'income-vs-expense';

const REPORTS: [ReportType, string][] = [
  ['spending-over-time', 'Spending Over Time'],
  ['spending-by-category', 'By Category'],
  ['spending-by-category-tags', 'Category & Tags'],
  ['spending-by-subcategory', 'By Subcategory'],
  ['category-budget', 'Category Budget'],
  ['subcategory-budget', 'Subcategory Budget'],
  ['income-vs-expense', 'Income vs Expense'],
];

export const ReportsPage = () => {
  const [selectedReport, setSelectedReport] = useState<ReportType>('spending-over-time');
  const [selectedSubcategory, setSelectedSubcategory] = useState<SubcategoryBreakdownItem | null>(
    null,
  );

  const [categoryTagsCategoryId, setCategoryTagsCategoryId] = useState<string>('');
  const [categoryTagsTagIds, setCategoryTagsTagIds] = useState<string[]>([]);

  // Kept when the report changes.
  const [excludedTagIds, setExcludedTagIds] = useState<string[]>([]);
  const excludeTagIds = excludedTagIds.join(',') || undefined;

  const categoriesQuery = useCategories();
  const tagsQuery = useTags();

  // Removed old per-report default logic; we unify to Jan 1 -> Today

  // On initial load, default to Jan 1 of current year -> today
  const todayInit = new Date();
  const initialStart = toYYYYMMDD(new Date(todayInit.getFullYear(), 0, 1));
  const initialEnd = toYYYYMMDD(todayInit);
  const [startDate, setStartDate] = useState(initialStart);
  const [endDate, setEndDate] = useState(initialEnd);
  const [interval, setInterval] = useState<'day' | 'week' | 'month'>('month');

  // Update date range when report type changes: reset to Jan 1 -> Today
  const handleReportChange = (reportType: ReportType) => {
    setSelectedReport(reportType);
    const today = new Date();
    const start = new Date(today.getFullYear(), 0, 1);
    setStartDate(toYYYYMMDD(start));
    setEndDate(toYYYYMMDD(today));

    // reset category/tags selections when switching reports
    setCategoryTagsCategoryId('');
    setCategoryTagsTagIds([]);
  };

  // Only fetch data for the currently selected report to avoid unnecessary API calls
  const spendingQuery = useSpendingOverTime({
    excludeTagIds,
    startDate,
    endDate,
    interval,
    enabled: selectedReport === 'spending-over-time',
  });
  const categoryQuery = useSpendingByCategory({
    excludeTagIds,
    startDate,
    endDate,
    enabled: selectedReport === 'spending-by-category',
  });
  const categoryTagsQuery = useSpendingByCategoryTags({
    excludeTagIds,
    startDate,
    endDate,
    categoryId: categoryTagsCategoryId || undefined,
    tagIds: categoryTagsTagIds.length > 0 ? categoryTagsTagIds : undefined,
    enabled: selectedReport === 'spending-by-category-tags',
  });
  const subcategoryQuery = useSpendingBySubcategory({
    excludeTagIds,
    startDate,
    endDate,
    enabled: selectedReport === 'spending-by-subcategory',
  });
  const catBudgetReport = useCategoryBudgetReport({
    excludeTagIds,
    startDate,
    endDate,
    enabled: selectedReport === 'category-budget',
  });
  const subcatBudgetReport = useSubcategoryBudgetReport({
    excludeTagIds,
    startDate,
    endDate,
    enabled: selectedReport === 'subcategory-budget',
  });

  const handleSubcategoryClick = useCallback((subcategory: SubcategoryBreakdownItem) => {
    setSelectedSubcategory(subcategory);
  }, []);

  const handleCloseSubcategoryModal = useCallback(() => {
    setSelectedSubcategory(null);
  }, []);

  const loading = <Spinner label="Loading..." />;
  const failed = (what: string, error: Error | null) => (
    <Banner status="error" title={`Error loading ${what}: ${error?.message || 'Unknown error'}`} />
  );

  return (
    <VStack gap={4} className="reports-page">
      <PageHeader
        title="Reports & Analytics"
        description="View and analyze your income and spending."
      />

      <div className="report-tabs">
        <TabList
          value={selectedReport}
          onChange={(value) => handleReportChange(value as ReportType)}
          hasDivider
        >
          {REPORTS.map(([value, label]) => (
            <Tab key={value} value={value} label={label} />
          ))}
        </TabList>
      </div>
      <SelectField
        className="report-picker"
        label="Report"
        value={selectedReport}
        onChange={(event) => handleReportChange(event.target.value as ReportType)}
      >
        {REPORTS.map(([value, label]) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </SelectField>

      <ExcludeTagsFilter selectedTagIds={excludedTagIds} onChange={setExcludedTagIds} />

      {selectedReport !== 'income-vs-expense' && (
        <HStack gap={4} wrap="wrap" vAlign="end">
          <DateRangeFilter
            startDate={startDate}
            endDate={endDate}
            onStartDateChange={setStartDate}
            onEndDateChange={setEndDate}
          />
          {selectedReport === 'spending-over-time' && (
            <SelectField
              label="Time Interval"
              value={interval}
              onChange={(e) => setInterval(e.target.value as 'day' | 'week' | 'month')}
            >
              <option value="day">Daily</option>
              <option value="week">Weekly</option>
              <option value="month">Monthly</option>
            </SelectField>
          )}
        </HStack>
      )}

      <Card>
        <VStack gap={4}>
          {selectedReport === 'spending-over-time' && (
            <>
              {spendingQuery.isLoading && loading}
              {spendingQuery.isError && failed('spending data', spendingQuery.error)}
              {spendingQuery.isSuccess && (
                <SpendingOverTimeChart data={spendingQuery.data.data} interval={interval} />
              )}
            </>
          )}

          {selectedReport === 'spending-by-category' && (
            <>
              {categoryQuery.isLoading && loading}
              {categoryQuery.isError && failed('category data', categoryQuery.error)}
              {categoryQuery.isSuccess && <CategoryBreakdownChart data={categoryQuery.data} />}
            </>
          )}

          {selectedReport === 'spending-by-category-tags' && (
            <>
              <Grid columns={{ minWidth: 260, max: 2 }} gap={3} align="end">
                <SelectField
                  label="Category (optional)"
                  value={categoryTagsCategoryId}
                  onChange={(e) => setCategoryTagsCategoryId(e.target.value)}
                  disabled={categoriesQuery.isLoading}
                >
                  <option value="">All categories</option>
                  {(categoriesQuery.data ?? []).map((c) => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </SelectField>
                <VStack gap={1}>
                  <Text type="label">Tags (optional)</Text>
                  <TagSelector
                    tags={tagsQuery.data ?? []}
                    selectedTagIds={categoryTagsTagIds}
                    onChange={setCategoryTagsTagIds}
                    isLoading={tagsQuery.isLoading}
                    placeholder="Select tags..."
                  />
                </VStack>
              </Grid>

              {!categoryTagsCategoryId && categoryTagsTagIds.length === 0 && (
                <Banner
                  status="info"
                  title="Select a category and/or one or more tags to run this report."
                />
              )}
              {categoryTagsQuery.isLoading && loading}
              {categoryTagsQuery.isError && failed('category/tag data', categoryTagsQuery.error)}

              {categoryTagsQuery.isSuccess && (
                <>
                  <HStack gap={2} wrap="wrap" vAlign="center">
                    <Text type="supporting">
                      {categoryTagsQuery.data.summary.count} expenses ·{' '}
                      {categoryTagsQuery.data.summary.totalAmount.toLocaleString('en-US', {
                        style: 'currency',
                        currency: 'USD',
                      })}
                    </Text>
                    {categoryTagsCategoryId && (
                      <Badge
                        label={`Category: ${
                          (categoriesQuery.data ?? []).find((c) => c.id === categoryTagsCategoryId)
                            ?.name ?? 'Selected'
                        }`}
                      />
                    )}
                    {categoryTagsTagIds.map((id) => {
                      const tag = (tagsQuery.data ?? []).find((t) => t.id === id);
                      return tag ? <TagBadge key={tag.id} tag={tag} size="sm" /> : null;
                    })}
                  </HStack>

                  <CategoryTagsChart expenses={categoryTagsQuery.data.data} />

                  <div className="scroll-x">
                    <div className="stack-table">
                      <Table>
                        <TableHeader>
                          <TableRow>
                            <TableHeaderCell scope="col">Date</TableHeaderCell>
                            <TableHeaderCell scope="col">Category</TableHeaderCell>
                            <TableHeaderCell scope="col">Description</TableHeaderCell>
                            <TableHeaderCell scope="col">Tags</TableHeaderCell>
                            <TableHeaderCell scope="col" className="num">
                              Amount
                            </TableHeaderCell>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {categoryTagsQuery.data.data.map((e) => (
                            <TableRow key={e.id}>
                              <TableCell data-label="Date" className="nowrap">
                                {e.date}
                              </TableCell>
                              <TableCell data-label="Category">
                                {e.category?.name ?? '—'}
                                {e.subcategory?.name ? (
                                  <span className="text-subtle"> / {e.subcategory.name}</span>
                                ) : null}
                              </TableCell>
                              <TableCell data-label="Description">
                                {e.description || e.merchantName || '—'}
                              </TableCell>
                              <TableCell data-label="Tags">
                                <HStack gap={1} wrap="wrap">
                                  {(e.tags ?? []).length === 0 && '—'}
                                  {(e.tags ?? []).map((t) => (
                                    <TagBadge key={t.id} tag={t} size="sm" />
                                  ))}
                                </HStack>
                              </TableCell>
                              <TableCell data-label="Amount" className="num">
                                {Number(e.amount).toLocaleString('en-US', {
                                  style: 'currency',
                                  currency: 'USD',
                                })}
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </div>
                  </div>
                </>
              )}
            </>
          )}

          {selectedReport === 'spending-by-subcategory' && (
            <>
              {subcategoryQuery.isLoading && loading}
              {subcategoryQuery.isError && failed('subcategory data', subcategoryQuery.error)}
              {subcategoryQuery.isSuccess && (
                <>
                  <SubcategoryBreakdownChart
                    data={subcategoryQuery.data}
                    onSubcategoryClick={handleSubcategoryClick}
                  />
                  <Text type="supporting">
                    Click on a subcategory slice or name to view line items.
                  </Text>
                </>
              )}
            </>
          )}

          {selectedReport === 'income-vs-expense' && (
            <IncomeVsExpenseReport excludeTagIds={excludeTagIds} />
          )}

          {selectedReport === 'category-budget' && (
            <>
              {catBudgetReport.isLoading && loading}
              {catBudgetReport.isError && failed('category budget', catBudgetReport.error)}
              {catBudgetReport.isSuccess && (
                <>
                  <BudgetChart
                    rows={catBudgetReport.data.map((r) => ({ ...r, name: r.categoryName }))}
                  />
                  <CategoryBudgetReportTable rows={catBudgetReport.data} />
                </>
              )}
            </>
          )}

          {selectedReport === 'subcategory-budget' && (
            <>
              {subcatBudgetReport.isLoading && loading}
              {subcatBudgetReport.isError && failed('subcategory budget', subcatBudgetReport.error)}
              {subcatBudgetReport.isSuccess && (
                <>
                  <BudgetChart
                    rows={subcatBudgetReport.data.map((r) => ({
                      ...r,
                      name: `${r.categoryName} / ${r.subcategoryName}`,
                    }))}
                  />
                  <SubcategoryBudgetReportTable rows={subcatBudgetReport.data} />
                </>
              )}
            </>
          )}
        </VStack>
      </Card>

      <SubcategoryLineItemsModal
        isOpen={!!selectedSubcategory}
        subcategory={selectedSubcategory}
        startDate={startDate}
        endDate={endDate}
        excludeTagIds={excludeTagIds}
        onClose={handleCloseSubcategoryModal}
      />
    </VStack>
  );
};
