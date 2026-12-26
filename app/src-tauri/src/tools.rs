//! 케이블 연결에 필요한 `adb`를 Google에서 직접 받음. 재배포가 허용되지 않아 함께 넣지 않음.

use std::path::Path;

#[cfg(not(windows))]
pub fn download(_to: &Path) -> Result<(), String> {
    Err("Windows에서만 됩니다.".into())
}

#[cfg(windows)]
pub fn download(to: &Path) -> Result<(), String> {
    use std::fs;

    const FROM: &str = "https://dl.google.com/android/repository/platform-tools-latest-windows.zip";
    const FILES: [&str; 4] = ["adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll", "NOTICE.txt"];

    // 받다가 멈춰도 반쯤 받은 것을 쓰지 않게 다른 폴더에서 풀고 옮김.
    let work = to.with_extension("tmp");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let zip = work.join("tools.zip");
    let limits = ["--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--max-time", "600"];
    let result = run("curl.exe", |c| c.args(limits).arg("--output").arg(&zip).arg(FROM))
        .and_then(|()| {
            let files = FILES.map(|name| format!("platform-tools/{name}"));
            run("tar.exe", |c| c.arg("-xf").arg(&zip).arg("-C").arg(&work).args(files))
        })
        .and_then(|()| {
            let _ = fs::remove_dir_all(to);
            fs::rename(work.join("platform-tools"), to).map_err(|e| e.to_string())
        });
    let _ = fs::remove_dir_all(&work);
    result
}

/// Windows에 들어 있는 프로그램만 씀.
#[cfg(windows)]
fn run(
    program: &str,
    args: impl FnOnce(&mut std::process::Command) -> &mut std::process::Command,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut command = std::process::Command::new(Path::new(&system).join("System32").join(program));
    let out = args(command.creation_flags(CREATE_NO_WINDOW)).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}
