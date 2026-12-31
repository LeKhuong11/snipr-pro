//! Downloads the engine and the language data, and checks them before every use.
//!
//! They are published once as a release of their own by `.github/workflows/ocr.yml`.
//! The app holds the hash of every file, so nothing else is ever kept or run, not
//! even when someone else gets hold of the GitHub account.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{fs, io};

use super::Language;
use crate::platform::{Result, compression, crypto, http};
use crate::update::from_hex;

const HOST: &str = "github.com";
const RELEASE_PATH: &str = "/LeKhuong11/snipr-pro/releases/download/ocr-1/";

/// A published file. The hashes are SHA-256.
struct File {
    name: &'static str,
    packed_size: usize,
    size: usize,
    packed_hash: &'static str,
    hash: &'static str,
}

const ENGINE: File = File {
    name: "tesseract.exe",
    packed_size: 1_893_722,
    size: 4_621_824,
    packed_hash: "3bea6616393772b8e2cee2cf913d169653378c2f0a775d474c4f8b31dda3022a",
    hash: "15bac19fa410612aed42ccb4af02f200df5c17474f3e53ff9d38806cb524806c",
};
const VIETNAMESE: File = File {
    name: "vie.traineddata",
    packed_size: 425_228,
    size: 531_275,
    packed_hash: "68ccae11a4965420ed65dcbe2275ce7d4eb2ff4623703920af193dec5c922d32",
    hash: "79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1",
};
const ENGLISH: File = File {
    name: "eng.traineddata",
    packed_size: 1_954_408,
    size: 4_113_088,
    packed_hash: "98db2c285592c2835e5b5024f9af0e0560f68e354685e48c1ba7a9e41df1535c",
    hash: "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
};
const JAPANESE: File = File {
    name: "jpn.traineddata",
    packed_size: 1_506_150,
    size: 2_471_260,
    packed_hash: "26425277d68fcc70bd24e6cd9e5d9287868a12e30de8d42942df4efe9829f0af",
    hash: "1f5de9236d2e85f5fdf4b3c500f2d4926f8d9449f28f5394472d9e8d83b91b4d",
};

fn data_of(language: Language) -> &'static File {
    match language {
        Language::Vietnamese => &VIETNAMESE,
        Language::English => &ENGLISH,
        Language::Japanese => &JAPANESE,
    }
}

pub fn folder() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").filter(|path| !path.is_empty())?;
    Some(Path::new(&local).join("snipr-pro").join("ocr"))
}

/// The languages that can be read now. Empty without an intact engine.
pub fn installed(folder: &Path) -> Vec<Language> {
    usable(|file| is_intact(folder, file))
}

/// The languages whose data is intact, even if the engine is not.
pub fn present(folder: &Path) -> Vec<Language> {
    with_data(|file| is_intact(folder, file))
}

/// The languages whose data seems to be there. Quick, as it only looks at sizes:
/// use `installed` before reading.
pub fn found(folder: &Path) -> Vec<Language> {
    with_data(|file| {
        let data = fs::metadata(folder.join(file.name));
        data.is_ok_and(|data| data.len() == file.size as u64)
    })
}

/// In bytes, without the files that are already there.
pub fn download_size(folder: &Path, languages: &[Language]) -> usize {
    let missing = needed(languages).filter(|file| !is_intact(folder, file));
    missing.map(|file| file.packed_size).sum()
}

/// Downloads what is missing. `progress` goes from 0 to 100 over all files.
pub fn install(folder: &Path, languages: &[Language], progress: &AtomicU32) -> Result<()> {
    let files: Vec<&File> = needed(languages).collect();
    let get = |file: &File, report: &dyn Fn(u32)| {
        let path = format!("{RELEASE_PATH}{}.lzms", file.name);
        http::get(HOST, &path, file.packed_size, report)
    };
    install_with(folder, &files, get, progress)
}

pub fn megabytes(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6).replace('.', ",")
}

fn needed(languages: &[Language]) -> impl Iterator<Item = &'static File> {
    [&ENGINE]
        .into_iter()
        .chain(languages.iter().map(|&l| data_of(l)))
}

fn usable(is_there: impl Fn(&File) -> bool) -> Vec<Language> {
    if is_there(&ENGINE) {
        with_data(is_there)
    } else {
        Vec::new()
    }
}

