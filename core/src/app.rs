//! The feed: which page is in front, which page waits, and what a gesture does.
//!
//! The Android shell sends events and carries out the returned commands. It
//! makes no decisions of its own.

use crate::mixer;
use crate::profile::{self, Accounts, Profile, Video, Writer};
use crate::site::{Site, may_open, sign_in_app};
use crate::update;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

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
/// A site that did not follow the finger gets a push after this time.
const NUDGE: u64 = 600;
const SAVE_EVERY: u64 = 15_000;
/// Time a site gets to store its session after a sign-in.
const SIGNED_IN: u64 = 2_500;
/// The page of the next swipe is chosen, and kept drawn, this long after a slide...
const CHOOSE_AFTER: u64 = 1_200;
/// ...or later, while other sites still load.
const CHOOSE_LATEST: u64 = 4_000;
const SEARCH_TIMEOUT: u64 = 10_000;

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
    /// The signed-in user's name on the site.
    me: String,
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
        /// The other video is on the page in front: the finger moves the site itself.
        inside: bool,
    },
    /// `cut`, `up`, `wait_down`: the old video leaves, the new one comes in after
    /// `Reveal`, or `roll`: the site itself scrolls to the video.
    Front {
        site: Site,
        via: &'static str,
    },
    Reveal,
    /// Hides the page in front while it loads another video.
    Cover,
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
    /// Gives the site's page the cookie store of another account; None is the app's own.
    Account {
        site: Site,
        store: Option<String>,
    },
    /// Signs out one account.
    Forget {
        site: Site,
        store: Option<String>,
    },
    /// The cookie stores in use; others can go.
    Stores {
        names: Vec<String>,
    },
    OpenApp {
        url: String,
        apps: Vec<&'static str>,
    },
    /// Opens a page of its own for the search on one site.
    Search {
        site: Site,
        url: String,
    },
    SearchEnd,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Event {
    Start {
        /// The phone can keep several accounts per site.
        #[serde(default)]
        many: bool,
    },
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
        /// The site felt the finger and moves by itself.
        #[serde(default)]
        felt: bool,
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
    AddAccount {
        site: Site,
    },
    SwitchAccount {
        site: Site,
        id: u32,
    },
    RemoveAccount {
        site: Site,
        id: u32,
    },
    /// The user's own page on the site.
    OpenMe {
        site: Site,
    },
    OpenAuthor {
        site: Site,
        name: String,
    },
    /// A link that no web page can show.
    Link {
        site: Site,
        url: String,
    },
    Search {
        words: String,
    },
    Found {
        site: Site,
        items: Vec<Video>,
    },
    OpenSearch {
        site: Site,
    },
    SearchEnd,
    ClearSearches,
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
    /// When a finished sign-in returns to the feed.
    connected: Option<u64>,
    /// Number of an account that is being added.
    trial: Option<u32>,
    signed: bool,
    told: bool,
    shown: bool,
}

struct Wait {
    from: String,
    since: Option<u64>,
    step: i32,
    nudge: Option<u64>,
    /// Key and address of the last video, for a site that cannot scroll back to it.
    want: Option<(String, String)>,
}

/// Search on all sites at once.
#[derive(Default)]
struct Search {
    words: String,
    /// Changes with every new result.
    version: u64,
    sites: BTreeMap<Site, Found>,
}

#[derive(Default)]
struct Found {
    items: Vec<Video>,
    /// Addresses still to try, the current one first.
    urls: Vec<String>,
    since: u64,
}

