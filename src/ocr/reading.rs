//! Puts the words that Tesseract found back together into lines and cells.

use crate::geometry::Rect;

/// A wider gap, in line heights, separates two cells of a table.
const CELL_GAP: f32 = 1.5;
/// The level of rows about a word; the others describe blocks and lines.
const WORD_LEVEL: &str = "5";
const COLUMNS: usize = 12;
/// In percent. Pieces of photos and icons are read with less certainty.
const MIN_PIECE_CONFIDENCE: f32 = 10.0;
/// In percent. Below this, text without Japanese may be Japanese that was misread.
const CERTAIN: f32 = 80.0;
/// Short lines such as `fi` are misread as `Fi` with up to 92 percent.
const CERTAIN_SHORT: f32 = 95.0;
/// The same for numbers and signs. A higher one takes much longer in tables and
/// finds no more mistakes.
const CERTAIN_NUMBER: f32 = 85.0;
/// A piece is Japanese when more than this part of its letters is.
const JAPANESE_SHARE: f32 = 0.25;
/// Latin letters less certain than this may be Japanese that was misread, so
/// a Japanese reading wins even when it is less certain by the lead.
const CERTAIN_LATIN: f32 = 90.0;
const JAPANESE_LEAD: f32 = 10.0;
/// In pixels. Japanese below this height is often misread.
const SMALL_JAPANESE: i32 = 16;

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

    /// `rows` holds where each piece is and what it says.
    pub fn from_pieces(rows: &[Vec<(Rect, PieceText)>]) -> Self {
        let mut lines = Vec::new();
        for row in rows {
            let height = row.iter().map(|(area, _)| area.height()).max();
            let height = height.unwrap_or(0);
            let mut cells = Vec::new();
            for &(area, ref piece) in row {
                if !piece.text.is_empty() && piece.confidence >= MIN_PIECE_CONFIDENCE {
                    add_to_cells(&mut cells, &piece.text, area, height);
                }
            }
            if !cells.is_empty() {
                lines.push(cells);
            }
        }
        Self { lines }
    }

    /// Whether most of the Japanese is too small to be read well.
    pub fn has_small_japanese(&self) -> bool {
        let japanese = |cell: &&Cell| cell.text.contains(is_japanese);
        let cells = self.lines.iter().flatten().filter(japanese);
        let mut heights: Vec<i32> = cells.map(|cell| cell.area.height()).collect();
        heights.sort_unstable();
        let middle = heights.get(heights.len() / 2);
        middle.is_some_and(|&height| height < SMALL_JAPANESE)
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

/// What a piece of a picture says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PieceText {
    pub text: String,
    /// In percent, the average of all letters.
    pub confidence: f32,
}

impl PieceText {
    /// Reads `tsv` of a sheet of pieces, enlarged by `zoom`. `places` tells where
    /// each piece is on it.
    pub fn parse(tsv: &str, zoom: i32, places: &[Rect]) -> Vec<Self> {
        let mut pieces = vec![Self::default(); places.len()];
        let mut letters = vec![0.0; places.len()];
        for word in tsv.lines().filter_map(|row| Word::parse(row, 0.0)) {
            let middle = word.area.center();
            let (x, y) = (middle.x / zoom, middle.y / zoom);
            let distance = |&i: &usize| {
                let place = places[i];
                let beside = (place.left - x).max(x - place.right).max(0);
                (place.center().y - y).abs() + beside
            };
            let Some(i) = (0..places.len()).min_by_key(distance) else {
                break;
            };
            let count = word.text.chars().count() as f32;
            add_text(&mut pieces[i].text, word.text);
            pieces[i].confidence += word.confidence * count;
            letters[i] += count;
        }
        for (piece, letters) in pieces.iter_mut().zip(letters) {
            piece.confidence /= f32::max(letters, 1.0);
        }
        pieces
    }

    /// Whether it is worth reading again word by word.
    pub fn may_be_japanese(&self) -> bool {
        self.text.contains(is_japanese) || self.confidence < CERTAIN
    }

    /// Whether a short line needs no second reading.
    pub fn is_certain(&self) -> bool {
        let certain = if self.has_few_letters() {
            CERTAIN_NUMBER
        } else {
            CERTAIN_SHORT
        };
        self.confidence >= certain
    }