fn with_data(is_there: impl Fn(&File) -> bool) -> Vec<Language> {
    let mut languages = Language::ALL.to_vec();
    languages.retain(|&language| is_there(data_of(language)));
    languages
}

fn is_intact(folder: &Path, file: &File) -> bool {
    fs::read(folder.join(file.name)).is_ok_and(|data| check(&data, file.hash).is_ok())
}

fn check(data: &[u8], hash: &str) -> Result<()> {
    if from_hex(hash).as_deref() == Some(&crypto::sha256(data)?[..]) {
        Ok(())
    } else {
        Err(invalid().into())
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

/// `get` downloads one packed file and reports its own percentage.
fn install_with(
    folder: &Path,
    files: &[&File],
    get: impl Fn(&File, &dyn Fn(u32)) -> Result<Vec<u8>>,
    progress: &AtomicU32,
) -> Result<()> {
    progress.store(0, Ordering::Relaxed);
    fs::create_dir_all(folder)?;
    let mut missing = files.to_vec();
    missing.retain(|file| !is_intact(folder, file));
    let total: usize = missing.iter().map(|file| file.packed_size).sum();
    let mut done = 0;
    for file in missing {
        let packed = get(file, &|percent| {
            let bytes = done * 100 + file.packed_size * percent as usize;
            progress.store((bytes / total) as u32, Ordering::Relaxed);
        })?;
        // Before unpacking, so Windows never unpacks data of someone else.
        check(&packed, file.packed_hash)?;
        let data = compression::decompress(&packed, file.size)?;
        check(&data, file.hash)?;
        // Renamed last, so a crash never leaves half a file under the real name.
        let waiting = folder.join(format!("{}.new", file.name));
        fs::write(&waiting, data)?;
        fs::rename(&waiting, folder.join(file.name))?;
        done += file.packed_size;
    }
    progress.store(100, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("snipr-pro-test-ocr-{name}"));
            let _ = fs::remove_dir_all(&folder);
            Self(folder)
        }

        fn names(&self) -> Vec<String> {
            let entries = fs::read_dir(&self.0).into_iter().flatten();
            let mut names: Vec<String> = entries
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hex(data: &[u8]) -> &'static str {
        let hash = crypto::sha256(data).unwrap();
        let text: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        text.leak()
    }

    fn file(name: &'static str, data: &[u8]) -> (File, Vec<u8>) {
        let packed = compression::compress(data);
        let file = File {
            name,
            packed_size: packed.len(),
            size: data.len(),
            packed_hash: hex(&packed),
            hash: hex(data),
        };
        (file, packed)
    }

    /// Installs `files`, whose downloads are given with them. Returns which were
    /// asked for.
    fn install_all(folder: &Folder, files: &[(File, Vec<u8>)]) -> (Result<()>, Vec<&'static str>) {
        let asked = RefCell::new(Vec::new());
        let list: Vec<&File> = files.iter().map(|(file, _)| file).collect();
        let get = |wanted: &File, _: &dyn Fn(u32)| {
            asked.borrow_mut().push(wanted.name);
            let found = files.iter().find(|(file, _)| file.name == wanted.name);
            match &found.unwrap().1 {
                packed if packed.is_empty() => Err(invalid().into()),
                packed => Ok(packed.clone()),
            }
        };
        let result = install_with(&folder.0, &list, get, &AtomicU32::new(0));
        (result, asked.into_inner())
    }

    #[test]
    fn only_missing_files_are_downloaded() {
        let folder = Folder::new("missing");
        let files = [file("a", b"first"), file("b", b"second")];
        let (result, asked) = install_all(&folder, &files[..1]);
        assert!(result.is_ok());
        assert_eq!(asked, ["a"]);
        let (result, asked) = install_all(&folder, &files);
        assert!(result.is_ok());
        assert_eq!(asked, ["b"]);
        assert_eq!(fs::read(folder.0.join("a")).unwrap(), b"first");
        assert_eq!(folder.names(), ["a", "b"]);
    }

    #[test]
    fn a_file_with_the_wrong_hash_is_never_kept() {
        let folder = Folder::new("hash");
        let (mut download, packed) = file("a", b"data");
        download.packed_hash = hex(b"other");
        assert!(install_all(&folder, &[(download, packed)]).0.is_err());
        let (mut content, packed) = file("a", b"data");
        content.hash = hex(b"other");
        assert!(install_all(&folder, &[(content, packed)]).0.is_err());
        assert_eq!(folder.names(), [""; 0]);
    }

    #[test]
    fn a_failed_download_keeps_what_is_done() {
        let folder = Folder::new("failed");
        let mut files = [file("a", b"first"), file("b", b"second")];
        let packed = std::mem::take(&mut files[1].1);
        assert!(install_all(&folder, &files).0.is_err());
        assert_eq!(folder.names(), ["a"]);
        files[1].1 = packed;
        let (result, asked) = install_all(&folder, &files);
        assert!(result.is_ok());
        assert_eq!(asked, ["b"]);
    }

    #[test]
    fn a_damaged_or_deleted_file_counts_as_missing() {
        let folder = Folder::new("damaged");
        let (exe, packed) = file("a", b"program");
        assert!(!is_intact(&folder.0, &exe));
        let files = [(exe, packed)];
        install_all(&folder, &files).0.unwrap();
        assert!(is_intact(&folder.0, &files[0].0));
        for damaged in ["Program", "program and more"] {
            fs::write(folder.0.join("a"), damaged).unwrap();
            assert!(!is_intact(&folder.0, &files[0].0));
        }
        let (result, asked) = install_all(&folder, &files);
        assert!(result.is_ok() && asked == ["a"]);
        assert!(is_intact(&folder.0, &files[0].0));
    }

    #[test]
    fn languages_do_not_count_without_the_engine() {
        let is_there =
            |names: &'static [&'static str]| move |file: &File| names.contains(&file.name);
        let all = is_there(&["tesseract.exe", "eng.traineddata", "jpn.traineddata"]);
        let languages = [Language::English, Language::Japanese];
        assert_eq!(usable(all), languages);
        assert_eq!(usable(is_there(&["eng.traineddata"])), []);
        assert_eq!(usable(is_there(&["tesseract.exe"])), []);
    }

    #[test]
    fn progress_covers_all_files() {
        let folder = Folder::new("progress");
        let files = [file("a", &[1; 900]), file("b", &[2; 90_000])];
        let progress = AtomicU32::new(77);
        let seen = RefCell::new(Vec::new());
        let get = |wanted: &File, report: &dyn Fn(u32)| {
            for percent in [0, 50, 100] {
                report(percent);
                seen.borrow_mut().push(progress.load(Ordering::Relaxed));
            }
            let found = files.iter().find(|(file, _)| file.name == wanted.name);
            Ok(found.unwrap().1.clone())
        };
        install_with(&folder.0, &[&files[0].0, &files[1].0], get, &progress).unwrap();
        let seen = seen.into_inner();
        assert_eq!((seen[0], seen[5]), (0, 100));
        assert!(seen.is_sorted() && seen[2] > 0 && seen[2] < 100, "{seen:?}");
    }

    #[test]
    fn sizes_are_shown_the_vietnamese_way() {
        assert_eq!(megabytes(4_900_000), "4,9 MB");
        assert_eq!(megabytes(425_228), "0,4 MB");
        let folder = Folder::new("sizes");
        let languages = [Language::Vietnamese, Language::English];
        assert_eq!(megabytes(download_size(&folder.0, &languages)), "4,3 MB");
    }

    #[test]
    fn finding_languages_only_looks_at_sizes() {
        let folder = Folder::new("found");
        fs::create_dir_all(&folder.0).unwrap();
        let write = |file: &File, size: usize| {
            let data = fs::File::create(folder.0.join(file.name)).unwrap();
            data.set_len(size as u64).unwrap();
        };
        write(&ENGLISH, ENGLISH.size);
        write(&JAPANESE, JAPANESE.size - 1);
        assert_eq!(found(&folder.0), [Language::English]);
        assert_eq!(present(&folder.0), []);
    }

    /// Downloads about 6 MB into a temporary folder:
    /// `cargo test -- --ignored the_released_files_install`
    #[test]
    #[ignore]
    fn the_released_files_install() {
        let folder = Folder::new("released");
        let progress = AtomicU32::new(0);
        install(&folder.0, &Language::ALL, &progress).unwrap();
        assert_eq!(installed(&folder.0), Language::ALL);
        assert_eq!(progress.into_inner(), 100);
        assert_eq!(download_size(&folder.0, &Language::ALL), 0);
        fs::write(folder.0.join("tesseract.exe"), "damaged").unwrap();
        assert_eq!(installed(&folder.0), []);
        assert_eq!(present(&folder.0), Language::ALL);
    }
}
