//! The feed: which page is in front, which page waits, and what a gesture does.
//!
//! The Android shell sends events and carries out the returned commands. It
//! makes no decisions of its own.

use crate::mixer;
use crate::profile::{self, Profile, Video};
use crate::site::{Site, may_open};
use crate::update;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A site that shows no new video after this time wants something from the user.
const MOVE_TIMEOUT: u64 = 6_000;
/// A page stays drawn this long after its next video loaded, so its first frame is ready.
const SETTLE: u64 = 700;
/// A page whose next video still loads after this time waits for its turn anyway.
const SLOW_VIDEO: u64 = 8_000;
/// How long a page may take for its first video.
const LOAD_TIMEOUT: u64 = 20_000;
/// Short gaps, such as a page change, do not bring up the site's own controls.
const TROUBLE_DELAY: u64 = 1_500;
/// A connected site that stopped starts over after this time.
const RESTART: u64 = 20_000;
const BACK_TIMEOUT: u64 = 1_500;
const SAVE_EVERY: u64 = 15_000;

/// Report of page.js.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PageState {
    key: String,
    feed: bool,
    blocked: bool,
    loaded: bool,
    paused: bool,
    time: f64,
    duration: f64,
    watched: f64,
    author: String,
    name: String,
    avatar: String,
    caption: String,
    poster: String,
    url: String,
    label: String,
    ad: bool,
    likes: String,
    comments: String,
    liked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Cmd {
    Load {
        site: Site,
        url: String,
    },
    Eval {
        site: Site,
        js: String,
    },
    /// The page that a drag pulls in; None when nothing waits.
    Peek {
        site: Option<Site>,
    },
    /// `cut`, `up`, or `wait_up` / `wait_down`: the old video leaves, the new one
    /// comes in after `Reveal`.
    Front {
        site: Site,
        via: &'static str,
    },
    Reveal,
    /// Pages that are not drawn cost no processor time.
    Show {
        site: Site,
        on: bool,
    },
    Share {
        text: String,
    },
    Notice {
        text: String,
    },
    /// Keeps a picture for the lists; the sites' links expire.
    Keep {
        url: String,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Event {
    Start,
    Tick,
    Foreground {
        on: bool,
        #[serde(default)]
        offset: i32,
    },
    Injected {
        site: Site,
    },
    Page {
        site: Site,
        state: Box<PageState>,
    },
    Url {
        site: Site,
        url: String,
    },
    Accounts {
        signed: BTreeMap<Site, bool>,
    },
    Drag {
        up: bool,
    },
    Drop {
        up: bool,
        commit: bool,
    },
    Settled,
    Toggle,
    Mute,
    Like {
        #[serde(default)]
        only_on: bool,
    },
    Save,
    Dislike,
    Comments,
    Share,
    Author,
    Seek {
        part: f64,
    },
    OpenSite {
        site: Site,
    },
    SignIn {
        site: Site,
    },
    CloseSite,
    Play {
        site: Site,
        url: String,
    },
    Remove {
        list: String,
        url: String,
    },
    Boost {
        site: Site,
        value: f64,
    },
    Profile {
        name: String,
        handle: String,
        bio: String,
        color: u8,
    },
    Theme {
        value: String,
    },
    Finish,
    ResetTaste,
    ClearHistory,
    SignedOut,
    View {
        what: String,
    },
}

#[derive(Default)]
struct Page {
    state: PageState,
    /// Set while the site loads or moves to its next video.
    busy: Option<u64>,
    /// Video from which the site has to move on.
    from: String,
    /// When the next video was first seen loaded.
    loaded_at: Option<u64>,
    /// Video on which the site stopped, for example because it wants a sign-in.
    stuck: Option<String>,
    stuck_at: u64,
    /// Loads in a row that ended without a feed, such as a server error page.
    failed: u32,
    /// The user knows that the site stopped.
    warned: bool,
    signing_in: bool,
    signed: bool,
    told: bool,
    shown: bool,
}

struct Wait {
    from: String,
    since: Option<u64>,
    step: i32,
    /// Key and address of the last video, for a site that cannot scroll back to it.
    want: Option<(String, String)>,
}

pub struct App {
    file: PathBuf,
    profile: Profile,
    pages: BTreeMap<Site, Page>,
    front: Option<Site>,
    /// Chosen when a drag starts.
    peek: Option<Site>,
    /// Page that still slides out.
    leaving: Option<Site>,
    wait: Option<Wait>,
    /// The videos before this one: site, key and address.
    back: Vec<(Site, String, String)>,
    /// The user looks at the site itself.
    open: bool,
    trouble: Option<u64>,
    started: u64,
    active: bool,
    offset: i32,
    seed: u64,
    dirty: bool,
    saved_at: u64,
    cmds: Vec<Cmd>,
}

impl App {
    pub fn open(dir: &Path, now: u64) -> App {
        let file = dir.join("profile.json");
        App {
            profile: Profile::load(&file, now),
            file,
            pages: Site::ALL.map(|s| (s, Page::default())).into(),
            front: None,
            peek: None,
            leaving: None,
            wait: None,
            back: vec![],
            open: false,
            trouble: None,
            started: now,
            active: true,
            offset: 0,
            seed: now | 1,
            dirty: false,
            saved_at: now,
            cmds: vec![],
        }
    }

    pub fn handle_json(&mut self, event: &str, now: u64) -> String {
        match serde_json::from_str::<Event>(event) {
            Ok(e) => {
                let view = self.handle(e, now);
                let cmds = std::mem::take(&mut self.cmds);
                json!({ "cmds": cmds, "ui": self.ui(now), "view": view }).to_string()
            }
            Err(e) => json!({ "error": e.to_string() }).to_string(),
        }
    }

    // ------------------------------------------------------------------ helpers

    fn page(&mut self, s: Site) -> &mut Page {
        self.pages.entry(s).or_default()
    }

    fn enabled(&self, s: Site) -> bool {
        self.profile.mixer.boost[&s] > 0.0
    }

    /// The page shows a new video and waits for its turn.
    fn ready(&self, s: Site) -> bool {
        let p = &self.pages[&s];
        self.enabled(s) && p.busy.is_none() && playable(p)
    }

    fn roll(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn eval(&mut self, site: Site, js: impl Into<String>) {
        self.cmds.push(Cmd::Eval { site, js: js.into() });
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.cmds.push(Cmd::Notice { text: text.into() });
    }

    fn load(&mut self, site: Site, url: String, now: u64) {
        let p = self.page(site);
        p.state = PageState::default();
        p.busy = Some(now);
        p.from.clear();
        p.loaded_at = None;
        p.stuck = None;
        self.cmds.push(Cmd::Load { site, url });
    }

    fn topics(&self, s: Site) -> Vec<String> {
        let v = &self.pages[&s].state;
        mixer::topics_of(s, &v.author, &v.caption)
    }

    fn video(&self, s: Site, now: u64) -> Video {
        let v = &self.pages[&s].state;
        Video {
            site: Some(s),
            url: v.url.clone(),
            // A video by several creators has only their names.
            author: if v.author.is_empty() { v.name.trim_start_matches('@').into() } else { v.author.clone() },
            caption: v.caption.clone(),
            poster: v.poster.clone(),
            at: now,
        }
    }

    // ------------------------------------------------------------------- events

    fn handle(&mut self, event: Event, now: u64) -> Value {
        match event {
            Event::Start => {
                // Also after the page process died: everything starts again.
                for s in Site::ALL {
                    let signed = self.page(s).signed;
                    self.pages.insert(s, Page { signed, ..Page::default() });
                }
                (self.front, self.peek, self.leaving, self.wait, self.trouble) = (None, None, None, None, None);
                self.back.clear();
                self.open = false;
                for s in Site::ALL {
                    if self.enabled(s) {
                        self.load(s, s.feed_url().into(), now);
                    }
                }
                self.started = now;
            }
            Event::Tick => {}
            Event::Foreground { on, offset } => {
                self.active = on;
                self.offset = offset;
                if let Some(f) = self.front {
                    self.eval(f, format!("active({on})"));
                }
                if !on {
                    self.save(now);
                }
            }
            Event::Injected { site } => {
                // Between a swipe and its end the old video is still leaving.
                let leaving = self.wait.as_ref().is_some_and(|w| w.since.is_none());
                let on = self.active && self.front == Some(site) && !leaving;
                let clean = !(self.open && self.front == Some(site));
                self.eval(site, format!("mute({})", self.profile.muted));
                self.eval(site, format!("clean({clean})"));
                self.eval(site, format!("active({on})"));
            }
            Event::Page { site, state } => self.on_page(site, *state, now),
            Event::Url { site, url } => {
                // After sign-in a site opens its home page, not its video feed.
                if self.pages[&site].signing_in && site.is_home(&url) {
                    self.page(site).signing_in = false;
                    self.load(site, site.feed_url().into(), now);
                    self.open = false;
                }
            }
            Event::Accounts { signed } => {
                for (s, on) in signed {
                    self.page(s).signed = on;
                }
            }
            Event::Drag { up } => self.on_drag(up),
            Event::Drop { up, commit } => {
                if commit && self.wait.is_none() {
                    self.on_swipe(up, now);
                }
            }
            Event::Settled => self.on_settled(now),
            Event::Toggle => self.eval_front("toggle()"),
            Event::Mute => {
                self.profile.muted = !self.profile.muted;
                self.dirty = true;
                for s in Site::ALL {
                    self.eval(s, format!("mute({})", self.profile.muted));
                }
            }
            Event::Like { only_on } => self.on_like(only_on, now),
            Event::Save => self.on_save(now),
            Event::Dislike => {
                if let Some(f) = self.front {
                    let topics = self.topics(f);
                    self.profile.mixer.dislike(&topics);
                    self.dirty = true;
                    self.notice("You will see less like this.");
                    if self.wait.is_none() {
                        self.peek = self.choose();
                        self.on_swipe(true, now);
                    }
                }
            }
            Event::Comments => {
                if let Some(f) = self.front {
                    self.open = true;
                    self.eval(f, "clean(false)");
                    self.eval(f, "comments()");
                }
            }
            Event::Share => {
                if let Some(v) = self.front.map(|f| &self.pages[&f].state) {
                    match v.url.as_str() {
                        "" => self.notice("The site has not given this video a link yet."),
                        url => self.cmds.push(Cmd::Share { text: url.to_string() }),
                    }
                }
            }
            Event::Author => {
                if let Some(f) = self.front {
                    let author = self.pages[&f].state.author.clone();
                    if !author.is_empty() {
                        self.load(f, f.author_url(&author), now);
                        self.open = true;
                    }
                }
            }
            Event::Seek { part } => self.eval_front(&format!("seek({})", part.clamp(0.0, 1.0))),
            Event::OpenSite { site } => {
                if !self.enabled(site) {
                    self.profile.mixer.boost.insert(site, 1.0);
                    self.load(site, site.feed_url().into(), now);
                }
                self.show_site(site, now);
            }
            Event::SignIn { site } => {
                self.load(site, site.login_url().into(), now);
                self.page(site).signing_in = true;
                self.show_site(site, now);
            }
            Event::CloseSite => self.on_close_site(now),
            Event::Play { site, url } => {
                if may_open(&url) {
                    self.load(site, site.video_url(&url), now);
                    self.go(site, "cut", now);
                    self.open = false;
                }
            }
            Event::Remove { list, url } => {
                let list = match list.as_str() {
                    "liked" => &mut self.profile.liked,
                    "saved" => &mut self.profile.saved,
                    _ => &mut self.profile.history,
                };
                list.retain(|v| v.url != url);
                self.dirty = true;
            }
            Event::Boost { site, value } => self.on_boost(site, value.clamp(0.0, 2.0), now),
            Event::Profile { name, handle, bio, color } => {
                let p = &mut self.profile;
                p.name = name.trim().chars().take(40).collect();
                p.handle = profile::clean_handle(if handle.trim().is_empty() { &name } else { &handle });
                p.bio = bio.trim().chars().take(120).collect();
                p.color = color;
                self.save(now);
            }
            Event::Theme { value } => {
                self.profile.theme = value;
                self.save(now);
            }
            Event::Finish => {
                self.profile.ready = true;
                self.save(now);
            }
            Event::ResetTaste => {
                self.profile.mixer.reset();
                self.save(now);
            }
            Event::ClearHistory => {
                self.profile.history.clear();
                self.save(now);
            }
            Event::SignedOut => {
                for s in Site::ALL {
                    self.page(s).signed = false;
                    if self.enabled(s) {
                        self.load(s, s.feed_url().into(), now);
                    }
                }
            }
            Event::View { what } => return self.view(&what, now),
        }
        self.advance(now);
        Value::Null
    }

    fn eval_front(&mut self, js: &str) {
        if let Some(f) = self.front {
            self.eval(f, js);
        }
    }

    fn on_page(&mut self, site: Site, state: PageState, now: u64) {
        let open = self.open;
        let page = self.page(site);
        page.state = state;
        if page.stuck.as_ref().is_some_and(|k| *k != page.state.key) {
            page.stuck = None;
        }
        let Some(since) = page.busy else { return };
        if playable(page) && page.state.key != page.from {
            let at = *page.loaded_at.get_or_insert(now);
            if page.state.loaded && now >= at + SETTLE || now >= at + SLOW_VIDEO {
                page.busy = None;
                page.loaded_at = None;
                page.failed = 0;
            }
        } else if now > since + if page.from.is_empty() { LOAD_TIMEOUT } else { MOVE_TIMEOUT } {
            page.busy = None;
            page.loaded_at = None;
            if !page.state.feed && !page.state.blocked && page.failed < 2 && !open {
                self.page(site).failed += 1;
                return self.load(site, site.feed_url().into(), now);
            }
            if page.state.key == page.from {
                let key = page.from.clone();
                self.stop(site, key, now);
            }
        }
    }

    /// The site shows no next video, so it leaves the mix.
    fn stop(&mut self, site: Site, key: String, now: u64) {
        let page = self.page(site);
        page.stuck = Some(key);
        page.stuck_at = now;
        // Signed out, the sites end their feed after a few videos.
        if !page.signed && !page.warned {
            page.warned = true;
            self.notice(format!("{0} stops here until you sign in. Connect {0} in your profile.", site.label()));
        }
    }

    /// Runs after every event: starts the feed, ends waits, hides idle pages.
    fn advance(&mut self, now: u64) {
        match self.front {
            None => {
                if let Some(s) = Site::ALL.into_iter().find(|s| self.ready(*s)) {
                    self.go(s, "cut", now);
                }
            }
            Some(f) => {
                self.check_wait(f, now);
                self.check_trouble(f, now);
            }
        }
        for s in Site::ALL {
            let p = &self.pages[&s];
            let over = p.stuck.is_some() && p.busy.is_none() && now > p.stuck_at + RESTART;
            if over && p.signed && self.enabled(s) && self.front != Some(s) && self.leaving != Some(s) {
                self.load(s, s.feed_url().into(), now);
            }
            let on = self.front == Some(s)
                || self.leaving == Some(s)
                || self.peek == Some(s)
                || (self.enabled(s) && self.pages[&s].busy.is_some());
            let page = self.page(s);
            if page.shown != on {
                page.shown = on;
                self.cmds.push(Cmd::Show { site: s, on });
            }
        }
        if self.dirty && now > self.saved_at + SAVE_EVERY {
            self.save(now);
        }
    }

    fn check_wait(&mut self, f: Site, now: u64) {
        let Some(Wait { from, since: Some(since), want, .. }) = &self.wait else { return };
        let since = *since;
        let page = &self.pages[&f];
        let key = &page.state.key;
        let moved = playable(page) && want.as_ref().map_or(key != from, |(k, _)| key == k);
        let late = now > since + MOVE_TIMEOUT / 2;
        if let Some((_, url)) = want.clone().filter(|w| !moved && now > since + BACK_TIMEOUT && may_open(&w.1)) {
            // From here any video counts: some sites give the same video a new key.
            self.wait = Some(Wait { from: String::new(), since: Some(now + LOAD_TIMEOUT / 2), step: -1, want: None });
            return self.load(f, f.video_url(&url), now);
        }
        if moved && (page.state.loaded || now > since + BACK_TIMEOUT) {
            self.wait = None;
            self.cmds.push(Cmd::Reveal);
        } else if late {
            let up = self.wait.take().is_some_and(|w| w.step > 0);
            if up && !moved {
                let key = page.state.key.clone();
                self.stop(f, key, now);
                match self.choose() {
                    Some(other) => {
                        self.eval(f, "active(false)");
                        self.go(other, "cut", now);
                    }
                    None => self.notice(format!("{} has no next video.", f.label())),
                }
            }
            self.cmds.push(Cmd::Reveal);
        }
    }

    /// A sign-in or cookie question on the page in front has to be seen.
    fn check_trouble(&mut self, f: Site, now: u64) {
        let p = &self.pages[&f];
        let fine = self.wait.is_some() || p.busy.is_some() || (p.state.feed && !p.state.blocked);
        self.trouble = if fine { None } else { self.trouble.or(Some(now)) };
    }

    fn in_trouble(&self, now: u64) -> bool {
        self.trouble.is_some_and(|t| now >= t + TROUBLE_DELAY)
    }

    // ----------------------------------------------------------------- movement

    fn choose(&mut self) -> Option<Site> {
        let roll = self.roll();
        let waiting: Vec<_> = Site::ALL.into_iter().filter(|s| Some(*s) == self.front || self.ready(*s)).collect();
        let waiting: Vec<_> = waiting
            .into_iter()
            .filter(|s| self.enabled(*s) && self.pages[s].stuck.is_none())
            // The next video of the page in front is not known yet.
            .map(|s| (s, if Some(s) == self.front { vec![] } else { self.topics(s) }))
            .collect();
        self.profile.mixer.pick(&waiting, roll)
    }

    fn on_drag(&mut self, up: bool) {
        if self.wait.is_some() {
            return;
        }
        // Dragging twice shows the same video.
        let keep = self.peek.is_some_and(|p| self.ready(p));
        if up && !keep {
            self.peek = self.choose();
        }
        let site = self.peek.filter(|p| up && Some(*p) != self.front);
        self.cmds.push(Cmd::Peek { site });
    }

    fn on_swipe(&mut self, up: bool, now: u64) {
        let Some(front) = self.front else { return };
        let from = self.pages[&front].state.key.clone();
        if !up {
            let Some((target, key, url)) = self.back.pop() else { return };
            self.peek = None;
            let from = self.pages[&target].state.key.clone();
            self.wait = Some(Wait { from, since: None, step: -1, want: Some((key, url)) });
            if target != front {
                self.eval(front, "active(false)");
                self.go(target, "wait_down", now);
            } else {
                self.cmds.push(Cmd::Front { site: target, via: "wait_down" });
            }
            return;
        }
        self.finish_video(front, now);
        let v = &self.pages[&front].state;
        self.back.push((front, v.key.clone(), v.url.clone()));
        if self.back.len() > 50 {
            self.back.remove(0);
        }
        let target = self.peek.take().or_else(|| self.choose()).unwrap_or(front);
        if target == front {
            self.profile.mixer.shown(front);
            self.wait = Some(Wait { from, since: None, step: 1, want: None });
            self.cmds.push(Cmd::Front { site: front, via: "wait_up" });
        } else {
            self.eval(front, "active(false)");
            self.leaving = Some(front);
            self.go(target, "up", now);
        }
    }

    /// The slide has ended; pages may move without being seen.
    fn on_settled(&mut self, now: u64) {
        if let Some(old) = self.leaving.take()
            && self.front != Some(old)
        {
            let page = self.page(old);
            page.from = page.state.key.clone();
            page.busy = Some(now);
            page.loaded_at = None;
            self.eval(old, "move(1)");
        }
        if let (Some(f), Some(w)) = (self.front, &mut self.wait)
            && w.since.is_none()
        {
            w.since = Some(now);
            let step = w.step;
            self.eval(f, format!("move({step})"));
            self.eval(f, "active(true)");
        }
    }

    fn go(&mut self, site: Site, via: &'static str, now: u64) {
        if via == "cut" {
            if let Some(old) = self.front.filter(|o| *o != site) {
                self.eval(old, "active(false)");
            }
            self.wait = None;
        }
        self.front = Some(site);
        self.peek = None;
        self.trouble = None;
        self.profile.mixer.shown(site);
        self.cmds.push(Cmd::Front { site, via });
        if via != "wait_down" {
            let on = self.active;
            self.eval(site, format!("active({on})"));
        }
        self.started = now;
    }

    /// Learns from the video that the user leaves.
    fn finish_video(&mut self, site: Site, now: u64) {
        let v = &self.pages[&site].state;
        // An ad, or a video hidden by a dialog, says nothing about the user's taste.
        if v.blocked || !v.feed || v.ad || v.key.is_empty() {
            return;
        }
        let liked = v.liked || Profile::has(&self.profile.liked, &v.url);
        let (watched, rating) = (v.watched, mixer::rate(v.watched, v.duration, liked));
        let topics = self.topics(site);
        let video = self.video(site, now);
        self.profile.mixer.learn(site, &topics, rating);
        self.profile.watched(video, watched, profile::day(now, self.offset));
        self.dirty = true;
    }

    // ------------------------------------------------------------------ actions

    fn on_like(&mut self, only_on: bool, now: u64) {
        let Some(f) = self.front else { return };
        let v = self.video(f, now);
        let page = &self.pages[&f];
        let ours = Profile::has(&self.profile.liked, &v.url);
        let on = !(ours || page.state.liked);
        if only_on && !on {
            return;
        }
        let (signed, told) = (page.signed, page.told);
        if !v.url.is_empty() && ours != on {
            self.cmds.push(Cmd::Keep { url: v.poster.clone() });
            Profile::toggle(&mut self.profile.liked, v);
        }
        if signed {
            self.eval(f, format!("like({on})"));
        } else if on && !told {
            self.page(f).told = true;
            self.notice(format!("Liked in Doomscroll. Connect {} to like it there too.", f.label()));
        }
        self.page(f).state.liked = on && signed;
        self.dirty = true;
    }

    fn on_save(&mut self, now: u64) {
        let Some(f) = self.front else { return };
        let v = self.video(f, now);
        if v.url.is_empty() {
            return self.notice("The site has not given this video a link yet.");
        }
        self.cmds.push(Cmd::Keep { url: v.poster.clone() });
        let on = Profile::toggle(&mut self.profile.saved, v);
        self.notice(if on { "Saved to your profile." } else { "Removed from saved." });
        self.dirty = true;
    }

    fn on_boost(&mut self, site: Site, value: f64, now: u64) {
        // At least one site stays on.
        let others = Site::ALL.iter().any(|s| *s != site && self.enabled(*s));
        if value == 0.0 && !others {
            return self.notice("One site has to stay on.");
        }
        let was = self.enabled(site);
        self.profile.mixer.boost.insert(site, value);
        self.dirty = true;
        if value > 0.0 && !was {
            self.load(site, site.feed_url().into(), now);
        }
        if value == 0.0 && self.front == Some(site) {
            match self.choose() {
                Some(other) => self.go(other, "cut", now),
                None => {
                    self.eval(site, "active(false)");
                    self.front = None;
                }
            }
        }
    }

    fn show_site(&mut self, site: Site, now: u64) {
        if self.front != Some(site) {
            self.go(site, "cut", now);
        }
        self.open = true;
        self.eval(site, "clean(false)");
    }

    fn on_close_site(&mut self, now: u64) {
        self.open = false;
        let Some(f) = self.front else { return };
        self.eval(f, "clean(true)");
        self.page(f).signing_in = false;
        let p = &self.pages[&f];
        if p.state.feed && !p.state.blocked {
            return;
        }
        // The page stays as it is, or goes back to its feed, and the others play on.
        if p.state.feed {
            let key = p.state.key.clone();
            self.page(f).stuck = Some(key);
        } else {
            self.load(f, f.feed_url().into(), now);
        }
        let next = Site::ALL.into_iter().filter(|s| *s != f && self.ready(*s)).collect::<Vec<_>>();
        if let Some(s) = next.first() {
            self.go(*s, "cut", now);
        }
        self.trouble = None;
    }

    fn save(&mut self, now: u64) {
        self.saved_at = now;
        self.dirty = self.profile.store(&self.file).is_err();
    }

    // -------------------------------------------------------------- screen state

    /// What the user has to know about a site: `ready`, `loading`, `ask`, `stuck`, `off`.
    fn status(&self, s: Site) -> &'static str {
        let p = &self.pages[&s];
        if !self.enabled(s) {
            "off"
        } else if p.state.blocked {
            "ask"
        } else if p.stuck.is_some() {
            "stuck"
        } else if playable(p) {
            "ready"
        } else if p.busy.is_some() {
            "loading"
        } else {
            "stuck"
        }
    }

    fn ui(&self, now: u64) -> Value {
        let sites: BTreeMap<_, _> = Site::ALL.map(|s| (s, self.status(s))).into();
        let base = json!({
            "ready": self.profile.ready, "theme": self.profile.theme, "muted": self.profile.muted,
            "sites": sites, "name": self.profile.name, "color": self.profile.color,
            "back": !self.back.is_empty(),
        });
        let Some(f) = self.front else {
            let slow = now > self.started + LOAD_TIMEOUT && !sites.values().any(|s| *s == "loading");
            return merge(base, json!({ "mode": if slow { "empty" } else { "loading" } }));
        };
        let v = &self.pages[&f].state;
        let mode = if self.open || self.in_trouble(now) {
            "site"
        } else if self.wait.is_some() || v.key.is_empty() {
            "loading"
        } else {
            "feed"
        };
        merge(
            base,
            json!({
                "mode": mode, "site": f, "label": f.label(),
                "author": v.author, "title": if v.name.is_empty() { &v.author } else { &v.name },
                "avatar": v.avatar, "caption": v.caption, "badge": v.label, "ad": v.ad,
                "likes": v.likes, "comments": v.comments,
                "liked": v.liked || Profile::has(&self.profile.liked, &v.url),
                "saved": Profile::has(&self.profile.saved, &v.url),
                "paused": v.paused, "loaded": v.loaded, "key": v.key,
                "progress": if v.duration > 0.0 { v.time / v.duration } else { 0.0 },
            }),
        )
    }

    fn view(&self, what: &str, now: u64) -> Value {
        let p = &self.profile;
        match what {
            "liked" => json!(p.liked),
            "saved" => json!(p.saved),
            "history" => json!(p.history),
            _ => {
                let on: Vec<Site> = Site::ALL.into_iter().filter(|s| self.enabled(*s)).collect();
                let share = p.mixer.shares(&on);
                let sites: Vec<Value> = Site::ALL
                    .iter()
                    .map(|s| {
                        let st = p.stats.get(s).cloned().unwrap_or_default();
                        json!({
                            "site": s, "label": s.label(), "status": self.status(*s),
                            "signed": self.pages[s].signed, "boost": p.mixer.boost[s],
                            "share": share.get(s).copied().unwrap_or(0.0),
                            "videos": st.videos, "seconds": st.seconds,
                        })
                    })
                    .collect();
                let today = profile::day(now, self.offset);
                let week: Vec<f64> =
                    (0..7).map(|i| p.days.get(&(today.saturating_sub(6 - i))).copied().unwrap_or(0.0)).collect();
                json!({
                    "name": p.name, "handle": p.handle, "bio": p.bio, "color": p.color, "since": p.since,
                    "videos": p.stats.values().map(|s| s.videos).sum::<u64>(),
                    "seconds": p.stats.values().map(|s| s.seconds).sum::<f64>(),
                    "streak": p.streak(today), "week": week, "today": today,
                    "liked": p.liked.len(), "saved": p.saved.len(), "history": p.history.len(),
                    "tags": p.mixer.favourites(12), "sites": sites, "theme": p.theme,
                })
            }
        }
    }
}

fn playable(p: &Page) -> bool {
    p.state.feed && !p.state.blocked && !p.state.key.is_empty() && p.stuck.is_none()
}

fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}

/// JSON for the shell: the update for this phone, or `{}`; `{"error": ...}` when the answer is no release.
pub fn find_update(release: &str, current: &str, abis: &str) -> String {
    let abis: Vec<String> = abis.split(',').map(str::to_string).collect();
    match update::find(release, current, &abis) {
        Ok(Some(u)) => json!(u).to_string(),
        Ok(None) => "{}".into(),
        Err(e) => json!({ "error": e }).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pretends to be the shell and the three sites.
    struct Phone {
        app: App,
        now: u64,
        video: BTreeMap<Site, i32>,
        blocked: BTreeMap<Site, bool>,
        /// Sites that ignore a swipe.
        dead: Vec<Site>,
        /// Sites that cannot go back.
        one_way: bool,
        active: BTreeMap<Site, bool>,
        shown: BTreeMap<Site, bool>,
    }

    impl Phone {
        fn new(name: &str) -> Phone {
            let dir = std::env::temp_dir().join(format!("ds-app-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Phone {
                app: App::open(&dir, 1_000),
                now: 1_000,
                video: Site::ALL.map(|s| (s, 1)).into(),
                blocked: Site::ALL.map(|s| (s, false)).into(),
                dead: vec![],
                one_way: false,
                active: BTreeMap::new(),
                shown: BTreeMap::new(),
            }
        }

        fn send(&mut self, event: Value) -> Value {
            let out: Value = serde_json::from_str(&self.app.handle_json(&event.to_string(), self.now)).unwrap();
            assert!(out.get("error").is_none(), "{out}");
            for c in out["cmds"].as_array().unwrap().clone() {
                let site = serde_json::from_value::<Site>(c["site"].clone()).ok();
                match (c["c"].as_str().unwrap(), site) {
                    ("eval", Some(s)) => {
                        let js = c["js"].as_str().unwrap();
                        if let Some(n) = js.strip_prefix("move(")
                            && !self.dead.contains(&s)
                        {
                            *self.video.get_mut(&s).unwrap() += n.trim_end_matches(')').parse::<i32>().unwrap();
                        }
                        if js.starts_with("active(") {
                            self.active.insert(s, js == "active(true)");
                        }
                    }
                    ("load", Some(s)) => {
                        let url = c["url"].as_str().unwrap();
                        if let Some(n) = url.strip_prefix("https://x/").and_then(|u| u.split('/').nth(1)) {
                            self.video.insert(s, n.parse().unwrap());
                        }
                    }
                    ("show", Some(s)) => {
                        self.shown.insert(s, c["on"].as_bool().unwrap());
                    }
                    _ => {}
                }
            }
            out
        }

        /// Lets time pass; the pages report twice per second.
        fn run(&mut self, seconds: u64) -> Value {
            let mut out = Value::Null;
            for _ in 0..seconds * 2 {
                self.now += 500;
                for s in Site::ALL {
                    let n = self.video[&s];
                    out = self.send(json!({"t": "page", "site": s, "state": {
                        "key": format!("{s:?}{n}"), "url": format!("https://x/{s:?}/{n}"), "feed": true,
                        "blocked": self.blocked[&s], "loaded": true, "watched": 8.0, "duration": 10.0, "author": "a",
                    }}));
                }
            }
            out
        }

        fn swipe(&mut self, up: bool) -> Value {
            self.send(json!({"t": "drag", "up": up}));
            self.send(json!({"t": "drop", "up": up, "commit": true}));
            self.now += 300;
            self.send(json!({"t": "settled"}));
            self.run(4)
        }
    }

    #[test]
    fn plays_one_page_at_a_time() {
        let mut p = Phone::new("one");
        p.send(json!({"t": "start"}));
        assert_eq!(p.run(3)["ui"]["mode"], "feed");
        for i in 0..60 {
            let ui = p.swipe(true)["ui"].clone();
            assert_eq!(ui["mode"], "feed", "swipe {i}");
            let front = serde_json::from_value::<Site>(ui["site"].clone()).unwrap();
            for s in Site::ALL {
                assert_eq!(p.active.get(&s).copied().unwrap_or(false), s == front);
                assert_eq!(p.shown[&s], s == front, "idle pages are not drawn");
            }
        }
        // Every video was seen once: the pages moved exactly as often as the user.
        assert_eq!(p.video.values().sum::<i32>(), 3 + 60);
        let v = p.send(json!({"t": "view", "what": "profile"}))["view"].clone();
        assert_eq!((v["videos"].as_u64(), v["seconds"].as_f64()), (Some(60), Some(480.0)));
    }

    #[test]
    fn swipe_down_returns_to_the_last_video() {
        let mut p = Phone::new("back");
        p.send(json!({"t": "start"}));
        let first = p.run(3)["ui"]["key"].clone();
        let second = p.swipe(true)["ui"]["key"].clone();
        assert_ne!(first, second);
        assert_eq!(p.swipe(false)["ui"]["key"], first);
        assert_eq!(p.swipe(false)["ui"]["key"], first, "nothing before the first video");
    }

    #[test]
    fn swipe_down_loads_the_video_when_the_site_cannot_scroll_back() {
        let mut p = Phone::new("oneway");
        p.one_way = true;
        p.send(json!({"t": "start"}));
        let first = p.run(3)["ui"]["key"].clone();
        p.swipe(true);
        let ui = p.swipe(false)["ui"].clone();
        assert_eq!((&ui["key"], &ui["mode"]), (&first, &json!("feed")));
    }

    #[test]
    fn a_site_that_stops_leaves_the_mix_and_can_return() {
        let mut p = Phone::new("dead");
        p.dead.push(Site::Tiktok);
        p.send(json!({"t": "start"}));
        p.run(3);
        let mut seen = 0;
        for _ in 0..30 {
            let out = p.swipe(true);
            seen += i32::from(out["ui"]["site"] == "tiktok");
            p.run(4);
        }
        assert!(seen <= 1, "tiktok played {seen} times");
        assert_eq!(p.app.status(Site::Tiktok), "stuck");
        p.video.insert(Site::Tiktok, 9);
        p.run(1);
        assert_eq!(p.app.status(Site::Tiktok), "ready");
    }

    #[test]
    fn a_connected_site_that_stops_starts_over() {
        let mut p = Phone::new("restart");
        p.dead.push(Site::Tiktok);
        p.send(json!({"t": "start"}));
        p.run(3);
        for _ in 0..12 {
            p.swipe(true);
            p.run(4);
        }
        assert_eq!(p.app.status(Site::Tiktok), "stuck");
        p.app.page(Site::Tiktok).signed = true;
        p.dead.clear();
        p.run(30);
        assert_ne!(p.app.status(Site::Tiktok), "stuck");
    }

    #[test]
    fn an_error_page_loads_again() {
        let mut p = Phone::new("error");
        p.send(json!({"t": "start"}));
        let mut loads = 0;
        for _ in 0..200 {
            p.now += 500;
            let out = p.send(json!({"t": "page", "site": "tiktok", "state": {"feed": false}}));
            loads += out["cmds"].as_array().unwrap().iter().filter(|c| c["c"] == "load").count();
        }
        assert_eq!(loads, 2);
    }

    #[test]
    fn a_question_on_the_page_shows_the_site() {
        let mut p = Phone::new("ask");
        p.send(json!({"t": "start"}));
        let site = p.run(3)["ui"]["site"].clone();
        let site = serde_json::from_value::<Site>(site).unwrap();
        p.blocked.insert(site, true);
        assert_eq!(p.run(3)["ui"]["mode"], "site");
        let ui = p.send(json!({"t": "close_site"}))["ui"].clone();
        assert_eq!(ui["mode"], "feed");
        assert_ne!(ui["site"], json!(site));
    }

    #[test]
    fn all_sites_blocked_shows_the_way_out() {
        let mut p = Phone::new("empty");
        p.blocked = Site::ALL.map(|s| (s, true)).into();
        p.send(json!({"t": "start"}));
        assert_eq!(p.run(5)["ui"]["mode"], "loading");
        assert_eq!(p.run(20)["ui"]["mode"], "empty");
        p.blocked = Site::ALL.map(|s| (s, false)).into();
        assert_eq!(p.run(3)["ui"]["mode"], "feed");
    }

    #[test]
    fn like_and_save_fill_the_profile() {
        let mut p = Phone::new("like");
        p.send(json!({"t": "start"}));
        p.run(3);
        assert_eq!(p.send(json!({"t": "like"}))["ui"]["liked"], true);
        assert_eq!(p.send(json!({"t": "like", "only_on": true}))["ui"]["liked"], true);
        p.send(json!({"t": "save"}));
        let v = p.send(json!({"t": "view", "what": "profile"}))["view"].clone();
        assert_eq!((v["liked"].as_u64(), v["saved"].as_u64()), (Some(1), Some(1)));
        assert_eq!(p.send(json!({"t": "like"}))["ui"]["liked"], false);
    }

    #[test]
    fn a_page_that_reloads_during_a_swipe_still_plays() {
        let mut p = Phone::new("reload");
        p.dead = Site::ALL.to_vec();
        p.send(json!({"t": "boost", "site": "tiktok", "value": 0.0}));
        p.send(json!({"t": "boost", "site": "reels", "value": 0.0}));
        p.send(json!({"t": "start"}));
        p.run(3);
        p.send(json!({"t": "drag", "up": true}));
        p.send(json!({"t": "drop", "up": true, "commit": true}));
        p.send(json!({"t": "settled"}));
        p.active.clear();
        p.send(json!({"t": "injected", "site": "shorts"}));
        assert!(p.active[&Site::Shorts]);
    }

    #[test]
    fn starts_again_after_the_pages_died() {
        let mut p = Phone::new("died");
        p.send(json!({"t": "start"}));
        p.run(3);
        p.swipe(true);
        p.send(json!({"t": "drag", "up": true}));
        p.send(json!({"t": "drop", "up": true, "commit": true}));
        p.shown.clear();
        assert_eq!(p.send(json!({"t": "start"}))["ui"]["mode"], "loading");
        assert_eq!(p.run(3)["ui"]["mode"], "feed");
        assert_eq!(p.shown.values().filter(|on| **on).count(), 1);
    }

    #[test]
    fn a_site_can_be_turned_off_but_not_the_last_one() {
        let mut p = Phone::new("off");
        p.send(json!({"t": "start"}));
        p.run(3);
        for s in Site::ALL {
            p.send(json!({"t": "boost", "site": s, "value": 0.0}));
        }
        assert_eq!(Site::ALL.iter().filter(|s| p.app.enabled(**s)).count(), 1);
        assert_eq!(p.run(3)["ui"]["mode"], "feed");
    }
}