    /// Takes over another reading of the same piece if that is more certain.
    pub fn improve(&mut self, again: Self) {
        if !again.text.is_empty() && again.confidence > self.confidence {
            *self = again;
        }
    }

    /// Whether this may be signs such as `;;`, which are misread as digits or as a
    /// few letters.
    pub fn may_be_signs(&self) -> bool {
        self.has_few_letters() && self.confidence < CERTAIN
    }

    fn has_few_letters(&self) -> bool {
        let letters = self.text.chars().filter(|c| c.is_alphabetic()).count();
        let all = self.text.chars().filter(|c| !c.is_whitespace()).count();
        letters * 2 <= all
    }

    /// The likelier one of `self`, read with all languages, and `japanese`, read
    /// with only that.
    pub fn or_japanese(self, japanese: Self) -> Self {
        let may_be_misread = self.text.is_ascii()
            && self.confidence < CERTAIN_LATIN
            && japanese.text.contains(is_japanese);
        let lead = if may_be_misread { JAPANESE_LEAD } else { 0.0 };
        if japanese.confidence + lead >= self.confidence {
            japanese
        } else {
            self
        }
    }
}

/// Whether the words of a piece are Japanese. Signs in other text are sometimes
/// taken for a few Japanese letters.
pub fn are_japanese(words: &[PieceText]) -> bool {
    let letters = || words.iter().flat_map(|word| word.text.chars());
    let japanese = letters().filter(|&c| is_japanese(c)).count();
    let all = letters().filter(|c| c.is_alphabetic()).count();
    japanese as f32 > all as f32 * JAPANESE_SHARE
}

struct Word<'a> {
    /// The numbers of the block, the paragraph and the line.
    line: [&'a str; 3],
    area: Rect,
    confidence: f32,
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
        let confidence = confidence.parse().ok()?;
        let is_certain = confidence >= min_confidence;
        (level == WORD_LEVEL && is_certain && !text.is_empty()).then_some(Self {
            line: [block, paragraph, line],
            area,
            confidence,
            text,
        })
    }
}

