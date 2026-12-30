//! Puts the words that Tesseract found back together into lines and cells.

use crate::geometry::Rect;

/// A wider gap, in line heights, separates two cells of a table.
const CELL_GAP: f32 = 1.5;
/// The level of rows about a word; the others describe blocks and lines.
const WORD_LEVEL: &str = "5";
const COLUMNS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub text: String,
    /// In pixels of the picture before it was enlarged.
    pub area: Rect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub lines: Vec<Vec<Cell>>,
}

impl Reading {
    /// `tsv` is Tesseract's table of words in a picture enlarged by `zoom`.
    /// Words less certain than `min_confidence`, in percent, are left out.
    pub fn parse(tsv: &str, zoom: i32, min_confidence: f32) -> Self {
        let words: Vec<Word> = tsv
            .lines()
            .filter_map(|row| Word::parse(row, min_confidence))
            .collect();
        let lines = words
            .chunk_by(|a, b| a.line == b.line)
            .map(|words| to_cells(words, zoom))
            .collect();
        Self { lines }
    }

    /// Cells are separated by tabs, so a table can be pasted into a sheet.
    pub fn text(&self) -> String {
        let line = |cells: &Vec<Cell>| {
            let texts: Vec<&str> = cells.iter().map(|cell| cell.text.as_str()).collect();
            texts.join("\t")
        };
        self.lines.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Digits among Japanese text are where Tesseract is wrong most often.
pub fn has_doubtful_numbers(text: &str) -> bool {
    let is_digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    text.contains(is_japanese) && text.contains(is_digit)
}

/// Whether Japanese outweighs Latin letters, none of which has an accent, as
/// those of Vietnamese do.
pub fn is_mostly_japanese(text: &str) -> bool {
    let is_foreign = |c: &char| c.is_alphabetic() && !is_japanese(*c);
    let japanese = text.chars().filter(|&c| is_japanese(c)).count();
    let latin = text.chars().filter(is_foreign).count();
    japanese > latin && text.chars().filter(is_foreign).all(|c| c.is_ascii())
}

struct Word<'a> {
    /// The numbers of the block, the paragraph and the line.
    line: [&'a str; 3],
    area: Rect,
    text: &'a str,
}

impl<'a> Word<'a> {
    fn parse(row: &'a str, min_confidence: f32) -> Option<Self> {
        let columns: Vec<&str> = row.splitn(COLUMNS, '\t').collect();
        let &[
            level,
            _,
            block,
            paragraph,
            line,
            _,
            left,
            top,
            width,
            height,
            confidence,
            text,
        ] = columns.as_slice()
        else {
            return None;
        };
        let number = |text: &str| text.parse().ok().filter(|&n: &i32| n >= 0);
        let (left, top) = (number(left)?, number(top)?);
        let area = Rect::new(
            left,
            top,
            left.checked_add(number(width)?)?,
            top.checked_add(number(height)?)?,
        );
        let text = text.trim();
        let is_certain = confidence.parse::<f32>().ok()? >= min_confidence;
        (level == WORD_LEVEL && is_certain && !text.is_empty()).then_some(Self {
            line: [block, paragraph, line],
            area,
            text,
        })
    }
}

fn to_cells(words: &[Word], zoom: i32) -> Vec<Cell> {
    let height = words.iter().map(|w| w.area.height()).max().unwrap_or(0);
    let mut cells: Vec<Cell> = Vec::new();
    for word in words {
        match cells.last_mut() {
            Some(cell) if !is_new_cell(cell.area, word.area, height) => {
                if !(cell.text.ends_with(is_japanese) && word.text.starts_with(is_japanese)) {
                    cell.text.push(' ');
                }
                cell.text.push_str(word.text);
                cell.area = Rect::new(
                    cell.area.left.min(word.area.left),
                    cell.area.top.min(word.area.top),
                    cell.area.right.max(word.area.right),
                    cell.area.bottom.max(word.area.bottom),
                );
            }
            _ => cells.push(Cell {
                text: word.text.to_owned(),
                area: word.area,
            }),
        }
    }
    for cell in &mut cells {
        let round_up = |n: i32| n / zoom + i32::from(n % zoom != 0);
        cell.area = Rect::new(
            cell.area.left / zoom,
            cell.area.top / zoom,
            round_up(cell.area.right),
            round_up(cell.area.bottom),
        );
    }
    cells
}

fn is_new_cell(cell: Rect, word: Rect, line_height: i32) -> bool {
    (word.left - cell.right) as f32 > line_height as f32 * CELL_GAP
}

/// Kana, kanji, and the punctuation and full-width forms used with them.
fn is_japanese(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}')
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZOOM: i32 = 3;
    const LIMIT: f32 = 30.0;

    fn row(line: i32, left: i32, width: i32, conf: f32, text: &str) -> String {
        format!("5\t1\t1\t1\t{line}\t1\t{left}\t0\t{width}\t30\t{conf}\t{text}\n")
    }

    #[test]
    fn words_far_apart_become_cells() {
        let tsv = row(1, 0, 90, 96.0, "#1001")
            + &row(1, 300, 60, 96.0, "Hoàn")
            + &row(1, 372, 48, 96.0, "tất");
        let reading = Reading::parse(&tsv, ZOOM, LIMIT);
        assert_eq!(reading.text(), "#1001\tHoàn tất");
        assert_eq!(reading.lines[0][1].area, Rect::new(100, 0, 140, 10));
    }

    #[test]
    fn a_new_line_number_starts_a_new_line() {
        let tsv = row(1, 0, 90, 96.0, "one") + &row(2, 0, 90, 96.0, "two");
        assert_eq!(Reading::parse(&tsv, ZOOM, LIMIT).text(), "one\ntwo");
    }

    #[test]
    fn japanese_words_have_no_spaces_between_them() {
        let tsv = row(1, 0, 60, 96.0, "注文")
            + &row(1, 62, 60, 96.0, "番号")
            + &row(1, 126, 60, 96.0, "1002")
            + &row(1, 190, 30, 96.0, "の");
        assert_eq!(Reading::parse(&tsv, ZOOM, LIMIT).text(), "注文番号 1002 の");
    }

    #[test]
    fn uncertain_and_empty_words_are_dropped() {
        let noise = row(1, 0, 60, 29.9, "xx") + &row(1, 70, 60, 95.0, " ");
        assert!(Reading::parse(&noise, ZOOM, LIMIT).is_empty());
        let tsv = noise + &row(2, 0, 60, 30.0, "ok");
        assert_eq!(Reading::parse(&tsv, ZOOM, LIMIT).text(), "ok");
    }

    #[test]
    fn damaged_rows_are_skipped() {
        assert!(Reading::parse("", ZOOM, LIMIT).is_empty());
        let tsv = String::from("level\tpage_num\tblock_num\n5\t1\t1\n\n")
            + "5\t1\t1\t1\t1\t1\tx\t0\t9\t30\t96\tbad\n"
            + "5\t1\t1\t1\t1\t1\t2147483647\t0\t9\t30\t96\tbad\n"
            + "5\t1\t1\t1\t1\t1\t0\t0\t-9\t30\t96\tbad\n"
            + "4\t1\t1\t1\t1\t0\t0\t0\t9\t30\t-1\t\n"
            + &row(1, 0, 60, 96.0, "good");
        assert_eq!(Reading::parse(&tsv, ZOOM, LIMIT).text(), "good");
    }

    #[test]
    fn japanese_with_digits_is_doubtful() {
        assert!(has_doubtful_numbers("合計 12,490円"));
        for text in ["合計", "Total 12", "Tổng 12"] {
            assert!(!has_doubtful_numbers(text), "{text}");
        }
    }

    #[test]
    fn only_pictures_in_japanese_count_as_such() {
        // Misread cells look like Latin letters.
        for text in [
            "種類\t金額\nx58\t5,500F9\n東京駅まで",
            "ご注文は a@b.co まで。",
        ] {
            assert!(is_mostly_japanese(text), "{text}");
        }
        for text in [
            "",
            "12,490",
            "Total",
            "注文番号\tCustomer",
            "保存する設定画面\tLưu",
        ] {
            assert!(!is_mostly_japanese(text), "{text}");
        }
    }
}
