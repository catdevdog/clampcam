#![cfg_attr(windows, windows_subsystem = "windows")]

mod camera;
mod engine;
mod log;
mod preview;
mod tools;
mod view;

use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

use clampcam_core::identity::Id;
use clampcam_core::message::Set;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use engine::{Engine, Message};
use view::Settings;

/// 시작하지 못했으면 그 까닭.
struct App {
    engine: Result<Arc<Engine>, String>,
    /// 끝낼지 물어보는 중.
    asking: AtomicBool,
}

fn engine(app: &AppHandle) -> Result<Arc<Engine>, String> {
    app.state::<App>().engine.clone()
}

#[tauri::command(async)]
fn watch(app: AppHandle, channel: Channel<Message>) -> Result<(), String> {
    show_window(&app);
    engine(&app)?.watch(Box::new(move |m| drop(channel.send(m))));
    Ok(())
}

#[tauri::command(async)]
fn preview(app: AppHandle, channel: Channel<InvokeResponseBody>) -> Result<(), String> {
    engine(&app)?.open_preview(Box::new(move |p| drop(channel.send(InvokeResponseBody::Raw(p)))));
    Ok(())
}

#[tauri::command(async)]
fn close_preview(app: AppHandle) -> Result<(), String> {
    engine(&app)?.preview.close();
    Ok(())
}

#[tauri::command(async)]
fn seen(app: AppHandle, count: u32) -> Result<(), String> {
    engine(&app)?.seen(count);
    Ok(())
}

#[tauri::command(async)]
fn switch(app: AppHandle, on: bool) -> Result<(), String> {
    engine(&app)?.switch(on);
    Ok(())
}

#[tauri::command(async)]
fn retry(app: AppHandle) -> Result<(), String> {
    engine(&app)?.retry();
    Ok(())
}

#[tauri::command(async)]
fn lens(app: AppHandle, id: String) -> Result<(), String> {
    engine(&app)?.lens(id);
    Ok(())
}

#[tauri::command(async)]
fn adjust(app: AppHandle, set: Set) -> Result<(), String> {
    engine(&app)?.adjust(set);
    Ok(())
}

#[tauri::command(async)]
fn change_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    engine(&app)?.change_settings(settings)
}

#[tauri::command(async)]
fn pair(app: AppHandle, on: bool) -> Result<(), String> {
    engine(&app)?.pair(on);
    Ok(())
}

#[tauri::command(async)]
fn connect_to(app: AppHandle, address: String) -> Result<(), String> {
    Ok(engine(&app)?.connect_to(&address)?)
}

#[tauri::command(async)]
fn pick(app: AppHandle, serial: String) -> Result<(), String> {
    engine(&app)?.pick(serial);
    Ok(())
}

#[tauri::command(async)]
fn ask_again(app: AppHandle) -> Result<(), String> {
    engine(&app)?.ask_again();
    Ok(())
}

#[tauri::command(async)]
fn forget(app: AppHandle, id: Id) -> Result<(), String> {
    engine(&app)?.forget(id)
}

#[tauri::command(async)]
fn install(app: AppHandle) -> Result<(), String> {
    Ok(engine(&app)?.install()?)
}

#[tauri::command(async)]
fn uninstall(app: AppHandle) -> Result<(), String> {
    Ok(engine(&app)?.uninstall()?)
}

#[tauri::command(async)]
fn download(app: AppHandle) -> Result<(), String> {
    engine(&app)?.download();
    Ok(())
}

#[tauri::command(async)]
fn log(app: AppHandle) -> Result<String, String> {
    Ok(engine(&app)?.log.text())
}

const PROJECT: &str = "https://github.com/catdevdog/clampcam";

/// 폰에서 앱을 받는 곳을 여는 QR 코드.
#[tauri::command]
fn app_code() -> view::Qr {
    engine::draw(PROJECT)
}

/// 정해 둔 곳만 엶.
#[tauri::command(async)]
fn open(what: String) -> Result<(), String> {
    let address = match what.as_str() {
        "camera_privacy" => "ms-settings:privacy-webcam",
        "sdk_terms" => "https://developer.android.com/studio/terms",
        "project" => PROJECT,
        _ => return Err(what),
    };
    let opener = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
    Command::new(opener).arg(address).spawn().map(drop).map_err(|e| e.to_string())
}

/// 끝낼지 물은 뒤의 답.
#[tauri::command(async)]
fn closing(app: AppHandle, quit: bool) {
    app.state::<App>().asking.store(false, SeqCst);
    if quit {
        app.exit(0);
    }
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
    }
}

fn main() -> ExitCode {
    if let Some(code) = std::env::args().nth(1).and_then(|command| camera::run_command(&command)) {
        return code;
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus());
            }
        }))
        .invoke_handler(tauri::generate_handler![
            watch, preview, close_preview, seen, switch, retry, lens, adjust, change_settings, pair, connect_to, pick,
            ask_again, forget, install, uninstall, download, log, app_code, open, closing
        ])
        .setup(|app| {
            let engine = Engine::start();
            if let Ok(engine) = &engine {
                record_panics(engine.clone());
            }
            app.manage(App { engine, asking: AtomicBool::new(false) });
            // 내용이 준비되면 보여 줌. 먼저 보여 주면 흰 화면이 번쩍임.
            let (width, height) = first_size(app.handle());
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Clampcam")
                .inner_size(width, height)
                .min_inner_size(720.0, 560.0)
                .center()
                .visible(false)
                .build()?;
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                show_window(&handle);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("창을 만들 수 없음");
    app.run(|app, event| match event {
        RunEvent::WindowEvent { event: WindowEvent::CloseRequested { api, .. }, .. } => {
            let state = app.state::<App>();
            let Ok(engine) = &state.engine else { return };
            // 물어보는 중에 다시 닫으면 그대로 끝냄. 화면이 답하지 못할 수 있음.
            if engine.is_live() && !state.asking.swap(true, SeqCst) {
                api.prevent_close();
                engine.tell(Message::Closing);
            }
        }
        RunEvent::Exit => {
            if let Ok(engine) = &app.state::<App>().engine {
                engine.stop();
            }
        }
        _ => {}
    });
    ExitCode::SUCCESS
}

/// 처음 여는 창의 크기. 작은 노트북에서 화면을 벗어나지 않게 함.
fn first_size(app: &AppHandle) -> (f64, f64) {
    let room = app.primary_monitor().ok().flatten().map(|m| m.work_area().size.to_logical::<f64>(m.scale_factor()));
    // 제목 줄이 들어갈 자리를 남김.
    room.map_or((1200.0, 780.0), |r| (1200f64.min(r.width - 40.0), 780f64.min(r.height - 60.0)))
}

fn record_panics(engine: Arc<Engine>) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        engine.log.add(&format!("내부 오류: {info}"));
        before(info);
    }));
}