pub struct App {
    writer: Writer,
    profile: Profile,
    search: Search,
    many: bool,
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
            writer: Writer::new(file),
            search: Search::default(),
            many: false,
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
            Event::Start { many } => {
                self.many = many;
                // Also after the page process died: everything starts again.
                for s in Site::ALL {
                    let signed = self.page(s).signed;
                    self.pages.insert(s, Page { signed, ..Page::default() });
                }
                (self.front, self.peek, self.leaving, self.wait, self.trouble) = (None, None, None, None, None);
                self.back.clear();
                self.open = false;
                self.search = Search::default();
                if many {
                    let used = |p: &Profile, s| p.accounts.get(&s).cloned().unwrap_or_default();
                    let names = Site::ALL
                        .into_iter()
                        .flat_map(|s| used(&self.profile, s).list.into_iter().filter_map(move |a| store(s, a.id)));
                    self.cmds.push(Cmd::Stores { names: names.collect() });
                    for s in Site::ALL {
                        if self.account(s).is_some() {
                            self.use_account(s);
                        }
                    }
                }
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
                let page = self.page(site);
                if page.signing_in && site.is_home(&url) {
                    page.connected.get_or_insert(now + SIGNED_IN / 2);
                }
            }
            Event::Accounts { signed } => {
                for (s, on) in signed {
                    let page = self.page(s);
                    if on && !page.signed && page.signing_in {
                        page.connected = Some(now + SIGNED_IN);
                    }
                    page.signed = on;
                }
            }
            Event::Drag { up } => self.on_drag(up),
            Event::Drop { up, commit, felt } => {
                if commit && self.wait.is_none() {
                    self.on_swipe(up, felt, now);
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
                        self.on_swipe(true, false, now);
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
            Event::SignIn { site } => self.sign_in(site, now),
            Event::AddAccount { site } => {
                if self.many {
                    let next = self.profile.accounts.entry(site).or_default().next();
                    self.page(site).trial = Some(next);
                    self.use_account(site);
                } else {
                    self.page(site).signed = false;
                    self.cmds.push(Cmd::Forget { site, store: None });
                }
                self.sign_in(site, now);
            }
            Event::SwitchAccount { site, id } => {
                let accounts = self.profile.accounts.entry(site).or_default();
                if accounts.active != id && accounts.list.iter().any(|a| a.id == id) {
                    accounts.active = id;
                    let name = accounts.name().to_string();
                    self.change_account(site, now);
                    let who = if name.is_empty() { "the other account".into() } else { format!("@{name}") };
                    self.notice(format!("{} now uses {who}.", site.label()));
                }
            }
            Event::RemoveAccount { site, id } => {
                let accounts = self.profile.accounts.entry(site).or_default();
                let active = accounts.active == id;
                accounts.remove(id);
                let stays = accounts.active == id;
                if active && !stays {
                    self.change_account(site, now);
                }
                self.cmds.push(Cmd::Forget { site, store: store(site, id) });
                if stays {
                    self.page(site).signed = false;
                    self.load(site, site.feed_url().into(), now);
                }
                self.open = false;
                self.save(now);
                self.notice(format!("Signed out of {}.", site.label()));
            }
            Event::OpenMe { site } => {
                let name = self.profile.accounts.get(&site).map_or("", Accounts::name);
                let url = site.my_url(name);
                self.visit(site, url, now);
            }
            Event::OpenAuthor { site, name } => self.visit(site, site.author_url(name.trim_start_matches('@')), now),
            Event::Link { site, url } => {
                let seen = self.front == Some(site) && (self.open || self.in_trouble(now));
                if let Some(apps) = sign_in_app(&url).filter(|_| seen) {
                    self.cmds.push(Cmd::OpenApp { url, apps: apps.to_vec() });
                }
            }
            Event::Search { words } => self.on_search(words.trim(), now),
            Event::Found { site, items } => {
                if let Some(f) = self.search.sites.get_mut(&site) {
                    let before = f.items.len();
                    for mut v in items {
                        if may_open(&v.url) && !f.items.iter().any(|x| x.url == v.url) {
                            v.site = Some(site);
                            f.items.push(v);
                        }
                    }
                    if f.items.len() > before {
                        f.urls.clear();
                        self.search.version += 1;
                    }
                }
            }
            Event::OpenSearch { site } => {
                if let Some(url) = site.search_urls(&self.search.words, self.pages[&site].signed).into_iter().next() {
                    self.visit(site, url, now);
                }
            }
            Event::SearchEnd => self.cmds.push(Cmd::SearchEnd),
            Event::ClearSearches => {
                self.profile.searches.clear();
                self.save(now);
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
                let used: Vec<Site> = Site::ALL.into_iter().filter(|s| self.account(*s).is_some()).collect();
                self.profile.accounts.clear();
                for s in used {
                    self.page(s).trial = None;
                    self.use_account(s);
                }
                self.save(now);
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
        if page.signed && !page.signing_in && !page.state.me.is_empty() {
            let me = page.state.me.clone();
            if self.profile.accounts.entry(site).or_default().rename(&me) {
                self.dirty = true;
            }
        }
        let page = self.page(site);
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
            self.warn(site);
        }
    }

    fn warn(&mut self, site: Site) {
        self.notice(format!("{0} stops here until you sign in. Connect {0} in your profile.", site.label()));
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
            if self.pages[&s].connected.is_some_and(|t| now >= t) {
                self.end_sign_in(s, now);
            }
        }
        self.check_search(now);
        self.choose_early(now);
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
        self.dirty |= self.writer.failed();
        // Writing down the profile takes time, so not while pages slide.
        if self.dirty && self.leaving.is_none() && now > self.saved_at + SAVE_EVERY {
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
        // YouTube has another video before the first one, and its numbers never change.
        let wrong = f == Site::Shorts && playable(page) && key != from;
        let back_failed = wrong || now > since + BACK_TIMEOUT;
        if let Some((want, url)) = want.clone().filter(|w| !moved && back_failed && may_open(&w.1)) {
            // From here any video counts, because some sites give the same video a new key;
            // only not the wrong one, which the page still reports until the new address opens.
            let from = if *key == want { String::new() } else { key.clone() };
            self.wait = Some(Wait { from, since: Some(now + LOAD_TIMEOUT / 2), step: -1, nudge: None, want: None });
            self.cmds.push(Cmd::Cover);
            return self.load(f, f.video_url(&url), now);
        }
        if !moved && let Some(w) = self.wait.as_mut().filter(|w| w.nudge.is_some_and(|t| now >= t)) {
            w.nudge = None;
            let step = w.step;
            return self.eval(f, format!("roll({step})"));
        }
        let page = &self.pages[&f];
        if moved && (page.state.loaded || now > since + BACK_TIMEOUT) {
            self.wait = None;
            self.started = now;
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
                    None => {
                        // The video stays in front, so it is not the last one.
                        self.back.pop();
                        if self.pages[&f].signed {
                            self.notice(format!("{} has no next video.", f.label()));
                        } else {
                            self.warn(f);
                        }
                    }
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
        let inside = if up { site.is_none() } else { self.back.last().is_some_and(|b| Some(b.0) == self.front) };
        self.cmds.push(Cmd::Peek { site, inside });
    }

    fn on_swipe(&mut self, up: bool, felt: bool, now: u64) {
        let Some(front) = self.front else { return };
        let from = self.pages[&front].state.key.clone();
        if !up {
            let Some((target, key, url)) = self.back.pop() else { return };
            self.peek = None;
            let from = self.pages[&target].state.key.clone();
            self.wait = Some(Wait { from, since: None, step: -1, nudge: None, want: Some((key, url)) });
            if target != front {
                self.eval(front, "active(false)");
                self.go(target, "wait_down", now);
            } else {
                self.roll_page(front, -1, felt, now);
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
            self.wait = Some(Wait { from, since: None, step: 1, nudge: None, want: None });
            self.roll_page(front, 1, felt, now);
        } else {
            self.eval(front, "active(false)");
            self.leaving = Some(front);
            self.go(target, "up", now);
        }
    }

    /// The next video is on the same site, so the site itself scrolls to it.
    fn roll_page(&mut self, site: Site, step: i32, felt: bool, now: u64) {
        if let Some(w) = &mut self.wait {
            w.since = Some(now);
            w.nudge = felt.then_some(now + NUDGE);
        }
        self.cmds.push(Cmd::Front { site, via: "roll" });
        if !felt {
            self.eval(site, format!("roll({step})"));
        }
    }

    /// Chooses the next page before the swipe, so that it is drawn when the finger comes.
    fn choose_early(&mut self, now: u64) {
        if self.peek.is_some()
            || self.wait.is_some()
            || self.leaving.is_some()
            || self.open
            || now < self.started + CHOOSE_AFTER
        {
            return;
        }
        let Some(front) = self.front else { return };
        let waits = |s: &Site| *s != front && self.enabled(*s) && self.pages[s].stuck.is_none();
        let ready = Site::ALL.into_iter().filter(waits).filter(|s| self.ready(*s)).count();
        let all = Site::ALL.into_iter().filter(waits).count();
        if ready > 0 && (ready == all || now > self.started + CHOOSE_LATEST) {
            self.peek = self.choose();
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

    // ----------------------------------------------------------------- accounts

    /// Cookie store of the account in use; None is the app's own store.
    fn account(&self, site: Site) -> Option<String> {
        let id = self.pages[&site].trial.or(self.profile.accounts.get(&site).map(|a| a.active));
        id.and_then(|id| store(site, id))
    }

    /// Opens the site's page again with the cookies of the current account.
    fn use_account(&mut self, site: Site) {
        let store = self.account(site);
        self.cmds.push(Cmd::Account { site, store });
        let page = self.page(site);
        (page.signed, page.warned) = (false, false);
        page.state = PageState::default();
    }

    fn change_account(&mut self, site: Site, now: u64) {
        self.page(site).trial = None;
        self.use_account(site);
        self.load(site, site.feed_url().into(), now);
        self.open = false;
        self.save(now);
    }

    fn sign_in(&mut self, site: Site, now: u64) {
        self.visit(site, site.login_url().into(), now);
        let page = self.page(site);
        page.signing_in = true;
        page.connected = None;
    }

    /// Back to the feed, with the new account when the sign-in worked.
    fn end_sign_in(&mut self, site: Site, now: u64) {
        let page = self.page(site);
        (page.signing_in, page.connected, page.warned) = (false, None, false);
        let signed = page.signed;
        if let Some(id) = page.trial.take() {
            if signed {
                self.profile.accounts.entry(site).or_default().add(id);
            } else {
                self.use_account(site);
            }
        }
        if signed {
            self.save(now);
            self.notice(format!("{} is connected.", site.label()));
        }
        self.load(site, site.feed_url().into(), now);
        if self.front == Some(site) {
            self.open = false;
        }
    }

    // ------------------------------------------------------------------- search

    fn on_search(&mut self, words: &str, now: u64) {
        self.search =
            Search { version: self.search.version + 1, words: words.chars().take(80).collect(), ..Search::default() };
        self.cmds.push(Cmd::SearchEnd);
        if words.is_empty() {
            return;
        }
        let words = self.search.words.clone();
        self.profile.searched(&words);
        self.dirty = true;
        for site in Site::ALL {
            let urls = site.search_urls(&words, self.pages[&site].signed);
            self.cmds.push(Cmd::Search { site, url: urls[0].clone() });
            self.search.sites.insert(site, Found { items: vec![], urls, since: now });
        }
    }

    /// A search page that stays empty gets the next address, then counts as done.
    fn check_search(&mut self, now: u64) {
        for (site, f) in &mut self.search.sites {
            if !f.urls.is_empty() && now > f.since + SEARCH_TIMEOUT {
                f.urls.remove(0);
                f.since = now;
                self.search.version += 1;
                if let Some(url) = f.urls.first() {
                    self.cmds.push(Cmd::Search { site: *site, url: url.clone() });
                }
            }
        }
    }

    fn search_view(&self) -> Value {
        let on: Vec<Site> = Site::ALL.into_iter().filter(|s| self.enabled(*s)).collect();
        let share = self.profile.mixer.shares(&on);
        let mut order = Site::ALL.to_vec();
        order.sort_by(|a, b| share.get(b).unwrap_or(&0.0).total_cmp(share.get(a).unwrap_or(&0.0)));
        // The sites take turns, the user's favourite site first.
        let found = |s: &Site| self.search.sites.get(s).map_or(&[][..], |f| &f.items);
        let longest = order.iter().map(|s| found(s).len()).max().unwrap_or(0);
        let items: Vec<&Video> = (0..longest).flat_map(|i| order.iter().filter_map(move |s| found(s).get(i))).collect();
        let state = |busy: bool| -> Vec<Site> {
            let empty = self.search.sites.iter().filter(|(_, f)| f.items.is_empty() && f.urls.is_empty() != busy);
            empty.map(|(s, _)| *s).collect()
        };
        let name = self.search.words.trim_start_matches('@');
        let is_name = name.len() > 1 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b));
        json!({
            "words": self.search.words, "items": items, "busy": state(true), "none": state(false),
            "name": if is_name { name } else { "" },
            "recent": self.profile.searches, "tags": self.profile.mixer.favourites(8),
        })
    }

    /// Opens an address on the site's own page, with the site's own controls.
    fn visit(&mut self, site: Site, url: String, now: u64) {
        self.profile.mixer.boost.entry(site).and_modify(|b| *b = if *b == 0.0 { 1.0 } else { *b });
        self.load(site, url, now);
        self.show_site(site, now);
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
        if self.pages[&f].trial.is_some() {
            // The user gave up; the account from before returns.
            return self.end_sign_in(f, now);
        }
        self.page(f).signing_in = false;
        self.page(f).connected = None;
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
        self.dirty = false;
        self.writer.save(&self.profile);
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
            "back": !self.back.is_empty(), "search": self.search.version,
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
                "mode": mode, "site": f, "label": f.label(), "signed": self.pages[&f].signed,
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
            "search" => self.search_view(),
            _ => {
                let on: Vec<Site> = Site::ALL.into_iter().filter(|s| self.enabled(*s)).collect();
                let share = p.mixer.shares(&on);
                let sites: Vec<Value> = Site::ALL
                    .iter()
                    .map(|s| {
                        let st = p.stats.get(s).cloned().unwrap_or_default();
                        let accounts = p.accounts.get(s).cloned().unwrap_or_default();
                        json!({
                            "accounts": accounts.list, "active": accounts.active, "me": accounts.name(),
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

fn store(site: Site, id: u32) -> Option<String> {
    (id > 0).then(|| format!("{}-{id}", site.name()))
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
                        if let Some(n) = js.strip_prefix("move(").or_else(|| js.strip_prefix("roll("))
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
                assert!(p.shown[&s] || s != front);
            }
            let drawn = p.shown.values().filter(|on| **on).count();
            assert!(drawn <= 2, "only the page of the next swipe waits drawn");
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
    fn a_swipe_without_a_next_video_is_not_remembered() {
        let mut p = Phone::new("no-next");
        for s in [Site::Reels, Site::Shorts] {
            p.send(json!({"t": "boost", "site": s, "value": 0.0}));
        }
        p.send(json!({"t": "start"}));
        let first = p.run(3)["ui"]["key"].clone();
        p.swipe(true);
        p.dead.push(Site::Tiktok);
        for _ in 0..3 {
            p.swipe(true);
        }
        p.dead.clear();
        assert_eq!(p.swipe(false)["ui"]["key"], first);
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
        assert!(p.shown.values().filter(|on| **on).count() <= 2);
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

    fn cmds(out: &Value, name: &str) -> Vec<Value> {
        out["cmds"].as_array().unwrap().iter().filter(|c| c["c"] == name).cloned().collect()
    }

    fn signed(p: &mut Phone, reels: bool) -> Value {
        p.send(json!({"t": "accounts", "signed": {"tiktok": false, "reels": reels, "shorts": false}}))
    }

    #[test]
    fn a_finished_sign_in_returns_to_the_feed() {
        let mut p = Phone::new("signin");
        p.send(json!({"t": "start", "many": true}));
        p.run(3);
        assert_eq!(p.send(json!({"t": "sign_in", "site": "reels"}))["ui"]["mode"], "site");
        signed(&mut p, true);
        assert_eq!(p.run(1)["ui"]["mode"], "site", "the site stores its session first");
        assert_eq!(p.run(5)["ui"]["mode"], "feed");
    }

    #[test]
    fn keeps_several_accounts_per_site() {
        let mut p = Phone::new("accounts");
        p.send(json!({"t": "start", "many": true}));
        p.run(3);
        signed(&mut p, true);
        let out = p.send(json!({"t": "add_account", "site": "reels"}));
        assert_eq!(cmds(&out, "account")[0]["store"], "reels-1");
        // Giving up brings the first account back.
        let out = p.send(json!({"t": "close_site"}));
        assert_eq!(cmds(&out, "account")[0]["store"], Value::Null);
        assert_eq!(p.app.profile.accounts[&Site::Reels].list.len(), 1);

        p.send(json!({"t": "add_account", "site": "reels"}));
        signed(&mut p, true);
        p.run(5);
        let mut state = json!({"key": "k", "feed": true, "loaded": true, "me": "second"});
        p.send(json!({"t": "page", "site": "reels", "state": state}));
        let a = p.app.profile.accounts[&Site::Reels].clone();
        assert_eq!((a.list.len(), a.active, a.name()), (2, 1, "second"));

        let out = p.send(json!({"t": "switch_account", "site": "reels", "id": 0}));
        assert_eq!(cmds(&out, "account")[0]["store"], Value::Null);
        signed(&mut p, true);
        state["me"] = json!("first");
        p.send(json!({"t": "page", "site": "reels", "state": state}));
        assert_eq!(p.app.profile.accounts[&Site::Reels].name(), "first");

        let out = p.send(json!({"t": "remove_account", "site": "reels", "id": 0}));
        assert_eq!(cmds(&out, "account")[0]["store"], "reels-1");
        assert_eq!(cmds(&out, "forget")[0]["store"], Value::Null);
        let out = p.send(json!({"t": "start", "many": true}));
        assert_eq!(cmds(&out, "stores")[0]["names"], json!(["reels-1"]));
        assert_eq!(cmds(&out, "account")[0]["store"], "reels-1");
    }

    #[test]
    fn hands_the_sign_in_link_to_the_app_only_when_the_user_sees_the_page() {
        let mut p = Phone::new("link");
        p.send(json!({"t": "start"}));
        p.run(3);
        let link = json!({"t": "link", "site": "tiktok", "url": "tiktok://webview?url=login"});
        assert!(cmds(&p.send(link.clone()), "open_app").is_empty());
        p.send(json!({"t": "sign_in", "site": "tiktok"}));
        assert_eq!(cmds(&p.send(link), "open_app").len(), 1);
    }

    #[test]
    fn search_mixes_the_sites_and_tries_the_next_address() {
        let mut p = Phone::new("search");
        p.send(json!({"t": "start"}));
        signed(&mut p, true);
        let out = p.send(json!({"t": "search", "words": " komik kedi "}));
        assert_eq!(cmds(&out, "search").len(), 3);
        for site in ["tiktok", "shorts"] {
            let items: Vec<Value> = (0..3).map(|i| json!({"url": format!("https://{site}/{i}")})).collect();
            p.send(json!({"t": "found", "site": site, "items": items}));
            p.send(json!({"t": "found", "site": site, "items": items}));
        }
        let view = |p: &mut Phone| p.send(json!({"t": "view", "what": "search"}))["view"].clone();
        let v = view(&mut p);
        assert_eq!((v["items"].as_array().unwrap().len(), &v["busy"]), (6, &json!(["reels"])));
        assert_ne!(v["items"][0]["site"], v["items"][1]["site"]);
        p.now += SEARCH_TIMEOUT + 1;
        let out = p.send(json!({"t": "tick"}));
        assert!(cmds(&out, "search")[0]["url"].as_str().unwrap().contains("/popular/"));
        p.now += SEARCH_TIMEOUT + 1;
        p.send(json!({"t": "tick"}));
        let v = view(&mut p);
        assert_eq!((&v["none"], &v["recent"]), (&json!(["reels"]), &json!(["komik kedi"])));
    }

    #[test]
    fn a_site_that_ignores_the_finger_gets_a_push() {
        let mut p = Phone::new("felt");
        p.send(json!({"t": "boost", "site": "tiktok", "value": 0.0}));
        p.send(json!({"t": "boost", "site": "reels", "value": 0.0}));
        p.send(json!({"t": "start"}));
        p.run(3);
        let out = p.send(json!({"t": "drag", "up": true}));
        assert_eq!(cmds(&out, "peek")[0]["inside"], true);
        p.send(json!({"t": "drop", "up": true, "commit": true, "felt": true}));
        assert_eq!(p.video[&Site::Shorts], 1, "the site moves by itself");
        p.send(json!({"t": "settled"}));
        assert_eq!(p.run(4)["ui"]["mode"], "feed");
        assert_eq!(p.video[&Site::Shorts], 2);
    }
}
