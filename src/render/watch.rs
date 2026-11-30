use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;

use typst_kit::watcher::Watcher;

use crate::render::{Command, Health, Notify, Update};

pub fn spawn(commands: Sender<Command>, notify: Notify) -> Sender<Vec<PathBuf>> {
    let (sender, lists) = mpsc::channel::<Vec<PathBuf>>();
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
            if commands.send(Command::Refresh).is_err() {
                return;
            }
        }
    });
    sender
}
