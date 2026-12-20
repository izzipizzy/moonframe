//! Room and creation rate limits for [`Browsers`]: how many pages a mod and
//! the app may keep at once, when a hidden page gives its place to a new one,
//! and how quickly a mod may start new web content processes.

use {
    super::{Browsers, Page},
    std::{
        collections::{HashMap, HashSet, VecDeque},
        rc::Rc,
        time::{Duration, Instant},
    },
};

/// Pages one mod can have at once, browsers and documents, and the whole app:
/// each runs web content processes. A page whose element is drawn no more (a
/// pane that closed, a tab not shown) is kept while there is room, so coming
/// back finds it as it was; once there is none, the one asked for longest ago
/// gives its place to a new one (see [`Browsers::make_room`]).
pub(super) const PER_MOD: usize = 4;
pub(super) const TOTAL: usize = 16;

/// New pages (browsers and documents) one mod, and the whole app, may start
/// within [`CREATE_WINDOW`]: a mod cycling ids or toggling folder storage in
/// a loop must not start web content processes without end.
pub(super) const CREATES_PER_MOD: usize = 12;
pub(super) const CREATES_TOTAL: usize = 24;
pub(super) const CREATE_WINDOW: Duration = Duration::from_secs(15);

/// Per-frame page accounting, retry tracking and creation rate limiting.
#[derive(Default)]
pub(super) struct Room {
    /// Counts the window's draws: each one asks for every page it shows,
    /// then takes them all (`Browsers::pages`).
    frame: u64,
    /// Owners refused at [`PER_MOD`] during this draw (may clear next draw if
    /// one of their pages was not drawn this frame).
    refused_mod: HashSet<String>,
    /// Owners refused at [`TOTAL`] during this draw (may clear next draw if
    /// any page was not drawn this frame).
    refused_total: HashSet<String>,
    /// Recent page creations per mod within [`CREATE_WINDOW`], oldest first.
    creates_by_mod: HashMap<String, VecDeque<Instant>>,
    /// Recent page creations app-wide within [`CREATE_WINDOW`], oldest first.
    creates_total: VecDeque<Instant>,
    #[cfg(test)]
    clock: Option<Instant>,
}

impl Room {
    pub(super) fn frame(&self) -> u64 {
        self.frame
    }

    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(now) = self.clock {
            return now;
        }
        Instant::now()
    }

    #[cfg(test)]
    pub(super) fn set_now(&mut self, now: Instant) {
        self.clock = Some(now);
    }

    /// Drops timestamps older than [`CREATE_WINDOW`] as of `now`.
    fn prune(&mut self, owner: &str, now: Instant) {
        while self
            .creates_total
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= CREATE_WINDOW)
        {
            self.creates_total.pop_front();
        }
        if let Some(recent) = self.creates_by_mod.get_mut(owner) {
            while recent
                .front()
                .is_some_and(|at| now.saturating_duration_since(*at) >= CREATE_WINDOW)
            {
                recent.pop_front();
            }
            if recent.is_empty() {
                self.creates_by_mod.remove(owner);
            }
        }
    }

    /// Whether `owner` and the app are within the page-creation rate limit.
    pub(super) fn can_create(&mut self, owner: &str) -> Result<(), String> {
        let now = self.now();
        self.prune(owner, now);
        if self
            .creates_by_mod
            .get(owner)
            .is_some_and(|recent| recent.len() >= CREATES_PER_MOD)
        {
            return Err(format!(
                "`{owner}` opened too many pages; try again shortly"
            ));
        }
        if self.creates_total.len() >= CREATES_TOTAL {
            return Err("the app opened too many pages; try again shortly".to_owned());
        }
        Ok(())
    }

    /// Records that `owner` started a new page now.
    pub(super) fn record_create(&mut self, owner: &str) {
        let now = self.now();
        self.prune(owner, now);
        self.creates_by_mod
            .entry(owner.to_owned())
            .or_default()
            .push_back(now);
        self.creates_total.push_back(now);
    }
}

impl Browsers {
    /// The page that was asked for longest ago among those `mine` picks,
    /// if no element asked for it in this draw or the one before: a page
    /// on screen was asked for in one of the two, whichever comes first in
    /// the tree.
    fn idle(&self, mine: impl Fn(&Page) -> bool) -> Option<String> {
        self.pages
            .iter()
            .filter(|(_, page)| mine(page) && page.asked.get().saturating_add(1) < self.room.frame)
            .min_by_key(|(_, page)| page.asked.get())
            .map(|(key, _)| key.clone())
    }

    /// Makes sure `owner` may start another page, and the app another: checks
    /// the creation rate limit first so a rate-limited mod never evicts idle
    /// pages, then evicts a page no element shows any more if a cap is full.
    /// Err when rate-limited or when every page is still on screen.
    pub(super) fn make_room(&mut self, owner: &str) -> Result<(), String> {
        self.room.can_create(owner)?;
        let mine = self
            .pages
            .values()
            .filter(|page| page.owner == owner)
            .count();
        if mine >= PER_MOD {
            match self.idle(|page| page.owner == owner) {
                Some(key) => self.close(&key),
                None => {
                    self.room.refused_mod.insert(owner.to_owned());
                    return Err(format!("`{owner}` already has {PER_MOD} pages"));
                },
            }
        }
        if self.pages.len() >= TOTAL {
            match self.idle(|_| true) {
                Some(key) => self.close(&key),
                None => {
                    self.room.refused_total.insert(owner.to_owned());
                    return Err(format!("the app already has {TOTAL} pages"));
                },
            }
        }
        Ok(())
    }

    /// Every page, for [`presenter`], and whether a page refused for lack of
    /// room this draw can try again on the next one (because a page no element
    /// asked for this frame just became idle). The window calls it once a
    /// draw, after its elements asked for theirs.
    pub(crate) fn pages(&mut self) -> (Vec<Rc<Page>>, bool) {
        self.room.frame = self.room.frame.saturating_add(1);
        let refused_mod: Vec<_> = self.room.refused_mod.drain().collect();
        let refused_total: Vec<_> = self.room.refused_total.drain().collect();
        let retry = refused_mod.iter().any(|owner| {
            self.room.can_create(owner).is_ok() && self.idle(|page| page.owner == *owner).is_some()
        }) || (!refused_total.is_empty()
            && self.idle(|_| true).is_some()
            && refused_total
                .iter()
                .any(|owner| self.room.can_create(owner).is_ok()));
        (self.pages.values().cloned().collect(), retry)
    }
}
