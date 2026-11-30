use std::io;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use color_eyre::eyre::Result;
use ratatui::crossterm::event::{self, Event as TerminalEvent, KeyEvent, KeyEventKind, MouseEvent};

use crate::render::{Notify, Update};

pub enum Event {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Update(Update),
    Error(io::Error),
}

pub struct EventHandler {
    sender: Sender<Event>,
    receiver: Receiver<Event>,
}

impl EventHandler {
    #[expect(
        clippy::new_without_default,
        reason = "creating a handler starts a thread, which a default value should not do"
    )]
    pub fn new() -> Self {
        let (sender, receiver) = mpsc::channel();
        let input = sender.clone();
        thread::spawn(move || {
            loop {
                let event = match event::read() {
                    Ok(TerminalEvent::Key(key_event)) if key_event.kind == KeyEventKind::Press => {
                        Event::Key(key_event)
                    }
                    Ok(TerminalEvent::Mouse(mouse_event)) => Event::Mouse(mouse_event),
                    Ok(TerminalEvent::Resize(width, height)) => Event::Resize(width, height),
                    Ok(_) => continue,
                    Err(err) => {
                        let _ = input.send(Event::Error(err));
                        return;
                    }
                };
                if input.send(event).is_err() {
                    return;
                }
            }
        });
        Self { sender, receiver }
    }

    pub fn notify(&self) -> Notify {
        let sender = self.sender.clone();
        Arc::new(move |update| {
            let _ = sender.send(Event::Update(update));
        })
    }

    pub fn next(&self) -> Result<Event> {
        Ok(self.receiver.recv()?)
    }

    pub fn pending(&self) -> impl Iterator<Item = Event> + '_ {
        self.receiver.try_iter()
    }
}
