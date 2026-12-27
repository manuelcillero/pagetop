use pagetop_catalog::csv::{DecodeError, decode, encode};

// CSV files written for a spreadsheet and read back, as the catalog exports and imports them.

// Enough rows for any text of these tests.
const MAX: usize = 100;

fn rows(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| r.iter().map(|f| (*f).to_owned()).collect())
        .collect()
}

// The rows read from `text`, without their lines.
fn fields(text: &str) -> Vec<Vec<String>> {
    decode(text, MAX)
        .unwrap()
        .into_iter()
        .map(|(_, fields)| fields)
        .collect()
}

// The line of each row read from `text`.
fn lines(text: &str) -> Vec<usize> {
    decode(text, MAX)
        .unwrap()
        .into_iter()
        .map(|(line, _)| line)
        .collect()
}

#[test]
fn plain_fields_round_trip() {
    let data = rows(&[&["code", "name"], &["A", "Alpha"], &["B", ""]]);
    let text = String::from_utf8(encode(&data, ',')).unwrap();
    assert_eq!(text, "\u{FEFF}code,name\r\nA,Alpha\r\nB,\r\n");
    assert_eq!(fields(&text), data);
    assert_eq!(lines(&text), [1, 2, 3]);
}

#[test]
fn special_fields_are_quoted_and_round_trip() {
    let data = rows(&[
        &["code", "name"],
        &["A", "semi; colon"],
        &["B", "say \"hi\""],
        &["C", "two\nlines"],
    ]);
    for separator in [';', ','] {
        let text = String::from_utf8(encode(&data, separator)).unwrap();
        assert_eq!(fields(&text), data, "{separator}");
    }
}

#[test]
fn formulas_are_neutralised_and_restored() {
    let data = rows(&[&["name"], &["=HYPERLINK(\"x\")"], &["-5"], &["'quoted"]]);
    let text = String::from_utf8(encode(&data, ';')).unwrap();
    assert!(text.contains("'=HYPERLINK"));
    assert!(text.contains("'-5"));
    assert_eq!(fields(&text), data);
}

#[test]
fn the_separator_comes_from_the_header() {
    assert_eq!(
        fields("a;b\r\n1,5;2\r\n"),
        rows(&[&["a", "b"], &["1,5", "2"]])
    );
    assert_eq!(fields("a,b\n1;5,2\n"), rows(&[&["a", "b"], &["1;5", "2"]]));
    // From its first line that is not blank, also after blank lines.
    assert_eq!(
        fields("\n  \r\na;b\n1,5;2\n"),
        rows(&[&["a", "b"], &["1,5", "2"]])
    );
}

#[test]
fn rows_without_text_are_skipped_and_unclosed_quotes_fail() {
    assert_eq!(fields("a\n\nb\n"), rows(&[&["a"], &["b"]]));
    // Nor are rows of empty cells, as a spreadsheet saves them, or of blank spaces.
    assert_eq!(
        fields("a;b\n;\n 1 ;\n \t;\"\"\n;2\n"),
        rows(&[&["a", "b"], &[" 1 ", ""], &["", "2"]])
    );
    assert_eq!(fields(" \n;;\n"), Vec::<Vec<String>>::new());
    assert_eq!(
        decode("a\nb\n\"open\nmore", MAX),
        Err(DecodeError::UnclosedQuotes(3))
    );
}

#[test]
fn each_row_has_the_line_where_it_starts() {
    // After blank lines, and after a cell of several lines, also with `\r\n`.
    assert_eq!(lines("\n\na;b\n\n1;\"x\ny\"\n2;z\n"), [3, 5, 7]);
    assert_eq!(lines("a;b\r\n\r\n1;\"x\r\ny\"\r\n2;z"), [1, 3, 5]);
    assert_eq!(
        decode("a\n\"x\ny\"\n\"open\nmore", MAX),
        Err(DecodeError::UnclosedQuotes(4))
    );
}

#[test]
fn reading_stops_past_the_rows_admitted() {
    assert_eq!(decode("a\nb\nc\n", 3).map(|r| r.len()), Ok(3));
    assert_eq!(decode("a\nb\nc\nd\n", 3), Err(DecodeError::TooManyRows));
    // Also the last row, without a line break after it.
    assert_eq!(decode("a\nb\nc", 3).map(|r| r.len()), Ok(3));
    assert_eq!(decode("a\nb\nc\nd", 3), Err(DecodeError::TooManyRows));
    // Rows without text do not count.
    assert_eq!(decode("a\n\nb\n,\nc\n\n", 3).map(|r| r.len()), Ok(3));
    // It stops there, without reading the rest of the text.
    assert_eq!(
        decode("a\nb\nc\nd\n\"open", 3),
        Err(DecodeError::TooManyRows)
    );
    assert_eq!(decode("a\n", 0), Err(DecodeError::TooManyRows));
    assert_eq!(decode("\n", 0), Ok(Vec::new()));
}
