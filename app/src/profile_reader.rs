//! Read-only view of the imported original Loupedeck profile (see lp5.rs): what each
//! page, wheel and action of it does. Looking at it changes nothing.
use eframe::egui;

pub struct Reader {
    pub open: bool,
    /// read when the window opens (and after a new import)
    data: Option<crate::lp5::Original>,
    loaded: bool,
    query: String,
    selected: usize,
}

impl Reader {
    pub fn new() -> Self {
        Self { open: std::env::args().any(|a| a == "--profile-preview"), data: None, loaded: false, query: String::new(), selected: 0 }
    }

    /// Read the imported profile again next time (after an import).
    pub fn reload(&mut self) {
        self.loaded = false;
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.data = crate::lrc_layout::original();
            self.loaded = true;
            self.selected = 0;
        }
        let mut open = self.open;
        egui::Window::new(t!("Your original Loupedeck profile"))
            .open(&mut open).default_pos([270.0, 60.0]).default_size([990.0, 720.0])
            .show(ctx, |ui| {
                let Some(data) = &self.data else {
                    ui.label(t!("No original profile imported yet. Choose File → Import Original Loupedeck Profile… and pick the .lp5 file you exported from the Loupedeck software."));
                    return;
                };
                ui.heading(&data.name);
                ui.label(t!("What the buttons of your original profile do. Search for 'Exposure', for example, and pick a part on the left to read it on the right. Looking at this changes nothing."));
                ui.horizontal(|ui| {
                    ui.label(t!("Search"));
                    ui.text_edit_singleline(&mut self.query);
                    if ui.button(t!("Clear")).clicked() { self.query.clear(); }
                });
                ui.separator();
                let q = self.query.to_lowercase();
                ui.columns(2, |cols| {
                    egui::ScrollArea::vertical().id_salt("lrc_list").max_height(570.0).show(&mut cols[0], |ui| {
                        let mut found = 0;
                        for (i, p) in data.parts.iter().enumerate() {
                            let title = format!("{} / {}\n{}", p.mode, p.kind, p.name.replace("\\n", " "));
                            if !q.is_empty() && !format!("{title} {}", p.raw).to_lowercase().contains(&q) { continue; }
                            found += 1;
                            if ui.selectable_label(i == self.selected, title).clicked() { self.selected = i; }
                            ui.separator();
                        }
                        if found == 0 { ui.label(t!("No assignments found.")); }
                    });
                    if let Some(p) = data.parts.get(self.selected) {
                        let text = serde_json::to_string_pretty(&p.raw).unwrap_or_default();
                        cols[1].heading(p.name.replace("\\n", " "));
                        cols[1].label(format!("{} · {}", p.mode, p.kind));
                        if cols[1].button(t!("Copy this layout")).clicked() { ctx.copy_text(text.clone()); }
                        egui::ScrollArea::both().id_salt(("lrc_detail", self.selected)).max_height(515.0).show(&mut cols[1], |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(text).monospace()).wrap());
                        });
                    }
                });
            });
        self.open = open;
    }
}
