//! Files that the player gives to the launcher, by the dialog of the system or by dragging them over the window. Their
//! paths are kept here for the core. The page hears that there are some and says what they are for, so it cannot name
//! a file of its own choice. Tauri tells the page the paths of what is dragged all the same, in events of its own.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Mutex, PoisonError};

use mc_launcher_core::Core;
use mc_launcher_core::event::{Drag, Event};
use mc_launcher_core::text::Text;
use tauri::{AppHandle, DragDropEvent, Manager, Runtime, Window, WindowEvent};

/// What the dialog of the system asks for.
pub struct Question {
    /// What the player does with the files.
    pub title: Text,
    /// What the files are, and what their names end in, without the dot.
    pub kind: Text,
    pub ending: &'static str,
}

/// The files that the player chooses. It is empty when they choose none.
pub type Choosing = Pin<Box<dyn Future<Output = Vec<PathBuf>> + Send>>;

/// Asks the player for files.
pub type Chooser = Box<dyn Fn(Question) -> Choosing + Send + Sync>;

pub struct Files {
    pub choose: Chooser,
    /// What the player has dropped last, until a screen says what it is for.
    dropped: Mutex<Vec<PathBuf>>,
}

impl Files {
    pub fn new(choose: Chooser) -> Self {
        Self {
            choose,
            dropped: Mutex::default(),
        }
    }

    /// What the player has dropped. The next one who asks gets nothing.
    pub fn take_dropped(&self) -> Vec<PathBuf> {
        self.drop_instead(Vec::new())
    }

    fn drop_instead(&self, files: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut dropped = self.dropped.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut dropped, files)
    }
}

/// Hears what is dragged over the window.
pub fn hear_drags<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if let WindowEvent::DragDrop(event) = event {
        dragged(window.app_handle(), event);
    }
}

/// Keeps what is dropped, and tells the page how far a drag is.
pub fn dragged<R: Runtime>(app: &AppHandle<R>, event: &DragDropEvent) {
    let files = app.state::<Files>();
    let drag = match event {
        // Something else than files, such as a text.
        DragDropEvent::Enter { paths, .. } | DragDropEvent::Drop { paths, .. }
            if paths.is_empty() =>
        {
            return;
        }
        DragDropEvent::Enter { .. } => {
            // What no screen wanted is not what the next one gets.
            files.take_dropped();
            Drag::Over
        }
        DragDropEvent::Drop { paths, .. } => {
            files.drop_instead(paths.clone());
            Drag::Dropped
        }
        DragDropEvent::Leave => Drag::Gone,
        _ => return,
    };
    app.state::<Core>().send(Event::Drag(drag));
}
