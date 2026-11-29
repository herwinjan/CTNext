//! The Plug-ins window (a real macOS window, see plugins_mac.rs: what is installed, what
//! each may do, on/off, servers, defaults), what it asks for, and the plug-in settings of
//! a page (in the left column).

use super::*;
use crate::plugins::{self, Connection, Info, Review};
use crate::plugins_mac::{Card, ConnForm, NativePlugins, Req};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct PluginsWindow {
    /// Asked to show it (menu: Plug-ins…).
    pub open: bool,
    /// Asking before a plug-in may run: exactly the files shown (a copy, for one being
    /// added).
    ask: Option<Review>,
    native: Option<NativePlugins>,
    reqs: Arc<Mutex<Vec<Req>>>,
}

/// A connection being saved. Secrets typed go straight to the keychain; left empty, a
/// saved one stays.
struct ConnEdit {
    plugin: String,
    /// None: a new one.
    id: Option<String>,
    name: String,
    values: BTreeMap<String, String>,
    secrets: BTreeMap<String, String>,
}

impl CtnextApp {
    /// Shows the Plug-ins window when asked, does what was chosen in it, and keeps it up
    /// to date while it is open.
    pub(super) fn plugins_window(&mut self, ctx: &egui::Context, now: f64) {
        if self.plugins.open
            && self.screenshot.is_none()
            && let Some(mtm) = objc2::MainThreadMarker::new()
        {
            self.plugins.open = false;
            if self.plugins.native.is_none() {
                let c = ctx.clone();
                self.plugins.native = Some(NativePlugins::new(mtm, self.plugins.reqs.clone(), move || c.request_repaint()));
            }
            let cards = self.plugin_cards();
            if let Some(n) = &mut self.plugins.native {
                n.refresh(&cards);
                n.show();
            }
        }
        let reqs: Vec<Req> = std::mem::take(&mut *self.plugins.reqs.lk());
        for r in reqs {
            self.plugin_request(r, now);
        }
        if self.plugins.native.as_ref().is_some_and(|n| n.is_visible()) {
            let cards = self.plugin_cards();
            if let Some(n) = &mut self.plugins.native {
                n.refresh(&cards);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Whether the Plug-ins window is on screen (it counts for the Dock icon).
    pub(super) fn plugins_visible(&self) -> bool {
        self.plugins.native.as_ref().is_some_and(|n| n.is_visible())
    }

    fn plugin_cards(&self) -> Vec<Card> {
        plugins::list().into_iter().map(|info| Card { setup: self.cfg.plugins.get(&info.manifest.id).cloned(), info }).collect()
    }

    /// Something went wrong: said in the window (and in the log).
    fn plugin_problem(&mut self, title: &str, text: String) {
        self.log(format!("{title} {text}"));
        if let Some(n) = &self.plugins.native {
            n.inform(title, &text);
        }
    }

    fn plugin_request(&mut self, r: Req, now: f64) {
        match r {
            Req::On(id, on) => {
                let fp = plugins::current_fingerprint(&id).unwrap_or_default();
                let e = self.cfg.plugins.entry(id).or_default();
                e.on = on;
                if on {
                    e.fingerprint = fp;
                }
                self.plugin_setup_changed(now);
            }
            // read again now: what is shown is what gets allowed
            Req::Allow(id) => match plugins::review(&id) {
                Ok(r) => self.ask_allow(r),
                Err(e) => self.plugin_problem(t!("The plug-in can't be allowed."), e),
            },
            Req::Add => {
                if let Some(dir) = rfd::FileDialog::new().set_title(t!("Choose the plug-in's folder")).pick_folder() {
                    match plugins::prepare(&dir) {
                        Ok(r) => self.ask_allow(r),
                        Err(e) => self.plugin_problem(t!("This is not a plug-in."), e),
                    }
                }
            }
            Req::AllowAnswer(yes) => {
                let Some(review) = self.plugins.ask.take() else { return };
                if !yes {
                    plugins::discard(&review);
                    return;
                }
                // allowed: exactly the files that were shown
                match plugins::install(&review) {
                    Ok(fp) => {
                        let m = &review.manifest;
                        let e = self.cfg.plugins.entry(m.id.clone()).or_default();
                        e.on = true;
                        e.fingerprint = fp;
                        self.plugin_setup_changed(now);
                        self.log(t!("Plug-in {p0} allowed", p0 = m.tr(&m.name)));
                    }
                    Err(e) => self.plugin_problem(t!("The plug-in was not added."), e),
                }
            }
            Req::Default(id, key, value) => {
                let allowed = plugins::list().iter().any(|i| i.manifest.id == id && i.allowed);
                let e = self.cfg.plugins.entry(id).or_insert_with(|| plugins::Setup { on: allowed, ..Default::default() });
                if value.is_empty() {
                    e.defaults.remove(&key);
                } else {
                    e.defaults.insert(key, value);
                }
                self.plugin_setup_changed(now);
            }
            Req::Buzz(id, on) => {
                let allowed = plugins::list().iter().any(|i| i.manifest.id == id && i.allowed);
                self.cfg.plugins.entry(id).or_insert_with(|| plugins::Setup { on: allowed, ..Default::default() }).no_buzz = !on;
                self.plugin_setup_changed(now);
            }
            Req::Restart(id) => plugins::restart(&id),
            Req::AskRemove(id, name) => {
                if let Some(n) = &self.plugins.native {
                    n.ask_remove(&id, &name);
                }
            }
            Req::Remove(id) => {
                // its secrets go too (asked now: afterwards its description is gone)
                let secrets = secret_accounts(&id, self.cfg.plugins.get(&id));
                match plugins::remove(&id) {
                    Ok(()) => {
                        for account in secrets {
                            let _ = crate::secrets::delete(&account);
                        }
                        self.cfg.plugins.remove(&id);
                        self.plugin_setup_changed(now);
                    }
                    Err(e) => self.plugin_problem(t!("Not removed."), e),
                }
            }
            Req::OpenFolder => {
                let _ = std::fs::create_dir_all(plugins::user_dir());
                let _ = std::process::Command::new("open").arg(plugins::user_dir()).spawn();
            }
            Req::ShowInFinder(dir) => {
                let _ = std::process::Command::new("open").arg(dir).spawn();
            }
            Req::ConnEdit(plugin, id) => {
                if let (Some(form), Some(m)) = (self.conn_form(&plugin, id), plugins::manifest(&plugin))
                    && let Some(n) = &mut self.plugins.native
                {
                    n.edit_connection(form, &m);
                }
            }
            Req::ConnDefault(plugin, id) => {
                if let Some(e) = self.cfg.plugins.get_mut(&plugin) {
                    e.default_connection = id;
                    self.plugin_setup_changed(now);
                }
            }
            Req::AskConnRemove(plugin, id, name) => {
                if let Some(n) = &self.plugins.native {
                    n.ask_remove_connection(&plugin, &id, &name);
                }
            }
            Req::ConnRemove(plugin, id) => {
                if let Some(setup) = self.cfg.plugins.get_mut(&plugin) {
                    setup.connections.retain(|c| c.id != id);
                    if setup.default_connection == id {
                        setup.default_connection = setup.connections.first().map(|c| c.id.clone()).unwrap_or_default();
                    }
                    forget_secrets(&plugin, &id);
                    self.plugin_setup_changed(now);
                }
            }
            Req::ConnSave { plugin, id, name, values, secrets } => {
                if let Some(spec) = plugins::manifest(&plugin).and_then(|m| m.connections.clone()) {
                    self.save_connection(ConnEdit { plugin, id, name, values, secrets }, &spec, now);
                }
            }
        }
    }

    /// Asks "Allow this plug-in?" about exactly these files.
    fn ask_allow(&mut self, r: Review) {
        if let Some(old) = self.plugins.ask.take() {
            plugins::discard(&old);
        }
        if let Some(n) = &self.plugins.native {
            n.ask_allow(&r.manifest);
        }
        self.plugins.ask = Some(r);
    }

    /// A connection to edit: an existing one, or a new one with the fields' defaults.
    fn conn_form(&self, plugin: &str, id: Option<String>) -> Option<ConnForm> {
        let m = plugins::manifest(plugin)?;
        let spec = m.connections.as_ref()?;
        let existing = id.as_ref().and_then(|id| self.cfg.plugins.get(plugin)?.connections.iter().find(|c| c.id == *id).cloned());
        let (name, values) = match &existing {
            Some(c) => (c.name.clone(), c.values.clone()),
            None => {
                let n = self.cfg.plugins.get(plugin).map(|s| s.connections.len()).unwrap_or(0);
                let name = if n == 0 { m.tr(&spec.name).to_string() } else { format!("{} {}", m.tr(&spec.name), n + 1) };
                (name, spec.fields.iter().filter(|f| f.kind != "secret" && !f.default.is_empty()).map(|f| (f.id.clone(), f.default.clone())).collect())
            }
        };
        let saved: BTreeSet<String> = match &existing {
            Some(c) => spec
                .fields
                .iter()
                .filter(|f| f.kind == "secret")
                .filter(|f| crate::secrets::get(&crate::secrets::account(plugin, &c.id, &f.id)).is_some_and(|s| !s.is_empty()))
                .map(|f| f.id.clone())
                .collect(),
            None => BTreeSet::new(),
        };
        Some(ConnForm { plugin: plugin.to_string(), id, name, values, saved })
    }

    fn save_connection(&mut self, e: ConnEdit, spec: &plugins::ConnSpec, now: f64) {
        let id = e.id.clone().unwrap_or_else(new_connection_id);
        // the secrets first: when the keychain refuses, nothing is saved
        for f in spec.fields.iter().filter(|f| f.kind == "secret") {
            let typed = e.secrets.get(&f.id).map(|s| s.trim()).unwrap_or("");
            if typed.is_empty() {
                continue;
            }
            if let Err(err) = crate::secrets::set(&crate::secrets::account(&e.plugin, &id, &f.id), typed) {
                let text = t!("Not saved: the keychain refused the key ({e})", e = err);
                self.plugin_problem(t!("Not saved."), text);
                return;
            }
        }
        let allowed = plugins::list().iter().any(|i| i.manifest.id == e.plugin && i.allowed);
        let setup = self.cfg.plugins.entry(e.plugin.clone()).or_insert_with(|| plugins::Setup { on: allowed, ..Default::default() });
        let name = if e.name.trim().is_empty() { spec.name.clone() } else { e.name.trim().to_string() };
        // only the plain fields go in the settings file
        let values: BTreeMap<String, String> = e
            .values
            .into_iter()
            .filter(|(k, v)| !v.trim().is_empty() && spec.fields.iter().any(|f| f.id == *k && f.kind != "secret"))
            .map(|(k, v)| (k, v.trim().to_string()))
            .collect();
        let c = Connection { id: id.clone(), name, values };
        match setup.connections.iter_mut().find(|x| x.id == id) {
            Some(x) => *x = c,
            None => setup.connections.push(c),
        }
        if setup.default_connection.is_empty() {
            setup.default_connection = id;
        }
        self.plugin_setup_changed(now);
    }

    fn plugin_setup_changed(&mut self, now: f64) {
        plugins::set_setup(self.cfg.plugins.clone());
        self.engine.send(EngineIn::Redraw);
        if self.screenshot.is_none() {
            self.save_at = Some(now + 0.5);
        }
    }

    /// In the left column: the plug-in settings of this page (only for plug-ins the
    /// profile uses), e.g. which B&O device its buttons are for.
    pub(super) fn page_plugin_settings(&mut self, ui: &mut egui::Ui, now: f64) {
        let used: Vec<Info> =
            plugins::list().into_iter().filter(|i| i.allowed && !i.manifest.page_settings.is_empty() && self.prof().uses_plugin(&i.manifest.id)).collect();
        if used.is_empty() {
            return;
        }
        ui.add_space(10.0);
        section(ui, t!("THIS PAGE"));
        let (pi, pg) = (self.profile, self.page);
        for info in used {
            let m = &info.manifest;
            let defaults = self.cfg.plugins.get(&m.id).map(|s| s.defaults.clone()).unwrap_or_default();
            for s in &m.page_settings {
                ui.label(egui::RichText::new(m.tr(&s.name)).small().color(Color32::GRAY));
                // "default" says which one that is
                let default_value = if s.choices == plugins::CONNECTIONS_LIST {
                    self.cfg.plugins.get(&m.id).and_then(|x| x.connection("")).map(|c| c.id.clone()).unwrap_or_default()
                } else {
                    defaults.get(&s.id).cloned().unwrap_or_default()
                };
                let default_label = if default_value.is_empty() {
                    t!("Default").to_string()
                } else {
                    let name = match plugins::choices(&m.id, &s.choices, &BTreeMap::new()) {
                        plugins::Choices::Ready(items) => items.into_iter().find(|c| c.value == default_value).map(|c| c.label),
                        _ => None,
                    };
                    t!("Default ({p0})", p0 = name.unwrap_or(default_value))
                };
                let Some(page) = self.cfg.profiles.get(pi).and_then(|p| p.pages.get(pg)) else { return };
                let mut v = page.plugins.get(&m.id).and_then(|x| x.get(&s.id)).cloned().unwrap_or_default();
                if plugin_param(ui, &format!("page-plugin-{pi}-{pg}-{}-{}", m.id, s.id), m, s, &mut v, &BTreeMap::new(), Some(default_label)) {
                    let page = &mut self.cfg.profiles[pi].pages[pg];
                    let own = page.plugins.entry(m.id.clone()).or_default();
                    if v.is_empty() {
                        own.remove(&s.id);
                    } else {
                        own.insert(s.id.clone(), v);
                    }
                    if own.is_empty() {
                        page.plugins.remove(&m.id);
                    }
                    self.changed(now);
                }
            }
        }
    }
}

/// A new connection's id: short, and not the same as another's.
fn new_connection_id() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    format!("c{:x}", (n as u64) ^ ((n >> 64) as u64))
}

/// The keychain accounts of a plug-in's secrets: of one connection, or (None) of all.
fn secret_accounts_of(plugin: &str, connections: &[&str]) -> Vec<String> {
    let Some(m) = plugins::manifest(plugin) else { return Vec::new() };
    let fields: Vec<String> = m.connections.iter().flat_map(|c| &c.fields).filter(|f| f.kind == "secret").map(|f| f.id.clone()).collect();
    connections.iter().flat_map(|c| fields.iter().map(move |f| crate::secrets::account(plugin, c, f))).collect()
}

fn secret_accounts(plugin: &str, setup: Option<&plugins::Setup>) -> Vec<String> {
    let ids: Vec<&str> = setup.map(|s| s.connections.iter().map(|c| c.id.as_str()).collect()).unwrap_or_default();
    secret_accounts_of(plugin, &ids)
}

/// Removes the saved secrets of a connection.
fn forget_secrets(plugin: &str, connection: &str) {
    for account in secret_accounts_of(plugin, &[connection]) {
        let _ = crate::secrets::delete(&account);
    }
}
