//! Runs Tesseract on one picture.

use std::ffi::OsStr;
use std::iter;
use std::path::Path;
use std::slice;
use std::thread;

use super::Language;
use super::pieces::{self, Grey, Piece};
use super::prepare::{Prepared, is_too_large, prepare, prepare_grey, to_grey};
use super::reading::{PieceText, Reading, are_japanese, is_mostly_japanese};
use crate::config::behavior::{READING_TIMEOUT, SHEETS_AT_ONCE};
use crate::geometry::Rect;
use crate::image::Image;
use crate::platform::sandbox;
use crate::task::IsWanted;

const EXE: &str = "tesseract.exe";
/// With more short pieces than this, as in tables, several share a longer line, so
/// that it is not read for each of them. Signs in code are read better alone.
const MANY_SHORT: usize = 100;
const SHORT_IN_ROW: usize = 4;
/// In percent. Pictures without text give a few words below this.
const MIN_CONFIDENCE: f32 = 30.0;
/// Japanese read on its own is less certain, but more often right.
const MIN_CONFIDENCE_JAPANESE: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    TooLarge,
    /// The engine is missing, blocked, too slow, or cannot read the picture.
    Engine,
}

/// `folder` holds the engine and the data of all `languages`. Stops early, with a
/// failure, once `is_wanted` says no.
pub fn read(
    folder: &Path,
    image: &Image,
    languages: &[Language],
    is_wanted: &IsWanted<'_>,
) -> Result<Reading, Failure> {
    if is_too_large(image) {
        return Err(Failure::TooLarge);
    }
    let mut grey = to_grey(image);
    let rows = pieces::find(&mut grey);
    let reader = Reader {
        folder,
        grey: &grey,
        languages,
        is_wanted,
    };
    let reading = reader.read_pieces(rows)?;
    if !reading.is_empty() {
        return Ok(reading);
    }
    // Text that is faint or on a photo does not stand out as pieces.
    reader.read_whole(image)
}

struct Reader<'a> {
    folder: &'a Path,
    grey: &'a Grey,
    languages: &'a [Language],
    is_wanted: &'a IsWanted<'a>,
}

