use pagetop_catalog::csv::{DecodeError, decode, encode};

// CSV files written for a spreadsheet and read back, as the catalog exports and imports them.

fn rows(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| r.iter().map(|f| (*f).to_owned()).collect())
        .collect()
}

#[test]
fn plain_fields_round_trip() {
    let data = rows(&[&["code", "name"], &["A", "Alpha"], &["B", ""]]);
    let text = String::from_utf8(encode(&data, ',')).unwrap();
    assert_eq!(text, "\u{FEFF}code,name\r\nA,Alpha\r\nB,\r\n");
    assert_eq!(decode(&text).unwrap(), data);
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
        assert_eq!(decode(&text).unwrap(), data, "{separator}");
    }
}

#[test]
fn formulas_are_neutralised_and_restored() {
    let data = rows(&[&["name"], &["=HYPERLINK(\"x\")"], &["-5"], &["'quoted"]]);
    let text = String::from_utf8(encode(&data, ';')).unwrap();
    assert!(text.contains("'=HYPERLINK"));
    assert!(text.contains("'-5"));
    assert_eq!(decode(&text).unwrap(), data);
}

#[test]
fn the_separator_comes_from_the_header() {
    assert_eq!(
        decode("a;b\r\n1,5;2\r\n").unwrap(),
        rows(&[&["a", "b"], &["1,5", "2"]])
    );
    assert_eq!(
        decode("a,b\n1;5,2\n").unwrap(),
        rows(&[&["a", "b"], &["1;5", "2"]])
    );
}

#[test]
fn blank_lines_are_skipped_and_unclosed_quotes_fail() {
    assert_eq!(decode("a\n\nb\n").unwrap(), rows(&[&["a"], &["b"]]));
    assert_eq!(decode("a\nb\n\"open\nmore"), Err(DecodeError(3)));
}
