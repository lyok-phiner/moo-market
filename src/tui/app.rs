use std::{io, time::Duration};

use crossterm::event::{self, Event};
use ratatui::{backend::Backend, Terminal};

use super::{
    input::{map_key_event, Action},
    ipc::TuiIpcClient,
    model::{build_loaded_model, LoadedViewModel},
    render,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenState {
    Loading,
    Loaded(LoadedViewModel),
    Error { message: String },
}

pub struct App {
    client: TuiIpcClient,
    show_status: bool,
    selected: usize,
    current_group: Option<String>,
    state: ScreenState,
}

impl App {
    pub fn new(client: TuiIpcClient) -> Self {
        Self {
            client,
            show_status: true,
            selected: 0,
            current_group: None,
            state: ScreenState::Loading,
        }
    }

    pub fn load_initial(&mut self) {
        self.reload();
    }

    pub fn run<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> io::Result<()> {
        self.load_initial();
        loop {
            terminal.draw(|frame| render::draw(frame, self))?;
            if event::poll(Duration::from_millis(250))? {
                if let Event::Key(key) = event::read()? {
                    if let Some(action) = map_key_event(key) {
                        if self.apply(action) {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }

    pub fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => true,
            Action::Reload => {
                self.reload();
                false
            }
            Action::ToggleStatus => {
                self.show_status = !self.show_status;
                false
            }
            Action::MoveUp => {
                if self.selected > 0 {
                    self.selected -= 1;
                }
                false
            }
            Action::MoveDown => {
                let row_count = self.rows_len();
                if self.selected + 1 < row_count {
                    self.selected += 1;
                }
                false
            }
        }
    }

    pub fn reload(&mut self) {
        self.state = ScreenState::Loading;
        match self.client.load_watchlist(self.current_group.clone()) {
            Ok(load) => {
                let model = build_loaded_model("Connected", &load.status, &load.watchlist);
                if model.rows.is_empty() {
                    self.selected = 0;
                } else {
                    self.selected = self.selected.min(model.rows.len().saturating_sub(1));
                }
                self.state = ScreenState::Loaded(model);
            }
            Err(message) => {
                self.selected = 0;
                self.state = ScreenState::Error { message };
            }
        }
    }

    pub fn show_status(&self) -> bool {
        self.show_status
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn state(&self) -> &ScreenState {
        &self.state
    }

    pub fn socket_path(&self) -> &str {
        self.client.socket_path()
    }

    fn rows_len(&self) -> usize {
        match &self.state {
            ScreenState::Loaded(model) => model.rows.len(),
            ScreenState::Loading | ScreenState::Error { .. } => 0,
        }
    }
}
