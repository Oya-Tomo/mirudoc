use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::thread;

use typst_kit::watcher::Watcher;

use crate::render::{Health, Notify, Update};

pub fn spawn(
    lists: Receiver<Vec<PathBuf>>,
    mut on_change: impl FnMut() -> bool + Send + 'static,
    notify: Notify,
) {
    thread::spawn(move || {
        let mut watcher = match Watcher::new(None) {
            Ok(watcher) => watcher,
            Err(err) => {
                notify(Update::Health(Health::Broken(format!("watcher: {err}"))));
                return;
            }
        };
        while let Ok(list) = lists.recv() {
            let latest = lists.try_iter().last().unwrap_or(list);
            if let Err(err) = watcher.update(latest).and_then(|()| watcher.wait()) {
                notify(Update::Health(Health::Broken(format!("watcher: {err}"))));
                return;
            }
            if !on_change() {
                return;
            }
        }
    });
}
