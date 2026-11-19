use std::io::Cursor;

use csv::{Reader, ReaderBuilder, StringRecord};

use crate::escape_into;

pub(crate) const INPUT_LIMIT: usize = 4 << 20;
const ROW_LIMIT: usize = 2_000;
/// Most cells in the table. WebKit needs a few KB per table cell, so a
/// wide table stops after fewer rows.
const CELL_LIMIT: usize = 20_000;
const COLUMN_LIMIT: usize = 128;
const FIELD_LIMIT: usize = 512;
const PART_ROWS: usize = 64;
const PART_HTML: usize = 32 << 10;

pub(crate) struct Stream {
    reader: Reader<Cursor<String>>,
    record: StringRecord,
    /// The file was cut at `INPUT_LIMIT`.
    cut: bool,
    /// Where the text ends inside a row that the cut made partial.
    partial_end: Option<u64>,
    rows: usize,
    cells: usize,
    omitted_rows: bool,
    cut_fields: bool,
}

impl Stream {
    pub(crate) fn new(text: String, delimiter: u8, cut: bool) -> Self {
        // The row at the cut is not complete, unless the cut falls just
        // after a line end. The reader finds rows (quoted line ends, CR).
        let partial_end = cut.then_some(text.len() as u64).filter(|_| !text.ends_with(['\n', '\r']));
        let reader =
            ReaderBuilder::new().delimiter(delimiter).has_headers(false).flexible(true).from_reader(Cursor::new(text));
        Self {
            reader,
            record: StringRecord::new(),
            cut,
            partial_end,
            rows: 0,
            cells: 0,
            omitted_rows: false,
            cut_fields: false,
        }
    }

    pub(crate) fn next(&mut self, out: &mut String) -> bool {
        let (start_row, start_len) = (self.rows, out.len());
        while !self.omitted_rows
            && self.rows - start_row < PART_ROWS
            && out.len() - start_len < PART_HTML
            && self.reader.read_record(&mut self.record).unwrap_or(false)
        {
            let cells = self.record.len().min(COLUMN_LIMIT);
            let partial = self.partial_end.is_some_and(|end| self.reader.position().byte() >= end);
            if partial || self.rows == ROW_LIMIT || (self.rows > 0 && self.cells + cells > CELL_LIMIT) {
                self.omitted_rows = true;
                break;
            }
            self.rows += 1;
            self.cells += cells;
            out.push_str("<tr>");
            self.cut_fields |= self.record.len() > COLUMN_LIMIT;
            for field in self.record.iter().take(COLUMN_LIMIT) {
                let end = field.floor_char_boundary(FIELD_LIMIT);
                let number = end == field.len() && field.trim().parse::<f64>().is_ok_and(f64::is_finite);
                out.push_str(if number { r#"<td class="number">"# } else { "<td>" });
                escape_into(out, &field[..end]);
                if end < field.len() {
                    out.push('…');
                    self.cut_fields = true;
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>\n");
        }
        self.rows > start_row
    }

    pub(crate) fn note(&self) -> Option<String> {
        let mut note = String::new();
        if self.omitted_rows || self.cut {
            note = format!("Showing the first {} rows.", self.rows);
        }
        if self.cut_fields {
            if !note.is_empty() {
                note.push(' ');
            }
            note.push_str("Some fields or columns were cut.");
        }
        (!note.is_empty()).then_some(note)
    }
}
