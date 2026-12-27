//! Archivos CSV que se abren y se guardan con una hoja de cálculo.
//!
//! [`encode()`] escribe una tabla con la marca de orden de bytes de UTF-8 (sin ella, Excel en
//! Windows lee el archivo con la página de códigos local y estropea los acentos), el separador
//! indicado y saltos de línea `\r\n` (RFC 4180). Los campos que empiezan por `=`, `+`, `-`, `@`, un
//! tabulador o un retorno de carro llevan delante un apóstrofo, para que la hoja de cálculo no los
//! tome por una fórmula (alguien podría haber guardado `=HYPERLINK(...)` en un nombre).
//!
//! [`decode()`] lee lo mismo de vuelta, cada fila con la línea en la que empieza: detecta el
//! separador (`,` o `;`) en la primera línea que no está en blanco, admite campos entre comillas
//! con separadores, comillas dobladas y saltos de línea, ignora la marca de orden de bytes y las
//! filas sin texto, quita el apóstrofo que añade `encode()` y se detiene al pasar del número de
//! filas que se le indica.
//!
//! ```rust
//! use pagetop_catalog::csv;
//!
//! let rows = vec![vec!["code".to_string(), "name".to_string()], vec!["A".into(), "x; y".into()]];
//! let text = String::from_utf8(csv::encode(&rows, ';')).unwrap();
//! let read = csv::decode(&text, 1000).unwrap();
//! assert_eq!(read, vec![(1, rows[0].clone()), (2, rows[1].clone())]);
//! ```

const BOM: &str = "\u{FEFF}";
const EOL: &str = "\r\n";

// Caracteres con los que una hoja de cálculo empieza una fórmula.
fn looks_like_formula(field: &str) -> bool {
    field.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

/// Codifica las filas (la primera, normalmente, la cabecera) con el separador `separator`.
pub fn encode(rows: &[Vec<String>], separator: char) -> Vec<u8> {
    let mut out = String::from(BOM);
    for row in rows {
        for (i, field) in row.iter().enumerate() {
            if i > 0 {
                out.push(separator);
            }
            let guarded = looks_like_formula(field);
            let quoted = field.contains([separator, '"', '\n', '\r']);
            if quoted {
                out.push('"');
            }
            if guarded {
                out.push('\'');
            }
            out.push_str(&field.replace('"', "\"\""));
            if quoted {
                out.push('"');
            }
        }
        out.push_str(EOL);
    }
    out.into_bytes()
}

/// Error al leer un CSV.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum DecodeError {
    /// Unas comillas sin cerrar, desde la línea indicada.
    #[error("unclosed quotes in the CSV, starting at line {0}")]
    UnclosedQuotes(usize),
    /// Más filas de las admitidas.
    #[error("the CSV has more rows than admitted")]
    TooManyRows,
}

/// Lee las filas de `text`, cada una con la línea en la que empieza.
///
/// El separador es el de la primera línea que no está en blanco: `;` si lo tiene, si no `,`. Una
/// fila sin texto en ninguna celda (una línea en blanco, `;;` o sólo espacios) no se devuelve ni
/// cuenta. Las líneas son las del texto, separadas por `\n` o `\r\n`: una celda con saltos de línea
/// ocupa varias. Con más de `max_rows` filas, se detiene al pasar de ellas, sin leer el resto, y
/// devuelve [`DecodeError::TooManyRows`].
pub fn decode(text: &str, max_rows: usize) -> Result<Vec<(usize, Vec<String>)>, DecodeError> {
    let text = text.strip_prefix(BOM).unwrap_or(text);
    let first_line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    let separator = if first_line.contains(';') { ';' } else { ',' };

    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut line = 1;
    let mut row_line = 1;
    let mut quote_line = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if in_quotes => in_quotes = false,
            '"' if field.is_empty() => {
                in_quotes = true;
                quote_line = line;
            }
            '\n' if !in_quotes => {
                end_row(&mut rows, row_line, &mut row, &mut field, max_rows)?;
                line += 1;
                row_line = line;
            }
            '\r' if !in_quotes && chars.peek() == Some(&'\n') => {}
            c if c == separator && !in_quotes => row.push(unguard(std::mem::take(&mut field))),
            c => {
                if c == '\n' {
                    line += 1;
                }
                field.push(c);
            }
        }
    }
    if in_quotes {
        return Err(DecodeError::UnclosedQuotes(quote_line));
    }
    end_row(&mut rows, row_line, &mut row, &mut field, max_rows)?;
    Ok(rows)
}

// Termina la fila que empieza en la línea `line`. Una sin texto se descarta, y la que pasa de
// `max_rows` detiene la lectura.
fn end_row(
    rows: &mut Vec<(usize, Vec<String>)>,
    line: usize,
    row: &mut Vec<String>,
    field: &mut String,
    max_rows: usize,
) -> Result<(), DecodeError> {
    row.push(unguard(std::mem::take(field)));
    if row.iter().all(|field| field.trim().is_empty()) {
        row.clear();
    } else if rows.len() == max_rows {
        return Err(DecodeError::TooManyRows);
    } else {
        rows.push((line, std::mem::take(row)));
    }
    Ok(())
}

// Quita el apóstrofo que `encode()` pone delante de lo que parece una fórmula.
fn unguard(field: String) -> String {
    match field.strip_prefix('\'') {
        Some(rest) if looks_like_formula(rest) => rest.to_owned(),
        _ => field,
    }
}
