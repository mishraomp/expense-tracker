-- A tag made without a colour gets a random one, whichever code path inserts it.
CREATE FUNCTION set_tag_random_colour() RETURNS TRIGGER AS $$
BEGIN
    IF NEW.color_code IS NULL OR NEW.color_code = '' THEN
        NEW.color_code := (ARRAY[
            '#E53935', '#D81B60', '#8E24AA', '#5E35B1', '#3949AB', '#1E88E5', '#039BE5', '#00ACC1',
            '#00897B', '#43A047', '#7CB342', '#C0CA33', '#FDD835', '#FFB300', '#FB8C00', '#F4511E',
            '#8D6E63', '#78909C', '#EC407A', '#AB47BC', '#26A69A', '#66BB6A', '#FF7043', '#5C6BC0'
        ])[1 + floor(random() * 24)::int];
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_tags_random_colour
    BEFORE INSERT ON tags
    FOR EACH ROW EXECUTE FUNCTION set_tag_random_colour();
