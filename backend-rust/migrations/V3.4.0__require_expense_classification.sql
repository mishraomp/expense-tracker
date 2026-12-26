-- Every new expense needs a matching subcategory, a description and at least one tag.
--
-- Rows that already existed without them are left alone: they can still be updated
-- and soft-deleted. What is blocked is creating an incomplete expense, or removing
-- one of these values from a live expense. This is why these are triggers and not
-- NOT NULL or CHECK constraints, which would fail on every update of an old row.

-- Subcategory and description -------------------------------------------------

CREATE OR REPLACE FUNCTION check_expense_classification() RETURNS TRIGGER AS $$
DECLARE
    subcategory_removed BOOLEAN := FALSE;
    description_removed BOOLEAN := FALSE;
    classification_changed BOOLEAN := FALSE;
BEGIN
    IF TG_OP = 'INSERT' THEN
        subcategory_removed := NEW.subcategory_id IS NULL;
        description_removed := COALESCE(NEW.description, '') !~ '\S';
        classification_changed := TRUE;
    ELSIF NEW.deleted_at IS NULL THEN
        subcategory_removed := OLD.subcategory_id IS NOT NULL AND NEW.subcategory_id IS NULL;
        description_removed := COALESCE(OLD.description, '') ~ '\S'
            AND COALESCE(NEW.description, '') !~ '\S';
        classification_changed := NEW.subcategory_id IS DISTINCT FROM OLD.subcategory_id
            OR NEW.category_id IS DISTINCT FROM OLD.category_id;
    END IF;

    IF subcategory_removed THEN
        RAISE EXCEPTION 'An expense needs a subcategory'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'expense_subcategory_required';
    END IF;

    IF description_removed THEN
        RAISE EXCEPTION 'An expense needs a description'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'expense_description_required';
    END IF;

    IF classification_changed AND NEW.subcategory_id IS NOT NULL AND NOT EXISTS (
        SELECT 1 FROM subcategories s
        WHERE s.id = NEW.subcategory_id AND s.category_id = NEW.category_id
    ) THEN
        RAISE EXCEPTION 'The subcategory does not belong to the expense category'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'expense_subcategory_matches_category';
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_expense_classification
    BEFORE INSERT OR UPDATE ON expenses
    FOR EACH ROW EXECUTE FUNCTION check_expense_classification();

-- Tags ------------------------------------------------------------------------
-- Tags live in expense_tags, so these checks run at commit time: the expense and
-- its tags can be written by separate statements in one transaction, and a
-- tag set can be replaced by deleting and inserting.

CREATE OR REPLACE FUNCTION check_new_expense_has_tag() RETURNS TRIGGER AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM expenses e WHERE e.id = NEW.id AND e.deleted_at IS NULL)
       AND NOT EXISTS (SELECT 1 FROM expense_tags t WHERE t.expense_id = NEW.id) THEN
        RAISE EXCEPTION 'An expense needs at least one tag'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'expense_tag_required';
    END IF;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE CONSTRAINT TRIGGER trg_expense_requires_tag
    AFTER INSERT ON expenses
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_new_expense_has_tag();

CREATE OR REPLACE FUNCTION check_expense_keeps_a_tag() RETURNS TRIGGER AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM expenses e WHERE e.id = OLD.expense_id AND e.deleted_at IS NULL)
       AND NOT EXISTS (SELECT 1 FROM expense_tags t WHERE t.expense_id = OLD.expense_id) THEN
        RAISE EXCEPTION 'An expense needs at least one tag'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'expense_tag_required';
    END IF;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE CONSTRAINT TRIGGER trg_expense_keeps_a_tag
    AFTER DELETE OR UPDATE ON expense_tags
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION check_expense_keeps_a_tag();
