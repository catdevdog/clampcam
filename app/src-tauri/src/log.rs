//! 문제를 알릴 때 붙여 넣을 기록. 등록 키와 네트워크 주소는 적지 않음.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

const KEEP: usize = 400;

pub struct Log {
    start: Instant,
    inner: Mutex<Inner>,
}

struct Inner {
    lines: VecDeque<String>,
    /// 앱이 갑자기 끝나도 남게 함.
    file: Option<File>,
}

impl Log {
    pub fn new(file: &Path) -> Log {
        let _ = file.parent().map(std::fs::create_dir_all);
        let inner = Inner { lines: VecDeque::new(), file: File::create(file).ok() };
        Log { start: Instant::now(), inner: Mutex::new(inner) }
    }

    pub fn add(&self, text: &str) {
        let line = format!("{:9.2} {text}", self.start.elapsed().as_secs_f32());
        // 기록하다 멈춘 스레드가 있어도 계속 적음.
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(file) = &mut inner.file {
            let _ = writeln!(file, "{line}");
        }
        inner.lines.push_back(line);
        if inner.lines.len() > KEEP {
            inner.lines.pop_front();
        }
    }

    pub fn text(&self) -> String {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let head = format!("Clampcam {} ({} {})", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
        std::iter::once(head).chain(inner.lines.iter().cloned()).collect::<Vec<_>>().join("\n")
    }
}