impl Reader<'_> {
    /// Reads whole lines first, as short words are misread on their own. Only those
    /// that may be Japanese are read again word by word, to keep columns apart.
    /// The first result is still good when reading again fails.
    fn read_pieces(&self, rows: Vec<Vec<Piece>>) -> Result<Reading, Failure> {
        let areas: Vec<Rect> = rows.iter().flatten().map(|piece| piece.area).collect();
        let mut lines = self.read_areas(&areas, self.languages)?;
        // Next to Japanese, even Latin letters that seem certain may be misread.
        let has_japanese = lines.iter().any(|line| are_japanese(slice::from_ref(line)));
        if !has_japanese {
            let _ = self.read_short(&areas, &mut lines);
        }
        let is_read_again = |line: &PieceText| {
            let may_be_japanese = line.may_be_japanese() && !line.may_be_signs();
            self.languages.contains(&Language::Japanese) && (has_japanese || may_be_japanese)
        };
        let again = rows.iter().flatten().zip(&lines);
        let again = again.filter(|(_, line)| is_read_again(line));
        let parts: Vec<Rect> = again.flat_map(|(piece, _)| piece.parts.clone()).collect();
        let mut words = self.read_words(&parts).unwrap_or_default().into_iter();

        let mut lines = lines.into_iter();
        let mut read_rows = Vec::new();
        for row in rows {
            let mut read_row = Vec::new();
            for (piece, line) in row.into_iter().zip(lines.by_ref()) {
                if is_read_again(&line) {
                    let words: Vec<PieceText> = words.by_ref().take(piece.parts.len()).collect();
                    if are_japanese(&words) {
                        read_row.extend(piece.parts.into_iter().zip(words));
                        continue;
                    }
                }
                read_row.push((piece.area, line));
            }
            read_rows.push(read_row);
        }
        Ok(Reading::from_pieces(&read_rows))
    }

    /// Reads short lines such as `fi` and `;;` again beside the longer lines around
    /// them, as nothing in them tells how big they are.
    fn read_short(&self, areas: &[Rect], lines: &mut [PieceText]) -> Result<(), Failure> {
        let mut short = Vec::new();
        for (i, _) in lines.iter().enumerate().filter(|(_, l)| !l.is_certain()) {
            short.extend(pieces::company(areas, i).map(|company| (company, i)));
        }
        short.sort_unstable();
        let in_row = if short.len() > MANY_SHORT {
            SHORT_IN_ROW
        } else {
            1
        };
        let groups = short.chunk_by(|a, b| a.0 == b.0);
        let groups: Vec<_> = groups.flat_map(|group| group.chunks(in_row)).collect();
        let row = |group: &&[(usize, usize)]| {
            let short = group.iter().map(|&(_, i)| i);
            let all = iter::once(group[0].0).chain(short);
            all.map(|i| areas[i]).collect()
        };
        let rows: Vec<Vec<Rect>> = groups.iter().map(row).collect();
        let mut readings = self.read_sheets(&rows, self.languages)?.into_iter();
        for group in groups {
            let short = readings.by_ref().skip(1).take(group.len());
            for (&(_, i), reading) in group.iter().zip(short) {
                lines[i].improve(reading);
            }
        }
        Ok(())
    }

    /// The other languages take short Japanese words for Latin letters, so these are
    /// read with only Japanese as well.
    fn read_words(&self, areas: &[Rect]) -> Result<Vec<PieceText>, Failure> {
        if self.languages.len() == 1 {
            return self.read_areas(areas, self.languages);
        }
        let (all, japanese) = thread::scope(|scope| {
            let japanese = scope.spawn(|| self.read_areas(areas, &[Language::Japanese]));
            (self.read_areas(areas, self.languages), japanese.join())
        });
        let all = all?;
        Ok(match japanese {
            Ok(Ok(japanese)) => {
                let pairs = all.into_iter().zip(japanese);
                pairs
                    .map(|(all, japanese)| all.or_japanese(japanese))
                    .collect()
            }
            // The first result is still good when this one fails.
            _ => all,
        })
    }

    /// What each of `areas` says.
    fn read_areas(
        &self,
        areas: &[Rect],
        languages: &[Language],
    ) -> Result<Vec<PieceText>, Failure> {
        let rows: Vec<Vec<Rect>> = areas.iter().map(|area| vec![*area]).collect();
        self.read_sheets(&rows, languages)
    }

    /// The same for areas of which some are shown beside each other.
    fn read_sheets(
        &self,
        rows: &[Vec<Rect>],
        languages: &[Language],
    ) -> Result<Vec<PieceText>, Failure> {
        let read = |group: &[Vec<Rect>]| {
            let (sheet, places) = pieces::sheet(self.grey, group);
            let prepared = prepare_grey(&sheet).ok_or(Failure::TooLarge)?;
            let tsv = run(self.folder, &prepared, languages)?;
            Ok(PieceText::parse(&tsv, prepared.zoom, &places))
        };
        let mut texts = Vec::new();
        for groups in pieces::groups(rows).chunks(SHEETS_AT_ONCE) {
            if !(self.is_wanted)() {
                return Err(Failure::Engine);
            }
            let results: Vec<_> = thread::scope(|scope| {
                let threads: Vec<_> = groups
                    .iter()
                    .map(|group| scope.spawn(|| read(group)))
                    .collect();
                threads.into_iter().map(|thread| thread.join()).collect()
            });
            for result in results {
                texts.extend(result.unwrap_or(Err(Failure::Engine))?);
            }
        }
        Ok(texts)
    }

    fn read_whole(&self, image: &Image) -> Result<Reading, Failure> {
        let prepared = prepare(image).ok_or(Failure::TooLarge)?;
        let read = |languages: &[Language]| {
            if !(self.is_wanted)() {
                return Err(Failure::Engine);
            }
            let min_confidence = match languages {
                [Language::Japanese] => MIN_CONFIDENCE_JAPANESE,
                _ => MIN_CONFIDENCE,
            };
            let tsv = run(self.folder, &prepared, languages)?;
            Ok(Reading::parse(&tsv, prepared.zoom, min_confidence))
        };
        let reading = read(self.languages)?;
        if needs_japanese_pass(self.languages, &reading) {
            // The first result is still good when this one fails.
            return Ok(read(&[Language::Japanese]).unwrap_or(reading));
        }
        Ok(reading)
    }
}

