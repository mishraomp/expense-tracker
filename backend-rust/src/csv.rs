//! Reads CSV with the rules of the `csv-parser` package and writes it like `json2csv`.

/// The cells of one row, with the quote rules of `csv-parser`.
fn cells(line: &[u8], next: Option<u8>) -> Vec<String> {
    let cell = |raw: &[u8]| {
        let raw = match raw {
            [b'"', inner @ .., b'"'] => inner,
            // A cell that is a single quote loses it on both sides.
            [b'"'] => &[],
            _ => raw,
        };
        let mut out = Vec::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            if raw[i] == b'"' && raw.get(i + 1) == Some(&b'"') {
                i += 1;
            }
            out.push(raw[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    let at = |i: usize| line.get(i).copied().or(if i == line.len() { next } else { None });
    let mut out = Vec::new();
    let (mut quoted, mut start, mut i) = (false, 0, 0);
    while i < line.len() {
        match line[i] {
            b'"' if !quoted || at(i + 1) == Some(b',') => quoted = !quoted,
            b'"' if line.get(i + 1) == Some(&b'"') => i += 1,
            b',' if !quoted => {
                out.push(cell(&line[start..i]));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < line.len() {
        out.push(cell(&line[start..]));
    }
    if line.last() == Some(&b',') {
        out.push(String::new());
    }
    out
}

/// A table takes much more memory than its text, so the size of both is limited.
/// Files at these limits were imported in a container with 100 MB.
const MAX_ROWS: usize = 20_000;
const MAX_CELLS: usize = 200_000;

pub fn check_size(rows: usize, cells: usize) -> Result<(), String> {
    if rows > MAX_ROWS || cells > MAX_CELLS {
        return Err(format!("The table is too large. The limit is {MAX_ROWS} rows and {MAX_CELLS} cells."));
    }
    Ok(())
}

/// A table with a header line. Header names are in lower case and trimmed.
#[derive(Default)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// A cell by column name. The last column with that name wins; a missing cell is empty.
    pub fn get(&self, row: usize, name: &str) -> &str {
        let cells = &self.rows[row];
        let found = self.headers.iter().zip(cells).rev().find(|(h, _)| *h == name);
        found.map_or("", |(_, cell)| cell)
    }
}

/// Fails if the table is larger than `check_size` accepts.
pub fn parse(text: &[u8]) -> Result<Table, String> {
    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut newline = b'\n';
    let (mut quoted, mut escaped, mut start) = (false, false, 0);
    let mut count = 0;
    let mut add = |from: usize, end: usize| -> Result<(), String> {
        let line = &text[from..end];
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        // This is before the cells are made: one line can have millions. The header is not a row.
        check_size(lines.len(), count + line.iter().filter(|c| **c == b',').count())?;
        let row = cells(line, text.get(from + line.len()).copied());
        count += row.len();
        lines.push(row);
        Ok(())
    };
    let mut in_header = true;
    for (i, &c) in text.iter().enumerate() {
        let next = text.get(i + 1);
        if c == b'"' {
            if !escaped && next == Some(&b'"') && i != 0 {
                escaped = true;
            } else if escaped {
                escaped = false;
            } else {
                quoted = !quoted;
            }
            continue;
        }
        if quoted {
            continue;
        }
        if in_header {
            // The header line decides which line end the file uses.
            match c {
                b'\n' => newline = b'\n',
                b'\r' if next != Some(&b'\n') => newline = b'\r',
                _ => {}
            }
        }
        if c == newline {
            add(start, i)?;
            in_header = false;
            start = i + 1;
        }
    }
    if start < text.len() && !escaped {
        add(start, text.len())?;
    }
    let mut lines = lines.into_iter();
    let headers = lines.next().unwrap_or_default();
    Ok(Table {
        headers: headers.iter().map(|h| crate::js::trim(&h.to_lowercase()).to_owned()).collect(),
        rows: lines.collect(),
    })
}

/// Quotes every value; rows are separated by `\n` and the last line has no line end.
pub fn write(headers: &[&str], rows: impl IntoIterator<Item = Vec<String>>) -> String {
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        cells.map(|c| format!("\"{}\"", c.replace('"', "\"\""))).collect::<Vec<_>>().join(",")
    };
    let mut out = line(&mut headers.iter().copied());
    for row in rows {
        out.push('\n');
        out.push_str(&line(&mut row.iter().map(String::as_str)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<String>> {
        parse(text.as_bytes()).unwrap().rows
    }

    #[test]
    fn reads_quotes_commas_and_line_breaks_inside_cells() {
        assert_eq!(rows("a,b,c\n\"x, y\",\"say \"\"hi\"\"\",\"1\n2\"\n"), [["x, y", "say \"hi\"", "1\n2"]]);
    }

    #[test]
    fn accepts_the_three_line_ends() {
        for end in ["\n", "\r\n", "\r"] {
            assert_eq!(rows(&["a,b", "1,2", "3,"].join(end)), [["1", "2"], ["3", ""]], "{end:?}");
        }
    }

    #[test]
    fn matches_headers_without_case_spaces_or_byte_order_mark() {
        let t = parse("\u{feff}Date , AMOUNT,amount\n1,2,3\n4".as_bytes()).unwrap();
        assert_eq!((t.get(0, "date"), t.get(0, "amount")), ("1", "3"));
        assert_eq!((t.get(1, "date"), t.get(1, "amount"), t.get(1, "nope")), ("4", "", ""));
    }

    #[test]
    fn an_empty_file_has_no_rows() {
        assert!(rows("").is_empty());
        assert!(rows("a,b\n").is_empty());
    }

    #[test]
    fn a_table_that_is_too_large_is_refused() {
        let table = |rows: usize| parse(format!("a\n{}", "1\n".repeat(rows)).as_bytes());
        assert_eq!(table(MAX_ROWS).unwrap().rows.len(), MAX_ROWS);
        assert!(table(MAX_ROWS + 1).is_err());
        assert!(parse(",".repeat(MAX_CELLS + 1).as_bytes()).is_err());
        assert!(parse(format!("{}\n", ",".repeat(999)).repeat(501).as_bytes()).is_err());
    }

    #[test]
    fn writes_quoted_cells() {
        let text = write(&["a", "b"], [vec!["x\"y".into(), String::new()]]);
        assert_eq!(text, "\"a\",\"b\"\n\"x\"\"y\",\"\"");
        assert_eq!(rows(&text), [["x\"y", ""]]);
    }
}
