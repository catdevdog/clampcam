//! Windows 가상 카메라. 다른 운영체제에서는 미리보기만 됨.

#[cfg(not(windows))]
pub use other::*;
#[cfg(windows)]
pub use win::*;

#[cfg(windows)]
mod win {
    use std::path::Path;
    use std::process::ExitCode;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, SyncSender};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use clampcam_core::receive::Data;
    use clampcam_vcam::camera::Camera as Device;
    use clampcam_vcam::decoder::Decoder;
    use clampcam_vcam::display::Display;
    use clampcam_vcam::install::{self, State};
    use clampcam_vcam::shared::Owner;
    use clampcam_vcam::turn::Turn;
    use windows_core::HRESULT;

    use crate::view::Camera;

    const ACCESS_DENIED: HRESULT = HRESULT(0x8007_0005_u32 as i32);
    const ALREADY_EXISTS: HRESULT = HRESULT(0x8007_00B7_u32 as i32);

    type Answer = SyncSender<Result<(), &'static str>>;

    enum Ask {
        Check,
        Install(Answer),
        Uninstall(Answer),
        Close(Answer),
    }

    pub struct Output {
        display: Option<Display>,
        running: Arc<AtomicBool>,
        ask: Mutex<std::sync::mpsc::Sender<Ask>>,
    }

    impl Output {
        /// `report`는 카메라 상태가 바뀔 때마다 불림. [`Output::check`]를 불러야 시작함.
        pub fn start(report: impl Fn(Camera) + Send + 'static) -> Output {
            let (ask, asked) = channel();
            let running = Arc::new(AtomicBool::new(false));
            let owner = Owner::current();
            let display = owner.as_ref().ok().cloned().map(Display::new);
            thread::spawn({
                let running = running.clone();
                move || match owner {
                    Ok(owner) => keep(&owner, &running, &asked, &report),
                    Err(e) => {
                        for ask in asked {
                            match ask {
                                Ask::Check => report(Camera::Failed(e.to_string())),
                                Ask::Install(a) | Ask::Uninstall(a) | Ask::Close(a) => drop(a.send(Err("failed"))),
                            }
                        }
                    }
                }
            });
            Output { display, running, ask: Mutex::new(ask) }
        }

        pub fn check(&self) {
            let _ = self.ask.lock().unwrap().send(Ask::Check);
        }

        pub fn install(&self) -> Result<(), &'static str> {
            self.wait_for(Ask::Install, None)
        }

        pub fn uninstall(&self) -> Result<(), &'static str> {
            self.wait_for(Ask::Uninstall, None)
        }

        pub fn close(&self) {
            let _ = self.wait_for(Ask::Close, Some(Duration::from_secs(2)));
        }

        fn wait_for(&self, ask: impl FnOnce(Answer) -> Ask, limit: Option<Duration>) -> Result<(), &'static str> {
            let (tx, rx) = sync_channel(1);
            let _ = self.ask.lock().unwrap().send(ask(tx));
            rx.recv_timeout(limit.unwrap_or(Duration::from_secs(600))).unwrap_or(Err("failed"))
        }

        pub fn turn(&self, mirror: bool, upside_down: bool) {
            self.display.iter().for_each(|d| d.turn(Turn { mirror, upside_down }));
        }

        pub fn switch(&self, on: bool) {
            self.display.iter().for_each(|d| d.switch(on));
        }

        pub fn lost(&self) {
            self.display.iter().for_each(Display::lost);
        }

        pub fn stopped(&self) {
            self.display.iter().for_each(Display::stopped);
        }
    }

    /// 켜 둔 카메라를 붙들고 있음.
    fn keep(owner: &Owner, running: &AtomicBool, asked: &Receiver<Ask>, report: &dyn Fn(Camera)) {
        let mut device = None;
        let mut last = Camera::Checking;
        let mut wait = Duration::MAX;
        loop {
            let ask = match asked.recv_timeout(wait) {
                Ok(ask) => ask,
                Err(RecvTimeoutError::Timeout) => Ask::Check,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let mut answer = None;
            match ask {
                Ask::Check => {}
                Ask::Close(a) => {
                    drop(device.take());
                    let _ = a.send(Ok(()));
                    return;
                }
                Ask::Install(a) => {
                    running.store(false, SeqCst);
                    device = None;
                    report(Camera::Installing);
                    last = Camera::Installing;
                    answer = Some((a, as_admin("install")));
                }
                Ask::Uninstall(a) => {
                    running.store(false, SeqCst);
                    device = None;
                    answer = Some((a, as_admin("uninstall")));
                }
            }
            if device.is_none() {
                let now = match open(owner) {
                    Ok(d) => {
                        device = Some(d);
                        Camera::Ready
                    }
                    Err(why) => why,
                };
                running.store(device.is_some(), SeqCst);
                // 사용자가 Windows 설정을 바꾸거나 다른 Clampcam을 끝내면 바로 켜지게 함.
                let may_change = matches!(now, Camera::Denied | Camera::Taken);
                wait = if may_change { Duration::from_secs(2) } else { Duration::MAX };
                if now != last {
                    report(now.clone());
                    last = now;
                }
            }
            if let Some((to, result)) = answer {
                let _ = to.send(result);
            }
        }
    }

    fn open(owner: &Owner) -> Result<Device, Camera> {
        if !Device::supported() {
            return Err(Camera::Unsupported);
        }
        let dll = install::bundled().ok_or(Camera::Incomplete)?;
        match install::state(&dll) {
            State::Ready => {}
            State::Missing => return Err(Camera::Missing),
            State::Different => return Err(Camera::Outdated),
        }
        Device::start(owner).map_err(|e| match e.code() {
            ACCESS_DENIED => Camera::Denied,
            ALREADY_EXISTS => Camera::Taken,
            _ => Camera::Failed(e.to_string()),
        })
    }

    /// 필요하면 이 프로그램을 관리자 권한으로 한 번 더 실행함.
    fn as_admin(command: &str) -> Result<(), &'static str> {
        match admin(command) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && !install::is_admin() => {
                match install::run_as_admin(command) {
                    Ok(true) => Ok(()),
                    Ok(false) => Err("failed"),
                    Err(_) => Err("refused"),
                }
            }
            Err(_) => Err("failed"),
        }
    }

    fn admin(command: &str) -> std::io::Result<()> {
        match command {
            "install" => {
                let missing = || std::io::Error::from(std::io::ErrorKind::NotFound);
                install::install(Path::new(&install::bundled().ok_or_else(missing)?))
            }
            _ => install::uninstall(),
        }
    }

    /// 관리자 권한으로 다시 실행됐을 때 할 일.
    pub fn run_command(command: &str) -> Option<ExitCode> {
        let known = matches!(command, "install" | "uninstall");
        known.then(|| if admin(command).is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
    }

    /// 연결마다 하나. 받은 영상을 풀어 카메라로 보냄.
    #[derive(Default)]
    pub struct Feed {
        decoder: Option<Decoder>,
        config: Vec<u8>,
    }

    impl Feed {
        pub fn data(&mut self, output: &Output, kind: Data, bytes: &[u8]) -> Result<(), String> {
            if kind == Data::Config {
                self.config = bytes.to_vec();
            }
            let Some(display) = output.display.as_ref().filter(|_| output.running.load(SeqCst)) else {
                // 카메라가 없으면 풀 필요가 없음.
                self.decoder = None;
                return Ok(());
            };
            let mut show = |w, h, nv12: &[u8]| display.frame(w, h, nv12);
            let decoder = match &mut self.decoder {
                Some(decoder) => decoder,
                // 중간부터 풀면 화면이 깨지므로 키프레임을 기다림.
                None if kind == Data::Frame => return Ok(()),
                empty => {
                    let decoder = empty.insert(Decoder::new().map_err(|e| e.to_string())?);
                    if kind == Data::Keyframe {
                        decoder.decode(&self.config, &mut show).map_err(|e| e.to_string())?;
                    }
                    decoder
                }
            };
            decoder.decode(bytes, show).map_err(|e| e.to_string())
        }
    }
}

#[cfg(not(windows))]
mod other {
    use std::process::ExitCode;

    use clampcam_core::receive::Data;

    use crate::view::Camera;

    pub struct Output(Box<dyn Fn(Camera) + Send + Sync>);

    impl Output {
        pub fn start(report: impl Fn(Camera) + Send + Sync + 'static) -> Output {
            Output(Box::new(report))
        }

        pub fn check(&self) {
            (self.0)(Camera::Unsupported);
        }

        pub fn install(&self) -> Result<(), &'static str> {
            Err("failed")
        }

        pub fn uninstall(&self) -> Result<(), &'static str> {
            Err("failed")
        }

        pub fn close(&self) {}
        pub fn turn(&self, _mirror: bool, _upside_down: bool) {}
        pub fn switch(&self, _on: bool) {}
        pub fn lost(&self) {}
        pub fn stopped(&self) {}
    }

    pub fn run_command(_command: &str) -> Option<ExitCode> {
        None
    }

    #[derive(Default)]
    pub struct Feed(());

    impl Feed {
        pub fn data(&mut self, _output: &Output, _kind: Data, _bytes: &[u8]) -> Result<(), String> {
            Ok(())
        }
    }
}
