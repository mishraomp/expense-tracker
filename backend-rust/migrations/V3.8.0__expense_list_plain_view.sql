-- The materialized view was rebuilt in full on every write. A plain view reads the same columns live.
DROP TRIGGER trg_expense_insert_refresh_mv ON expenses;
DROP TRIGGER trg_expense_update_refresh_mv ON expenses;
DROP TRIGGER trg_expense_delete_refresh_mv ON expenses;
DROP TRIGGER trg_expense_items_refresh_mv ON expense_items;
DROP TRIGGER trg_expense_tags_refresh_mv ON expense_tags;
DROP TRIGGER trg_attachments_refresh_mv ON attachments;
DROP TRIGGER trg_categories_refresh_mv ON categories;
DROP TRIGGER trg_subcategories_refresh_mv ON subcategories;
DROP TRIGGER trg_tags_refresh_mv ON tags;

DROP FUNCTION trigger_refresh_expense_list_mv();
DROP FUNCTION trigger_refresh_mv_on_attachment_change();
DROP FUNCTION trigger_refresh_mv_on_category_change();
DROP FUNCTION trigger_refresh_mv_on_subcategory_change();
DROP FUNCTION trigger_refresh_mv_on_tag_change();
DROP FUNCTION refresh_expense_list_mv();

DROP MATERIALIZED VIEW mv_expense_list;

CREATE VIEW mv_expense_list AS
SELECT
    -- Core expense fields
    e.id AS expense_id,
    e.user_id,
    e.category_id,
    e.subcategory_id,
    (e.amount + COALESCE(e.gst_amount, 0) + COALESCE(e.pst_amount, 0)) AS amount,
    e.date,
    e.description,
    e.source,
    e.status,
    e.merchant_name,
    e.created_at,
    e.updated_at,
    e.deleted_at,

    -- Tax fields
    e.gst_applicable,
    e.pst_applicable,
    e.gst_amount,
    e.pst_amount,

    -- Category fields (denormalized for fast filtering/display)
    c.name AS category_name,
    c.type AS category_type,
    c.color_code AS category_color,
    c.icon AS category_icon,

    -- Subcategory fields (denormalized)
    sc.name AS subcategory_name,

    -- Aggregated tags as JSON array for filtering and display
    COALESCE(
        (
            SELECT jsonb_agg(
                jsonb_build_object(
                    'id', t.id,
                    'name', t.name,
                    'colorCode', t.color_code
                )
                ORDER BY t.name
            )
            FROM expense_tags et
            INNER JOIN tags t ON et.tag_id = t.id
            WHERE et.expense_id = e.id
        ),
        '[]'::jsonb
    ) AS tags,

    -- Tag IDs as array for efficient filtering
    COALESCE(
        (
            SELECT array_agg(et.tag_id)
            FROM expense_tags et
            WHERE et.expense_id = e.id
        ),
        ARRAY[]::uuid[]
    ) AS tag_ids,

    -- Attachment count
    COALESCE(
        (
            SELECT COUNT(*)::int
            FROM attachments a
            WHERE a.linked_expense_id = e.id
              AND a.status = 'ACTIVE'
        ),
        0
    ) AS attachment_count,

    -- Item count
    COALESCE(
        (
            SELECT COUNT(*)::int
            FROM expense_items ei
            WHERE ei.expense_id = e.id
              AND ei.deleted_at IS NULL
        ),
        0
    ) AS item_count,

    -- Item names concatenated for text search
    COALESCE(
        (
            SELECT string_agg(ei.name, ' ')
            FROM expense_items ei
            WHERE ei.expense_id = e.id
              AND ei.deleted_at IS NULL
        ),
        ''
    ) AS item_names_text


FROM expenses e
LEFT JOIN categories c ON e.category_id = c.id
LEFT JOIN subcategories sc ON e.subcategory_id = sc.id
WHERE e.deleted_at IS NULL;
