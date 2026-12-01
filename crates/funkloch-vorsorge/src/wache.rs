//! Sauberes Beenden (wie in `funkloch-karte`): bei SIGTERM/SIGINT (Windows:
//! Strg+C/Schließen), wenn die Standardeingabe (eine Pipe vom Launcher)
//! geschlossen wird, und unter Unix, wenn der Elternprozess verschwindet.

use std::io::Read;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Startet alle Wächter. Jeder schickt einen Grund, sobald beendet werden soll.
pub fn start(tx: Sender<&'static str>) {
    let t = tx.clone();
    if let Err(e) = ctrlc::set_handler(move || {
        let _ = t.send("Signal zum Beenden erhalten");
    }) {
        eprintln!("funkloch-vorsorge: Signale können nicht abgefangen werden: {e}");
    }

    if stdin_is_pipe() {
        let t = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 256];
            let mut stdin = std::io::stdin().lock();
            loop {
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            let _ = t.send("Standardeingabe geschlossen (Launcher beendet)");
        });
    }

    #[cfg(unix)]
    {
        let start = std::os::unix::process::parent_id();
        if start > 1 {
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(1));
                if std::os::unix::process::parent_id() != start {
                    let _ = tx.send("Elternprozess beendet");
                    break;
                }
            });
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (tx, Duration::ZERO);
    }
}

/// Ist die Standardeingabe eine Pipe (oder ein Socket)? Nur dann bedeutet ihr
/// Ende, dass der Launcher weg ist. Ein Terminal oder `/dev/null` zählt nicht.
#[cfg(unix)]
fn stdin_is_pipe() -> bool {
    use std::os::fd::AsFd;
    use std::os::unix::fs::FileTypeExt;
    let Ok(fd) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return false;
    };
    std::fs::File::from(fd)
        .metadata()
        .map(|m| m.file_type().is_fifo() || m.file_type().is_socket())
        .unwrap_or(false)
}

#[cfg(windows)]
fn stdin_is_pipe() -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_PIPE};
    let handle = std::io::stdin().as_raw_handle();
    if handle.is_null() {
        return false;
    }
    // SAFETY: GetFileType liest nur den Typ eines (gültigen oder ungültigen) Handles.
    unsafe { GetFileType(handle) == FILE_TYPE_PIPE }
}

#[cfg(not(any(unix, windows)))]
fn stdin_is_pipe() -> bool {
    false
}
