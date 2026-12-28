-- Left-prefix duplicates of another index on the same table.
DROP INDEX idx_expense_tags_expense_id;
DROP INDEX idx_expense_item_tags_expense_item_id;
DROP INDEX idx_expenses_user_id;
DROP INDEX idx_incomes_user_id;
DROP INDEX idx_subcategories_category_id;
DROP INDEX idx_financial_connections_user_id;

-- No query filters on these columns.
DROP INDEX idx_expenses_gst_applicable;
DROP INDEX idx_expenses_pst_applicable;
DROP INDEX idx_expenses_gst_amount;
DROP INDEX idx_expenses_pst_amount;
DROP INDEX idx_expenses_tax_composite;
DROP INDEX idx_expense_items_gst_applicable;
DROP INDEX idx_expense_items_pst_applicable;
DROP INDEX idx_expense_items_gst_amount;
DROP INDEX idx_expense_items_pst_amount;
DROP INDEX idx_expense_items_tax_composite;
DROP INDEX idx_expense_items_name_search;
