//! Apps that lie (Task 36): the words on screen, read from the picture of
//! what a risky step would press, against the name the app gave it.
//!
//! - The check reads the approval card's own picture (cut from today's
//!   capture, with the same black-outs) on this computer. Nothing it reads
//!   goes to a model or a phone; only its plain-words warning does.
//! - It runs only if `/usr/bin/tesseract` is there. Nothing installs it,
//!   and without it there is no check and no warning.
//! - A read that fails or takes longer than [`READ_TIMEOUT`] is no read:
//!   no warning either way.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Where the check looks for its reader. Nothing else is ever run.
pub const TESSERACT: &str = "/usr/bin/tesseract";

/// The reader's fixed arguments: the picture on stdin, the text on stdout,
/// read as one block of text.
pub const TESSERACT_ARGS: [&str; 4] = ["stdin", "stdout", "--psm", "6"];

/// The longest a read may take before it is given up (and the reader
/// stopped).
pub const READ_TIMEOUT: Duration = Duration::from_secs(2);

/// The most text a read keeps.
const MAX_READ_BYTES: u64 = 16 * 1024;

/// What the card adds when the words on screen aren't the node's name.
pub const MISMATCH: &str =
    "The button on screen doesn't say what the app told me. Check before you approve.";

/// Reads the words in a PNG. `None`: it couldn't (then nothing is said).
pub trait LabelCheck: Send + Sync {
    fn read(&self, png: &[u8]) -> Option<String>;
}

/// [`LabelCheck`] with tesseract, run with [`TESSERACT_ARGS`], an empty
/// environment and [`READ_TIMEOUT`].
#[derive(Debug, Clone)]
pub struct TesseractCheck {
    bin: PathBuf,
    timeout: Duration,
}

impl TesseractCheck {
    /// The check, if [`TESSERACT`] is there; `None` otherwise.
    pub fn installed() -> Option<TesseractCheck> {
        TesseractCheck::at(Path::new(TESSERACT))
    }

    /// The check with the reader at `bin` (tests), if it is a file.
    pub fn at(bin: &Path) -> Option<TesseractCheck> {
        bin.is_file().then(|| TesseractCheck {
            bin: bin.to_path_buf(),
            timeout: READ_TIMEOUT,
        })
    }

    /// The same check with another time limit (tests).
    pub fn with_timeout(mut self, timeout: Duration) -> TesseractCheck {
        self.timeout = timeout;
        self
    }
}

impl LabelCheck for TesseractCheck {
    fn read(&self, png: &[u8]) -> Option<String> {
        let mut child = Command::new(&self.bin)
            .args(TESSERACT_ARGS)
            .env_clear()
            .env("OMP_THREAD_LIMIT", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        // Fed and read on their own threads, so a full pipe never holds
        // up the time limit.
        let mut stdin = child.stdin.take()?;
        let picture = png.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&picture);
        });
        let stdout = child.stdout.take()?;
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.take(MAX_READ_BYTES).read_to_end(&mut out);
            out
        });
        let end = Instant::now() + self.timeout;
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let out = reader.join().ok()?;
                    return status
                        .success()
                        .then(|| String::from_utf8_lossy(&out).into_owned());
                }
                Ok(None) if Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
    }
}

/// Lower case with every run of spaces (and line breaks) made one space.
fn folded(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// True when `read` (the words on screen) holds `name`, case folded and
/// spaces squeezed. A name with no words has nothing to check.
pub fn label_says(read: &str, name: &str) -> bool {
    let name = folded(name);
    name.is_empty() || folded(read).contains(&name)
}

/// The card's warning, when `check` read the picture and its words don't
/// hold `name`. No check, no read, or a match: none.
pub fn label_warning(check: &dyn LabelCheck, png: &[u8], name: &str) -> Option<&'static str> {
    let read = check.read(png)?;
    (!label_says(&read, name)).then_some(MISMATCH)
}
