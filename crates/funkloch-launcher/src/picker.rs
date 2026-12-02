//! Nativer Dialog „Ordner wählen …“ bzw. „Datei wählen …“ (über `rfd`), ohne
//! die Oberfläche einzufrieren.
//!
//! Der Dialog wird im Hauptthread angelegt (Pflicht unter macOS) und in einem
//! eigenen Thread abgewartet. Das Ergebnis kommt über einen Kanal zurück.
//! Gibt es kein Auswahlfenster (z. B. Linux ohne Desktop-Portal und ohne
//! zenity), liefert `rfd` sofort „nichts gewählt“ – das wird als „nicht
//! verfügbar“ gemeldet, damit die Oberfläche auf die Pfadeingabe verweist.

use std::future::Future;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use eframe::egui;

/// Kürzer als jede echte Auswahl durch einen Menschen.
const NO_DIALOG_THRESHOLD: Duration = Duration::from_millis(300);

/// Ergebnis der Auswahl.
pub enum Picked {
    /// Ordner gewählt.
    Folder(PathBuf),
    /// Datei gewählt ([`Picker::open_file`]).
    File(PathBuf),
    /// Abgebrochen.
    Cancelled,
    /// Kein Auswahlfenster verfügbar.
    Unavailable,
}

/// Ein offener Dialog.
pub struct Picker {
    rx: Receiver<Picked>,
}

impl Picker {
    /// Öffnet den Dialog „Ordner wählen“. Muss im Hauptthread aufgerufen werden.
    pub fn open(title: &str, ctx: egui::Context) -> Self {
        let future = rfd::AsyncFileDialog::new().set_title(title).pick_folder();
        Self::wait(future, Picked::Folder, ctx)
    }

    /// Öffnet den Dialog „Datei wählen“ mit einem Filter auf Dateiendungen
    /// (`name` beschreibt sie). Muss im Hauptthread aufgerufen werden.
    pub fn open_file(title: &str, name: &str, extensions: &[&str], ctx: egui::Context) -> Self {
        let future = rfd::AsyncFileDialog::new()
            .set_title(title)
            .add_filter(name, extensions)
            .pick_file();
        Self::wait(future, Picked::File, ctx)
    }

    fn wait<F>(future: F, wrap: fn(PathBuf) -> Picked, ctx: egui::Context) -> Self
    where
        F: Future<Output = Option<rfd::FileHandle>> + Send + 'static,
    {
        let (tx, rx) = channel();
        let started = Instant::now();
        let spawned = std::thread::Builder::new()
            .name("folder-dialog".into())
            .spawn(move || {
                let picked = match block_on(future) {
                    Some(h) => wrap(h.path().to_path_buf()),
                    None if started.elapsed() < NO_DIALOG_THRESHOLD => Picked::Unavailable,
                    None => Picked::Cancelled,
                };
                let _ = tx.send(picked);
                ctx.request_repaint();
            });
        if spawned.is_err() {
            let (tx, rx2) = channel();
            let _ = tx.send(Picked::Unavailable);
            return Self { rx: rx2 };
        }
        Self { rx }
    }

    /// Ergebnis, sobald da (blockiert nicht).
    pub fn poll(&self) -> Option<Picked> {
        match self.rx.try_recv() {
            Ok(p) => Some(p),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Picked::Unavailable),
        }
    }
}

/// Weckt den wartenden Thread.
struct ThreadWaker(std::thread::Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Minimaler Executor: wartet auf ein einzelnes Future.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::park(),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn block_on_runs_ready_future() {
        assert_eq!(super::block_on(async { 42 }), 42);
    }
}