fn to_cells(words: &[Word], zoom: i32) -> Vec<Cell> {
    let height = words.iter().map(|w| w.area.height()).max().unwrap_or(0);
    let mut cells: Vec<Cell> = Vec::new();
    for word in words {
        add_to_cells(&mut cells, word.text, word.area, height);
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

/// Continues the last cell, or starts a new one after a wide gap.
fn add_to_cells(cells: &mut Vec<Cell>, text: &str, area: Rect, line_height: i32) {
    match cells.last_mut() {
        Some(cell) if !is_new_cell(cell.area, area, line_height) => {
            add_text(&mut cell.text, text);
            cell.area = cell.area.cover(&area);
        }
        _ => cells.push(Cell {
            text: text.to_owned(),
            area,
        }),
    }
}

/// Japanese has no spaces between words.
fn add_text(text: &mut String, more: &str) {
    if !text.is_empty() && !(text.ends_with(is_japanese) && more.starts_with(is_japanese)) {
        text.push(' ');
    }
    text.push_str(more);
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
    fn words_go_to_the_piece_they_are_on() {
        let word = |top: i32, conf: f32, text: &str| {
            format!("5\t1\t1\t1\t1\t1\t0\t{top}\t60\t30\t{conf}\t{text}\n")
        };
        let places = [
            Rect::new(10, 8, 60, 20),
            Rect::new(10, 28, 60, 40),
            Rect::new(10, 48, 60, 60),
        ];
        let tsv = word(27, 90.0, "72.6") + &word(27, 60.0, "万円") + &word(147, 80.0, "ok");
        let pieces = PieceText::parse(&tsv, ZOOM, &places);
        assert_eq!(pieces[0].text, "72.6 万円");
        assert!((pieces[0].confidence - 80.0).abs() < 0.01);
        assert_eq!(pieces[1], PieceText::default());
        assert_eq!(pieces[2].text, "ok");
        assert!(PieceText::parse(&tsv, ZOOM, &[]).is_empty());
    }

    fn piece(text: &str, confidence: f32) -> PieceText {
        PieceText {
            text: text.into(),
            confidence,
        }
    }

    #[test]
    fn pieces_close_to_each_other_share_a_cell() {
        let at = |left: i32| Rect::new(left, 0, left + 40, 10);
        let rows = [
            vec![
                (at(0), piece("本体", 90.0)),
                (at(50), piece("価格", 90.0)),
                (at(200), piece("72.6", 90.0)),
            ],
            vec![(at(0), piece("~", 9.0))],
            vec![(at(0), piece("end", 10.0))],
        ];
        let reading = Reading::from_pieces(&rows);
        assert_eq!(reading.text(), "本体価格\t72.6\nend");
        assert_eq!(reading.lines[0][0].area, Rect::new(0, 0, 90, 10));
    }

    #[test]
    fn a_few_japanese_letters_do_not_make_a_piece_japanese() {
        let words = |text: &str| -> Vec<PieceText> {
            text.split(' ').map(|word| piece(word, 50.0)).collect()
        };
        for text in ["本体価格 72.6 万円", "YZF-R3 ヤマハ"] {
            assert!(are_japanese(&words(text)), "{text}");
        }
        for text in ["", "72.6", "docker exec moto_gateway test - 千 "] {
            assert!(!are_japanese(&words(text)), "{text}");
        }
        assert!(piece("Total 千", 95.0).may_be_japanese());
        assert!(piece("Hee", 50.0).may_be_japanese());
        assert!(!piece("Total", 95.0).may_be_japanese());
    }

    #[test]
    fn uncertain_text_with_few_letters_may_be_signs() {
        for text in ["", "\"\") 33", ")z", "T1) 77"] {
            assert!(piece(text, 60.0).may_be_signs(), "{text}");
            assert!(!piece(text, 95.0).may_be_signs(), "{text}");
        }
        assert!(!piece("esac", 60.0).may_be_signs());
    }

    #[test]
    fn letters_are_read_again_sooner_than_numbers() {
        assert!(!piece("Fi", 92.0).is_certain());
        assert!(piece("fi", 95.0).is_certain());
        assert!(!piece("9282", 84.0).is_certain());
        assert!(piece("3282", 85.0).is_certain());
        assert!(!piece("", 0.0).is_certain());
    }

    #[test]
    fn only_a_more_certain_reading_improves_a_piece() {
        let improved = |again: (&str, f32)| {
            let mut first = piece("Fi", 90.0);
            first.improve(piece(again.0, again.1));
            first.text
        };
        assert_eq!(improved(("fi", 96.0)), "fi");
        assert_eq!(improved(("H", 60.0)), "Fi");
        assert_eq!(improved(("", 99.0)), "Fi");
    }

    #[test]
    fn the_likelier_reading_of_a_piece_wins() {
        let chosen = |all: (&str, f32), japanese: (&str, f32)| {
            let japanese = piece(japanese.0, japanese.1);
            piece(all.0, all.1).or_japanese(japanese).text
        };
        assert_eq!(chosen(("Total", 95.0), ("T0ta1", 60.0)), "Total");
        assert_eq!(chosen(("Hee", 50.0), ("諸経費", 70.0)), "諸経費");
        // Uncertain Latin letters need a clear lead, certain ones do not.
        assert_eq!(chosen(("725 AR", 88.0), ("725 万円", 80.0)), "725 万円");
        assert_eq!(chosen(("725 AR", 88.0), ("725 万円", 70.0)), "725 AR");
        assert_eq!(chosen(("BRP", 96.0), ("グ BRP", 90.0)), "BRP");
        // Accents are not a misread of Japanese.
        assert_eq!(chosen(("Tổng", 80.0), ("丁の", 75.0)), "Tổng");
    }

    #[test]
    fn only_small_japanese_is_reported() {
        let reading = |cells: &[(&str, i32)]| Reading {
            lines: cells
                .iter()
                .map(|&(text, height)| {
                    vec![Cell {
                        text: text.into(),
                        area: Rect::new(0, 0, 50, height),
                    }]
                })
                .collect(),
        };
        let small = SMALL_JAPANESE - 1;
        assert!(reading(&[("本体価格", small), ("Total", 40)]).has_small_japanese());
        assert!(!reading(&[("本体価格", SMALL_JAPANESE), ("Total", 9)]).has_small_japanese());
        // A single small label does not count.
        let mixed = [("本体価格", small), ("諸経費", 30), ("還元", 30)];
        assert!(!reading(&mixed).has_small_japanese());
        assert!(!reading(&[("Total", 9)]).has_small_japanese());
        assert!(!Reading::default().has_small_japanese());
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
