//! Neustart nach einer Selbstaktualisierung.

use std::ffi::OsString;
use std::process::Command;

use funkloch_core::selfupdate::Target;

/// Startet die (neue) Version mit denselben Argumenten. Das aufrufende
/// Fenster schließt sich danach selbst.
pub fn restart(target: &Target) -> std::io::Result<()> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    #[cfg(target_os = "macos")]
    if let Target::MacBundle { bundle, .. } = target {
        // Über LaunchServices starten, damit Dock und Menüleiste stimmen.
        // `-n`: neue Instanz, auch wenn diese hier noch kurz läuft.
        Command::new("/usr/bin/open")
            .arg("-n")
            .arg(bundle)
            .arg("--args")
            .args(&args)
            .spawn()?;
        return Ok(());
    }
    Command::new(target.program()).args(&args).spawn()?;
    Ok(())
}
