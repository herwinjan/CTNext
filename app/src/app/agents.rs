//! AI agents setting up the console (see `crate::mcp`): the door is open while the
//! owner has switched it on, and each call that comes through it is done here, where
//! the settings live.

use super::*;
use crate::mcp::{Outcome, server::Server};

/// A backup of the settings is made before an agent's change, unless one was made for
/// an agent this short ago (one piece of work is many calls).
const BACKUP_EVERY: f64 = 600.0;

impl CtnextApp {
    /// Opens or closes the door as the setting says, and does the calls that wait.
    pub(super) fn agent_calls(&mut self, ctx: &egui::Context, now: f64) {
        let wanted = self.cfg.agent_access && self.screenshot.is_none();
        if !wanted {
            // closing it also takes the socket away: nothing can reach CTnext
            self.agents = None;
            return;
        }
        if self.agents.is_none() && !self.agents_failed {
            let wake = ctx.clone();
            match Server::start(crate::mcp::server::path(), move || wake.request_repaint()) {
                Ok(s) => {
                    self.agents = Some(s);
                    self.log(t!("AI agents can set up the console now"));
                }
                Err(e) => {
                    // said once, not every pass
                    self.agents_failed = true;
                    self.log(t!("AI agents cannot reach CTnext: {e}", e = e));
                }
            }
        }
        while let Some(job) = self.agents.as_ref().and_then(Server::next) {
            let plugins: Vec<_> = crate::plugins::list().into_iter().filter(|p| p.allowed).map(|p| p.manifest).collect();
            let (ok, text) = match crate::mcp::call(&self.cfg.profiles, (self.profile, self.page), self.model(), &plugins, &job.request) {
                Ok(Outcome::Read(text)) => (true, text),
                Ok(Outcome::Change { profiles, said, profile, review }) => {
                    if !review.is_empty() && !agent_allowed(&review) {
                        self.log(t!("AI agent: actions that start something were refused"));
                        (false, "The owner refused these actions in CTnext. Nothing of this call was changed.".to_string())
                    } else {
                        self.agent_backup(now);
                        self.cfg.profiles = profiles;
                        self.page = self.page.min(self.prof().pages.len() - 1);
                        self.changed(now);
                        self.log(t!("An AI agent changed profile \"{name}\" (undo with ⌘Z)", name = profile));
                        (true, said)
                    }
                }
                Err(e) => (false, e),
            };
            job.answer(ok, text);
        }
    }

    /// The settings as they are on disk now, kept aside before an agent changes them.
    fn agent_backup(&mut self, now: f64) {
        if self.agent_backup_at.is_some_and(|at| now - at < BACKUP_EVERY) {
            return;
        }
        self.agent_backup_at = Some(now);
        if let Err(e) = crate::config::backup::make(&Config::path()) {
            self.log(t!("Making a backup failed: {e}", e = e));
        }
    }
}

/// Asks the owner about actions an agent wants to set that start something. Asked in a
/// window of macOS itself; the safe answer is the first button.
fn agent_allowed(found: &[crate::config::Finding]) -> bool {
    /// So many are listed in full; a question taller than the screen cannot be read.
    const LISTED: usize = 10;
    let n = found.len();
    let mut text = format!(
        "{}\n",
        t!(
            "An AI agent wants to set {n} action(s) that start an app, command, script or link, type text, or work through a plug-in. Below is what really happens. Only allow them if you know what they do.",
            n = n
        )
    );
    for f in found.iter().take(LISTED) {
        let detail: String = f.what.chars().take(400).collect();
        text.push_str(&format!("\n{}\n{detail}{}\n", f.place, if detail.len() < f.what.len() { "…" } else { "" }));
    }
    if n > LISTED {
        text.push_str(&format!("\n{}\n", t!("… and {n} more that do not fit here.", n = n - LISTED)));
    }
    text.push_str(&format!("\n{}", t!("Refuse: nothing of this request of the agent is set.")));
    let (refuse, allow) = (t!("Refuse").to_string(), t!("Allow").to_string());
    // CTnext may be in the background: the question must not hide behind other windows
    crate::tray::activate_app();
    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(t!("An AI agent wants to set actions that start something"))
        .set_description(text)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(refuse, allow.clone()))
        .show();
    // Esc, closing it, or anything unexpected: refused
    matches!(answer, rfd::MessageDialogResult::Custom(chosen) if chosen == allow)
}