/// The other languages take short Japanese words for Latin letters.
fn needs_japanese_pass(languages: &[Language], reading: &Reading) -> bool {
    languages.len() > 1
        && languages.contains(&Language::Japanese)
        && is_mostly_japanese(&reading.text())
}

/// Returns Tesseract's table of the words it found.
fn run(folder: &Path, prepared: &Prepared, languages: &[Language]) -> Result<String, Failure> {
    let languages = codes(languages);
    let arguments = [
        "stdin",
        "stdout",
        // The folder it runs in. It cannot open a path with letters outside the
        // system's code page, such as those in many user names.
        "--tessdata-dir",
        ".",
        "-l",
        &languages,
        // One block of text, which keeps the rows of a table together.
        "--psm",
        "6",
        "-c",
        "tessedit_create_tsv=1",
    ]
    .map(OsStr::new);
    let output = sandbox::run(
        &folder.join(EXE),
        &arguments,
        prepared.bmp.clone(),
        READING_TIMEOUT,
    )
    .map_err(|_| Failure::Engine)?;
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// In the order the accuracy was measured with; the first one leads.
fn codes(languages: &[Language]) -> String {
    let order = [Language::English, Language::Vietnamese, Language::Japanese];
    let chosen = order.iter().filter(|language| languages.contains(language));
    chosen.map(|l| l.code()).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Instant;

    use super::super::reading::Cell;
    use super::*;
    use crate::platform::{decode, process};

    fn filled(width: i32, height: i32) -> Image {
        Image {
            width,
            height,
            pixels: vec![255; (width * height * 4) as usize],
        }
    }

    #[test]
    fn a_picture_that_is_too_large_is_refused() {
        let result = read(
            Path::new("missing"),
            &filled(1, 32_001),
            &Language::ALL,
            &|| true,
        );
        assert_eq!(result, Err(Failure::TooLarge));
    }

    #[test]
    fn a_missing_engine_is_an_error() {
        let folder = std::env::temp_dir().join("snipr-pro-no-engine");
        std::fs::create_dir_all(&folder).unwrap();
        let result = read(&folder, &filled(9, 9), &Language::ALL, &|| true);
        assert_eq!(result, Err(Failure::Engine));
        std::fs::remove_dir(&folder).unwrap();
    }

    #[test]
    fn languages_are_named_in_a_fixed_order() {
        assert_eq!(codes(&Language::ALL), "eng+vie+jpn");
        assert_eq!(codes(&[Language::Japanese]), "jpn");
    }

    #[test]
    fn japanese_is_read_again_on_its_own() {
        let reading = |text: &str| Reading {
            lines: vec![vec![Cell {
                text: text.into(),
                area: Rect::new(0, 0, 9, 9),
            }]],
        };
        let all = &Language::ALL;
        assert!(needs_japanese_pass(all, &reading("注文番号")));
        assert!(!needs_japanese_pass(all, &reading("Total 12")));
        assert!(!needs_japanese_pass(all, &Reading::default()));
        // It was read that way already, or cannot be.
        let japanese = &[Language::Japanese];
        assert!(!needs_japanese_pass(japanese, &reading("注文番号")));
        let others = &[Language::English, Language::Vietnamese];
        assert!(!needs_japanese_pass(others, &reading("注文番号")));
    }

    /// A made-up screenshot and what it says.
    #[derive(Default)]
    struct Sample {
        name: String,
        language: String,
        is_table: bool,
        want: Vec<String>,
    }

    const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/ocr");

    /// Reads `truth.json`, which has one value per line.
    fn samples() -> Vec<Sample> {
        let truth = std::fs::read_to_string(format!("{SAMPLES}/truth.json")).unwrap();
        let mut samples: Vec<Sample> = Vec::new();
        for line in truth.lines() {
            let value = line.trim().trim_end_matches(',');
            if let Some(name) = value.strip_suffix(": {") {
                samples.push(Sample {
                    name: name.trim_matches('"').into(),
                    ..Default::default()
                });
            } else if let Some(sample) = samples.last_mut() {
                if let Some(language) = value.strip_prefix("\"lang\": ") {
                    sample.language = language.trim_matches('"').into();
                } else if let Some(kind) = value.strip_prefix("\"kind\": ") {
                    sample.is_table = kind == "\"cells\"";
                } else if line.starts_with("   \"") {
                    let text = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
                    sample.want.push(text.unwrap().into());
                }
            }
        }
        samples
    }

    fn load(name: &str) -> Image {
        decode::decode(&std::fs::read(format!("{SAMPLES}/img/{name}.png")).unwrap()).unwrap()
    }

    /// Spaces do not count in Japanese, nor does the width of its punctuation.
    fn normalize(text: &str, is_japanese: bool) -> Vec<char> {
        let words: Vec<&str> = text.split_whitespace().collect();
        if !is_japanese {
            return words.join(" ").chars().collect();
        }
        let narrow = |c| match c {
            '：' => ':',
            '（' => '(',
            '）' => ')',
            c => c,
        };
        words.concat().chars().map(narrow).collect()
    }

    /// How many characters to add, remove or replace to turn `a` into `b`.
    fn distance(a: &[char], b: &[char]) -> usize {
        let mut previous: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.iter().enumerate() {
            let mut current = vec![i + 1];
            for (j, y) in b.iter().enumerate() {
                let replaced = previous[j] + usize::from(x != y);
                current.push(replaced.min(current[j] + 1).min(previous[j + 1] + 1));
            }
            previous = current;
        }
        previous[b.len()]
    }

    /// In percent: right characters of a text, or cells found whole in a table.
    fn score(sample: &Sample, text: &str) -> f64 {
        if sample.is_table {
            let got: String = normalize(text, true).iter().collect();
            let is_found = |cell: &&String| {
                let cell: String = normalize(cell, true).iter().collect();
                got.contains(&cell)
            };
            let found = sample.want.iter().filter(is_found).count();
            return 100.0 * found as f64 / sample.want.len() as f64;
        }
        let is_japanese = ["jpn", "mix"].contains(&sample.language.as_str());
        let want = normalize(&sample.want.join("\n"), is_japanese);
        let errors = distance(&want, &normalize(text, is_japanese));
        100.0 * (1.0 - errors as f64 / want.len() as f64).max(0.0)
    }

    /// In percent, from section 9 of the design. Mixed pictures are only reported.
    fn minimum(language: &str, is_table: bool, with_japanese: bool) -> f64 {
        match (language, is_table) {
            ("vie", false) if with_japanese => 98.0,
            ("eng" | "vie", false) => 99.0,
            ("eng" | "vie", true) => 95.0,
            ("jpn", false) => 96.0,
            ("jpn", true) => 70.0,
            _ => 0.0,
        }
    }

    #[test]
    fn scores_count_what_is_wrong() {
        let sample = |language: &str, is_table, want: &[&str]| Sample {
            name: String::new(),
            language: language.into(),
            is_table,
            want: want.iter().map(|&w| w.into()).collect(),
        };
        let text = sample("eng", false, &["one two", "abc"]);
        assert_eq!(score(&text, "one  two\nabc\n"), 100.0);
        assert!((score(&text, "one twoabc") - 100.0 * 10.0 / 11.0).abs() < 0.01);
        assert_eq!(score(&sample("jpn", false, &["合計：1"]), "合 計:1"), 100.0);
        let table = sample("eng", true, &["#1", "Total", "Paid", "Late"]);
        assert_eq!(score(&table, "#1\tTotal\nPaid"), 75.0);
        let samples = samples();
        assert_eq!(samples.len(), 27);
        assert!(samples.iter().all(|s| !s.want.is_empty()));
    }

    /// Pictures side by side, over and over, like a crowded 4K screen.
    fn crowded_screen(languages: &[&str]) -> Image {
        let mut screen = filled(3840, 2160);
        let light = samples()
            .into_iter()
            .filter(|s| s.name.ends_with("light") && languages.contains(&s.language.as_str()));
        let pictures: Vec<Image> = light.map(|s| load(&s.name)).collect();
        let (mut left, mut top, mut row_height) = (0, 0, 0);
        for picture in pictures.iter().cycle() {
            if left + picture.width > screen.width {
                (left, top, row_height) = (0, top + row_height, 0);
            }
            if top + picture.height > screen.height {
                return screen;
            }
            for (y, row) in picture.pixels.chunks_exact(picture.stride()).enumerate() {
                let start = (top as usize + y) * screen.stride() + left as usize * 4;
                screen.pixels[start..start + row.len()].copy_from_slice(row);
            }
            left += picture.width;
            row_height = row_height.max(picture.height);
        }
        screen
    }

    /// Shown on the page of a run on GitHub, which needs no login, unlike the log.
    fn annotate(kind: &str, title: &str, lines: &[String]) {
        let text = lines.join("\n").replace('%', "%25").replace('\n', "%0A");
        println!("::{kind} title={title}::{text}");
    }

    /// `SNIPR_OCR_DIR` is a folder with the engine and all three languages.
    #[test]
    #[ignore]
    fn accuracy_of_the_released_engine() {
        process::init_com();
        let folder = std::env::var_os("SNIPR_OCR_DIR").expect("SNIPR_OCR_DIR is not set");
        let folder = Path::new(&folder);
        if std::env::var_os("SNIPR_TEST_DOWNLOAD_RELEASED_OCR").is_some() {
            crate::ocr::files::install(
                folder,
                &Language::ALL,
                &std::sync::atomic::AtomicU32::new(0),
            )
            .expect("download the released OCR files");
        }
        let (mut report, mut problems, mut misread) = (Vec::new(), Vec::new(), Vec::new());

        for languages in [
            &[Language::English, Language::Vietnamese][..],
            &Language::ALL,
        ] {
            let with_japanese = languages.contains(&Language::Japanese);
            // Scores and seconds by language and kind.
            let mut groups: BTreeMap<(String, bool), Vec<(f64, f64)>> = BTreeMap::new();
            for sample in samples() {
                if !with_japanese && ["jpn", "mix"].contains(&sample.language.as_str()) {
                    continue;
                }
                let start = Instant::now();
                let text = match read(folder, &load(&sample.name), languages, &|| true) {
                    Ok(reading) => reading.text(),
                    Err(e) => {
                        problems.push(format!("{}: {e:?}", sample.name));
                        continue;
                    }
                };
                let seconds = start.elapsed().as_secs_f64();
                let score = score(&sample, &text);
                if score < minimum(&sample.language, sample.is_table, with_japanese) {
                    misread.push(format!("{} {score:.1}%:\n{text}", sample.name));
                }
                let group = groups.entry((sample.language, sample.is_table));
                group.or_default().push((score, seconds));
            }
            for ((language, is_table), results) in groups {
                let count = results.len() as f64;
                let score = results.iter().map(|r| r.0).sum::<f64>() / count;
                let seconds = results.iter().map(|r| r.1).sum::<f64>() / count;
                let kind = if is_table { "table" } else { "text" };
                let line = format!(
                    "{language} {kind} with {}: {score:.1}%, {seconds:.2} s",
                    codes(languages)
                );
                if score < minimum(&language, is_table, with_japanese) {
                    problems.push(line.clone());
                }
                report.push(line);
            }

            let mut gradient = filled(800, 400);
            for (i, pixel) in gradient
                .pixels
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                pixel[..3].fill((i % 800 * 255 / 799) as u8);
            }
            let empty = [
                ("white", filled(400, 300)),
                ("gradient", gradient),
                ("tiny", filled(3, 3)),
            ];
            for (name, image) in empty {
                match read(folder, &image, languages, &|| true) {
                    Ok(reading) if reading.is_empty() => {}
                    other => problems.push(format!("{name} without text: {other:?}")),
                }
            }

            // The second one is read twice.
            for shown in [&["eng", "vie", "jpn", "mix"][..], &["jpn"]] {
                let start = Instant::now();
                let result = read(folder, &crowded_screen(shown), languages, &|| true);
                let seconds = start.elapsed().as_secs_f64();
                let line = format!(
                    "4K screen in {} with {}: {seconds:.1} s",
                    shown.join("+"),
                    codes(languages)
                );
                if result.is_err() {
                    problems.push(format!("{line}, {result:?}"));
                }
                report.push(line);
            }
        }

        annotate("notice", "accuracy and time", &report);
        if !misread.is_empty() {
            annotate("notice", "misread pictures", &misread);
        }
        if !problems.is_empty() {
            annotate("error", "below the design", &problems);
        }
        assert!(problems.is_empty());
    }
}
