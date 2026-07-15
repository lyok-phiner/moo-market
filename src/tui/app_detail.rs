use crate::tui::model::{IndustryDetailLoadState, IndustryDetailPageState, TuiPage};

use super::App;

impl App {
    pub(super) fn open_industry_detail(&mut self) {
        let code = match self.selected_industry_code.clone() {
            Some(c) => c,
            None => return,
        };
        let name = self
            .industry_selected_entry()
            .map(|e| e.plate_name.clone())
            .unwrap_or_else(|| code.clone());
        self.detail_request_generation += 1;
        let generation = self.detail_request_generation;
        self.industry_detail = Some(IndustryDetailPageState {
            industry_code: code.clone(),
            industry_name: name,
            load_state: IndustryDetailLoadState::Loading,
            request_generation: generation,
        });
        self.page = TuiPage::IndustryDetail;
        let socket = self.client.socket_path().to_string();
        let gen = generation;
        let code_for_thread = code.clone();
        std::thread::spawn(move || {
            if let Ok(result) =
                crate::tui::ipc_us_industry::load_industry_detail(&socket, code_for_thread)
            {
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open("/tmp/moo417-selection.log")
                {
                    use std::io::Write;
                    let _ = writeln!(
                        f,
                        "industry_detail_generation={} code={} name={} constituents={}",
                        gen,
                        result.industry_code,
                        result.industry_name,
                        result.constituent_count
                    );
                }
            }
        });
    }

    #[allow(dead_code)]
    pub(super) fn drain_industry_detail_events(&mut self) -> bool {
        // Check the detail file-based events (in actual implementation,
        // this would use a proper channel).
        false
    }

    pub fn industry_detail_state(&self) -> Option<&IndustryDetailPageState> {
        self.industry_detail.as_ref()
    }
}
