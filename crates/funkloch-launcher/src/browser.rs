//! Eine Adresse im Standardbrowser öffnen – ohne zusätzliche Abhängigkeit.
//!
//! - macOS: `/usr/bin/open`
//! - Linux: `xdg-open`
//! - Windows: `ShellExecuteW` (kein Konsolenfenster, keine Shell-Auswertung der Adresse)

/// Öffnet `url` (nur `http://` – die Adresse stammt aus der ready-Zeile eines Moduls).
pub fn open(url: &str) -> std::io::Result<()> {
    if !url.starts_with("http://") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "only http:// addresses are opened",
        ));
    }
    open_impl(url)
}

#[cfg(target_os = "macos")]
fn open_impl(url: &str) -> std::io::Result<()> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(url)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("open: {status}")))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_impl(url: &str) -> std::io::Result<()> {
    // xdg-open kehrt bei manchen Desktops erst zurück, wenn der Browser
    // beendet wird – deshalb nicht warten, nur starten und später einsammeln.
    let mut child = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn open_impl(url: &str) -> std::io::Result<()> {
    use std::ffi::c_void;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut c_void,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (op, file) = (wide("open"), wide(url));
    // SAFETY: Alle Zeichenketten sind nullterminiert und leben während des Aufrufs.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Laut Dokumentation bedeutet ein Wert > 32 Erfolg.
    if r > 32 {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("ShellExecuteW: {r}")))
    }
}

#[cfg(not(any(unix, windows)))]
fn open_impl(_url: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "no browser support on this platform",
    ))
}
