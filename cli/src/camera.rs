//! 폰 영상을 Windows 가상 카메라로 내보냄.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use clampcam_core::link::{Link, Links};
use clampcam_core::receive::{receive, End, Event, Remote};
use clampcam_core::trouble::Trouble;
use clampcam_vcam::camera::Camera;
use clampcam_vcam::decoder::Decoder;
use clampcam_vcam::display::Display;
use clampcam_vcam::install::{self, State};
use clampcam_vcam::shared::Owner;
use windows_core::HRESULT;

use crate::{explain, open, passed, print_link, print_state, Options, Result};

const ACCESS_DENIED: HRESULT = HRESULT(0x8007_0005_u32 as i32);
const ALREADY_EXISTS: HRESULT = HRESULT(0x8007_00B7_u32 as i32);

pub fn run(command: &str, o: &Options) -> Result<()> {
    match command {
        "install" => {
            let dll = dll()?;
            as_admin(command, || install::install(&dll))?;
            eprintln!("등록했습니다. 이제 clampcam-cli camera를 실행하세요.");
            Ok(())
        }
        "uninstall" => {
            as_admin(command, install::uninstall)?;
            eprintln!("등록을 해제했습니다.");
            Ok(())
        }
        _ => camera(o),
    }
}

/// 함께 배포되는 DLL.
fn dll() -> Result<PathBuf> {
    let path = std::env::current_exe()?.with_file_name(install::DLL);
    if path.exists() {
        Ok(path)
    } else {
        Err(format!("{}을 찾을 수 없습니다.\n받은 압축 파일을 모두 풀고 다시 실행하세요.", install::DLL).into())
    }
}

/// 권한이 없으면 관리자 권한으로 이 명령을 다시 실행함.
fn as_admin(command: &str, f: impl FnOnce() -> std::io::Result<()>) -> Result<()> {
    match f() {
        // 이미 관리자인데도 막히면 다시 실행해도 같으므로 그대로 알림.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && !install::is_admin() => {
            eprintln!("관리자 권한이 필요합니다. 화면에 뜨는 창에서 '예'를 누르세요.");
            if install::run_as_admin(command).map_err(|_| "관리자 권한을 받지 못했습니다.")? {
                Ok(())
            } else {
                Err("등록 정보를 바꾸지 못했습니다. 관리자 권한으로 연 터미널에서 다시 실행하세요.".into())
            }
        }
        other => Ok(other?),
    }
}

fn camera(o: &Options) -> Result<()> {
    if !Camera::supported() {
        return Err("이 Windows에는 가상 카메라 기능이 없습니다. Windows 11이 필요합니다.".into());
    }
    match install::state(&dll()?) {
        State::Ready => {}
        State::Missing => return Err("먼저 clampcam-cli install을 실행하세요.".into()),
        State::Different => return Err("Clampcam이 바뀌었습니다. clampcam-cli install을 다시 실행하세요.".into()),
    }
    let owner = Owner::current()?;
    let _camera = Camera::start(&owner).map_err(|e| match e.code() {
        ACCESS_DENIED => "Windows에서 카메라 사용이 꺼져 있습니다.\n설정 > 개인 정보 및 보안 > 카메라에서 \
            '카메라 액세스'와 '데스크톱 앱이 카메라에 액세스하도록 허용'을 켜세요."
            .into(),
        ALREADY_EXISTS => "Clampcam 카메라가 이미 켜져 있습니다.".into(),
        _ => format!("카메라를 켤 수 없습니다: {e}"),
    })?;
    eprintln!("카메라를 켰습니다. Zoom, OBS 등에서 Clampcam을 선택하세요. 끝내려면 Ctrl+C를 누르세요.");

    let links = o.links()?;
    let remote = Remote::new(o.start());
    let display = Display::new(owner);
    let mut last_problem = String::new();
    // 연결한 뒤에 닫힌 앱은 사용자가 닫은 것일 수 있으므로 다시 열지 않음.
    let mut connected = false;
    let deadline = o.deadline();
    while !passed(deadline) {
        let result = open(&links, !connected).map_err(Into::into).and_then(|link| {
            connected = true;
            last_problem.clear();
            show(&links, link, &remote, deadline, &display)
        });
        match result {
            Ok(End::Stopped) => display.stopped(),
            _ => display.lost(),
        }
        let problem = match result {
            Ok(End::Done) => return Ok(()),
            Ok(End::Stopped) => {
                // 카메라를 없애면 쓰던 앱이 오류를 내므로 남겨 둠.
                eprintln!("폰에서 송출을 중지했습니다. 다시 시작하려면 Enter를 누르세요.");
                if std::io::stdin().read_line(&mut String::new())? == 0 {
                    return Ok(());
                }
                continue;
            }
            Ok(End::Phone) => "폰이 연결을 닫았습니다.".to_owned(),
            Err(e) if e.downcast_ref().is_some_and(Trouble::is_final) => return Err(e),
            Err(e) => explain(&*e),
        };
        if problem != last_problem {
            eprintln!("{problem}\n다시 연결하는 중");
            last_problem = problem;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

fn show(links: &Links, link: Link, remote: &Remote, deadline: Option<Instant>, display: &Display) -> Result<End> {
    let mut decoder = Decoder::new()?;
    receive(links, link, remote, |event| {
        match event {
            Event::Linked(link) => print_link(link),
            Event::State(state) => print_state(state),
            Event::Data { bytes, .. } => decoder.decode(bytes, |w, h, nv12| display.frame(w, h, nv12))?,
            Event::Lost => display.lost(),
            Event::Tick(_) => {}
        }
        Ok(!passed(deadline))
    })
}
