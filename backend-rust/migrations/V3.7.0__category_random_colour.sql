-- Categories and subcategories always have a colour, like tags (V3.6.0). Subcategories had none.
ALTER TABLE subcategories ADD COLUMN color_code VARCHAR(7);

CREATE FUNCTION random_colour() RETURNS VARCHAR(7) AS $$
    SELECT (ARRAY[
        '#E53935', '#D81B60', '#8E24AA', '#5E35B1', '#3949AB', '#1E88E5', '#039BE5', '#00ACC1',
        '#00897B', '#43A047', '#7CB342', '#C0CA33', '#FDD835', '#FFB300', '#FB8C00', '#F4511E',
        '#8D6E63', '#78909C', '#EC407A', '#AB47BC', '#26A69A', '#66BB6A', '#FF7043', '#5C6BC0'
    ])[1 + floor(random() * 24)::int]::VARCHAR(7);
$$ LANGUAGE sql VOLATILE;

UPDATE categories SET color_code = random_colour() WHERE color_code IS NULL OR color_code = '';
UPDATE subcategories SET color_code = random_colour();

CREATE TRIGGER trg_categories_random_colour
    BEFORE INSERT ON categories
    FOR EACH ROW EXECUTE FUNCTION set_tag_random_colour();

CREATE TRIGGER trg_subcategories_random_colour
    BEFORE INSERT ON subcategories
    FOR EACH ROW EXECUTE FUNCTION set_tag_random_colour();
