//! QR 코드로 폰을 등록.

use std::io::{self, IsTerminal, Write};
use std::net::SocketAddr;
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use clampcam_core::find::Finder;
use clampcam_core::pair::PairingCode;
use clampcam_core::{session, WIFI_PORT};
use qrcode::{Color, EcLevel, QrCode};

use crate::link::pc;
use crate::{passed, Options, Result};

/// 이때까지 폰을 찾지 못하면 주소를 물음.
const ASK_AFTER: Duration = Duration::from_secs(20);

pub fn run(o: &Options) -> Result<()> {
    let (store, pc) = pc()?;
    let code = PairingCode::new(pc.identity.id);
    let finder = Finder::start()?;
    let mut out = io::stdout().lock();
    out.write_all(draw(&code.text(), io::stdout().is_terminal() && colors_work())?.as_bytes())?;
    out.flush()?;
    drop(out);
    eprintln!("폰에서 Clampcam을 열고 'QR 코드 스캔'을 눌러 위 코드를 비추세요.");
    eprintln!("폰과 이 PC가 같은 네트워크에 있어야 합니다. 그만두려면 Ctrl+C를 누르세요.");

    let deadline = o.deadline();
    let mut last_problem = String::new();
    let mut typed = o.addr;
    let ask_at = Instant::now() + ASK_AFTER;
    let mut answers = None;
    while !passed(deadline) {
        let hint = code.hint();
        let found: Vec<_> =
            finder.phones().into_iter().filter(|f| f.pair.as_deref() == Some(&hint)).flat_map(|f| f.addrs).collect();
        if typed.is_none() && found.is_empty() && answers.is_none() && Instant::now() >= ask_at {
            eprintln!("\n스캔했는데도 넘어가지 않으면, 폰에 나온 주소를 여기에 입력하고 Enter를 누르세요.");
            answers = Some(read_lines());
        }
        if let Some(line) = answers.as_ref().and_then(|a: &Receiver<String>| a.try_recv().ok()) {
            typed = parse_addr(&line);
            match typed {
                Some(addr) => eprintln!("{addr}에 연결하는 중"),
                None => eprintln!("192.168.0.5 같은 형식으로 입력하세요."),
            }
        }
        for addr in typed.into_iter().chain(found) {
            match session::pair(&pc, addr, &code, Duration::from_secs(2)) {
                Ok(Some(phone)) => {
                    eprintln!("{}을(를) 등록했습니다. 이제 케이블 없이 clampcam camera를 쓸 수 있습니다.", phone.name);
                    return Ok(store.remember(phone)?);
                }
                Ok(None) => {}
                // 주소를 직접 적었으면 아직 스캔하지 않은 폰이 접속을 거부하는 것이 정상.
                Err(session::ConnectError::AppNotOpen) if o.addr == Some(addr) => {}
                Err(session::ConnectError::NotRegistered) if typed == Some(addr) => {}
                Err(e) => {
                    let problem = e.to_string();
                    if problem != last_problem {
                        eprintln!("{addr}: {problem}");
                        last_problem = problem;
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(300));
    }
    Err("등록하지 못했습니다.\n폰과 PC가 같은 네트워크에 있는지 확인하세요.".into())
}

fn read_lines() -> Receiver<String> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        for line in io::stdin().lines().map_while(std::result::Result::ok) {
            if !line.trim().is_empty() && tx.send(line).is_err() {
                return;
            }
        }
    });
    rx
}

/// 포트가 없으면 기본 포트.
pub fn parse_addr(text: &str) -> Option<SocketAddr> {
    let text = text.trim();
    text.parse().ok().or_else(|| Some(SocketAddr::new(text.parse().ok()?, WIFI_PORT)))
}

/// 글자 한 칸에 위아래 두 점을 그림.
fn draw(text: &str, colors: bool) -> Result<String> {
    let code = QrCode::with_error_correction_level(text, EcLevel::L).map_err(|e| e.to_string())?;
    let width = code.width() as i32;
    let light = |x: i32, y: i32| {
        let inside = (0..width).contains(&x) && (0..width).contains(&y);
        !inside || code[(x as usize, y as usize)] == Color::Light
    };
    // 규격이 요구하는 여백은 4칸이지만, 폰 카메라는 2칸이면 읽음.
    const MARGIN: i32 = 2;
    let mut out = String::new();
    for y in (-MARGIN..width + MARGIN).step_by(2) {
        // 터미널 색과 관계없이 흰 바탕에 검은 점으로 보이게 함.
        out.push_str(if colors { "\x1b[97;40m" } else { "" });
        for x in -MARGIN..width + MARGIN {
            out.push(match (light(x, y), light(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        out.push_str(if colors { "\x1b[0m\n" } else { "\n" });
    }
    Ok(out)
}

/// 색을 쓸 수 없는 터미널에 색 코드를 보내면 글자로 나옴.
#[cfg(windows)]
fn colors_work() -> bool {
    use std::ffi::c_void;
    windows_core::link!("kernel32.dll" "system" fn GetStdHandle(which: u32) -> *mut c_void);
    windows_core::link!("kernel32.dll" "system" fn GetConsoleMode(console: *mut c_void, mode: *mut u32) -> i32);
    windows_core::link!("kernel32.dll" "system" fn SetConsoleMode(console: *mut c_void, mode: u32) -> i32);
    const OUTPUT: u32 = -11i32 as u32;
    const VIRTUAL_TERMINAL: u32 = 4;
    let mut mode = 0;
    // SAFETY: 표준 출력의 핸들과 유효한 자리만 넘김.
    unsafe {
        let console = GetStdHandle(OUTPUT);
        GetConsoleMode(console, &mut mode) != 0 && SetConsoleMode(console, mode | VIRTUAL_TERMINAL) != 0
    }
}

#[cfg(not(windows))]
fn colors_work() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_address_shown_on_the_phone() {
        assert_eq!(parse_addr(" 192.168.0.5\r\n"), Some(([192, 168, 0, 5], WIFI_PORT).into()));
        assert_eq!(parse_addr("192.168.0.5:40000"), Some(([192, 168, 0, 5], 40000).into()));
        assert_eq!(parse_addr("192.168.0"), None);
    }

    #[test]
    fn code_fits_in_a_small_terminal() {
        let text = PairingCode::new(clampcam_core::identity::Id([7; 32])).text();
        let drawn = draw(&text, false).unwrap();
        let lines: Vec<_> = drawn.lines().collect();
        assert!(lines.len() <= 24, "{}줄", lines.len());
        assert!(lines.iter().all(|l| l.chars().count() <= 60 && l.chars().count() == lines[0].chars().count()));
        assert!(draw(&text, true).unwrap().lines().all(|l| l.starts_with("\x1b[97;40m") && l.ends_with("\x1b[0m")));
    }
}
