//! The feed: which page is in front, which page waits, and what a gesture does.
//!
//! The Android shell sends events and carries out the returned commands. It
//! makes no decisions of its own.

use crate::mixer;
use crate::profile::{self, Accounts, Profile, Video, Writer};
use crate::site::{Site, Tab, may_open, sign_in_app};
use crate::update;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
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
/// When it still shows no next video after this time, a page that is ready takes over.
const TAKE_OVER: u64 = 700;
const SAVE_EVERY: u64 = 15_000;
/// Time a site gets to store its session after a sign-in.
const SIGNED_IN: u64 = 2_500;
/// The page of the next swipe is chosen, and kept drawn, this long after a slide...
const CHOOSE_AFTER: u64 = 300;
/// ...or later, while other sites still load.
const CHOOSE_LATEST: u64 = 4_000;
const SEARCH_TIMEOUT: u64 = 10_000;
/// More pages open only after the first video plays, one at a time.
const GROW_AFTER: u64 = 1_500;
/// Pages of one site at most.
const MAX_TABS: u8 = 3;
/// A page that meets only known videos stops looking for a new one after this many.
const MAX_SKIPS: u32 = 6;
const MAX_SEEN: usize = 300;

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
    /// The creator turned them off.
    no_comments: bool,
    liked: bool,
    /// The signed-in user's name on the site.
    me: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Cmd {
    Load {
        page: Tab,
        url: String,
    },
    /// Closes an extra page.
    Close {
        page: Tab,
    },
    Eval {
        page: Tab,
        js: String,
    },
    /// The page that a drag pulls in; None when nothing waits.
    Peek {
        page: Option<Tab>,
        /// The other video is on the page in front: the finger moves the site itself.
        inside: bool,
    },
    /// `cut`, `up`, `wait_down`: the old video leaves, the new one comes in after
    /// `Reveal`, or `roll`: the site itself scrolls to the video.
    Front {
        page: Tab,
        via: &'static str,
    },
    Reveal,
    /// Hides the page in front while it loads another video.
    Cover,
    /// Pages that are not drawn cost no processor time.
    Show {
        page: Tab,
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
    /// Opens an address over the lower part of the video, which plays on.
    Sheet {
        site: Site,
        url: String,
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
        /// How many pages fit into the phone's memory.
        #[serde(default)]
        pages: u8,
    },
    Tick,
    Foreground {
        on: bool,
        #[serde(default)]
        offset: i32,
    },
    Injected {
        page: Tab,
    },
    Page {
        page: Tab,
        state: Box<PageState>,
    },
    Url {
        page: Tab,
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
    /// Known videos passed in a row while looking for a new one.
    skips: u32,
    shown: bool,
}

/// What the app knows about the user on one site.
#[derive(Default)]
struct Login {
    /// The user knows that the site stopped.
    warned: bool,
    signing_in: bool,
    /// When a finished sign-in returns to the feed.
    connected: Option<u64>,
    /// Number of an account that is being added.
    trial: Option<u32>,
    signed: bool,
    told: bool,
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
    /// The first page of every site, and extra ones, so that several videos wait.
    pages: BTreeMap<Tab, Page>,
    logins: BTreeMap<Site, Login>,
    /// How many pages may be open.
    room: u8,
    /// When the next extra page may open.
    grow_at: u64,
    front: Option<Tab>,
    /// Chosen when a drag starts.
    peek: Option<Tab>,
    /// Page that still slides out.
    leaving: Option<Tab>,
    wait: Option<Wait>,
    /// The videos before this one: page, key and address.
    back: Vec<(Tab, String, String)>,
    /// Videos of this session, so that two pages of a site do not show the same one.
    seen: VecDeque<String>,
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
            pages: Site::ALL.map(|s| (Tab::first(s), Page::default())).into(),
            logins: Site::ALL.map(|s| (s, Login::default())).into(),
            room: 0,
            grow_at: 0,
            front: None,
            peek: None,
            leaving: None,
            wait: None,
            back: vec![],
            seen: VecDeque::new(),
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

    fn page(&mut self, t: Tab) -> &mut Page {
        self.pages.entry(t).or_default()
    }

    fn login(&mut self, s: Site) -> &mut Login {
        self.logins.entry(s).or_default()
    }

    fn tabs(&self) -> Vec<Tab> {
        self.pages.keys().copied().collect()
    }

    fn enabled(&self, s: Site) -> bool {
        self.profile.mixer.boost[&s] > 0.0
    }

    /// The page shows a new video and waits for its turn.
    fn ready(&self, t: Tab) -> bool {
        self.pages.get(&t).is_some_and(|p| self.enabled(t.site) && playable(p) && (p.busy.is_none() || arrived(p)))
    }

    fn roll(&mut self) -> f64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn eval(&mut self, page: Tab, js: impl Into<String>) {
        self.cmds.push(Cmd::Eval { page, js: js.into() });
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.cmds.push(Cmd::Notice { text: text.into() });
    }

    fn load(&mut self, page: Tab, url: String, now: u64) {
        let p = self.page(page);
        p.state = PageState::default();
        p.busy = Some(now);
        p.from.clear();
        p.loaded_at = None;
        p.stuck = None;
        self.cmds.push(Cmd::Load { page, url });
    }

    /// Opens the feed on the first page of a site; extra pages follow later.
    fn load_feed(&mut self, site: Site, now: u64) {
        self.close_extra(site);
        self.load(Tab::first(site), site.feed_url().into(), now);
    }

    fn close(&mut self, page: Tab) {
        if self.pages.remove(&page).is_none() {
            return;
        }
        if self.front == Some(page) {
            (self.front, self.wait) = (None, None);
        }
        self.peek = self.peek.filter(|p| *p != page);
        self.leaving = self.leaving.filter(|p| *p != page);
        self.cmds.push(Cmd::Close { page });
    }

    fn close_extra(&mut self, site: Site) {
        for t in self.tabs() {
            if t.site == site && t.n > 0 {
                self.close(t);
            }
        }
    }

    fn topics(&self, t: Tab) -> Vec<String> {
        let v = &self.pages[&t].state;
        mixer::topics_of(t.site, &v.author, &v.caption)
    }

    fn video(&self, t: Tab, now: u64) -> Video {
        let v = &self.pages[&t].state;
        Video {
            site: Some(t.site),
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
            Event::Start { many, pages } => {
                (self.many, self.room, self.grow_at) = (many, pages, 0);
                // Also after the page process died: everything starts again.
                self.pages = Site::ALL.map(|s| (Tab::first(s), Page::default())).into();
                for l in self.logins.values_mut() {
                    *l = Login { signed: l.signed, ..Login::default() };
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
                        self.load_feed(s, now);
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
            Event::Injected { page } => {
                // The answer of a page that was closed in the meantime.
                if !self.pages.contains_key(&page) {
                    return Value::Null;
                }
                // Between a swipe and its end the old video is still leaving.
                let leaving = self.wait.as_ref().is_some_and(|w| w.since.is_none());
                let on = self.active && self.front == Some(page) && !leaving;
                let clean = !(self.open && self.front == Some(page));
                self.eval(page, format!("mute({})", self.profile.muted));
                self.eval(page, format!("clean({clean})"));
                self.eval(page, format!("active({on})"));
            }
            Event::Page { page, state } => {
                if self.pages.contains_key(&page) {
                    self.on_page(page, *state, now);
                }
            }
            Event::Url { page, url } => {
                // After sign-in a site opens its home page, not its video feed.
                let login = self.login(page.site);
                if login.signing_in && page.n == 0 && page.site.is_home(&url) {
                    login.connected.get_or_insert(now + SIGNED_IN / 2);
                }
            }
            Event::Accounts { signed } => {
                for (s, on) in signed {
                    let login = self.login(s);
                    if on && !login.signed && login.signing_in {
                        login.connected = Some(now + SIGNED_IN);
                    }
                    login.signed = on;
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
                for t in self.tabs() {
                    self.eval(t, format!("mute({})", self.profile.muted));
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
                    if self.pages[&f].state.no_comments {
                        self.notice("This video has no comments.");
                    } else if f.site != Site::Shorts && !self.logins[&f.site].signed {
                        self.notice(format!("Connect {} to see its comments.", f.site.label()));
                    } else if f.site != Site::Reels {
                        self.open = true;
                        self.eval(f, "clean(false)");
                        self.eval(f, "comments()");
                    } else if let Some(url) = f.site.comments_url(&self.pages[&f].state.url) {
                        self.cmds.push(Cmd::Sheet { site: f.site, url });
                    } else {
                        self.notice("The site has not given this video a link yet.");
                    }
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
                        self.load(f, f.site.author_url(&author), now);
                        self.open = true;
                    }
                }
            }
            Event::Seek { part } => self.eval_front(&format!("seek({})", part.clamp(0.0, 1.0))),
            Event::OpenSite { site } => {
                if !self.enabled(site) {
                    self.profile.mixer.boost.insert(site, 1.0);
                    self.load_feed(site, now);
                }
                self.show_site(self.front.filter(|f| f.site == site).unwrap_or(Tab::first(site)), now);
            }
            Event::SignIn { site } => self.sign_in(site, now),
            Event::AddAccount { site } => {
                if self.many {
                    let next = self.profile.accounts.entry(site).or_default().next();
                    self.login(site).trial = Some(next);
                    self.use_account(site);
                } else {
                    self.login(site).signed = false;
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
                    self.login(site).signed = false;
                    self.load_feed(site, now);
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
                let seen = self.front.is_some_and(|f| f.site == site) && (self.open || self.in_trouble(now));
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
                if let Some(url) = site.search_urls(&self.search.words, self.logins[&site].signed).into_iter().next() {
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
                    let page = self.front.filter(|f| f.site == site).unwrap_or(Tab::first(site));
                    self.load(page, site.video_url(&url), now);
                    self.go(page, "cut", now);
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
                    self.login(s).trial = None;
                    self.use_account(s);
                }
                self.save(now);
                for s in Site::ALL {
                    self.login(s).signed = false;
                    if self.enabled(s) {
                        self.load_feed(s, now);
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

    fn on_page(&mut self, tab: Tab, state: PageState, now: u64) {
        let (open, site) = (self.open, tab.site);
        let login = &self.logins[&site];
        if login.signed && !login.signing_in && !state.me.is_empty() {
            self.dirty |= self.profile.accounts.entry(site).or_default().rename(&state.me);
        }
        let page = self.page(tab);
        page.state = state;
        if page.stuck.as_ref().is_some_and(|k| *k != page.state.key) {
            page.stuck = None;
        }
        let Some(since) = page.busy else { return };
        if arrived(page) && self.known(tab) {
            // Another page of the site has this video, or the user has seen it.
            let page = self.page(tab);
            page.skips += 1;
            page.from = page.state.key.clone();
            page.busy = Some(now);
            page.loaded_at = None;
            return self.eval(tab, "move(1)");
        }
        let front = self.front == Some(tab);
        let page = self.page(tab);
        if playable(page) && page.state.key != page.from {
            let at = *page.loaded_at.get_or_insert(now);
            if page.state.loaded && now >= at + SETTLE || now >= at + SLOW_VIDEO {
                page.busy = None;
                page.loaded_at = None;
                (page.failed, page.skips) = (0, 0);
            }
        } else if now > since + if page.from.is_empty() { LOAD_TIMEOUT } else { MOVE_TIMEOUT } {
            page.busy = None;
            page.loaded_at = None;
            if tab.n > 0 && !front {
                // The first page of the site does without it for some time.
                self.grow_at = now + RESTART;
                return self.close(tab);
            }
            if !page.state.feed && !page.state.blocked && page.failed < 2 && !open {
                page.failed += 1;
                return self.load(tab, site.feed_url().into(), now);
            }
            if page.state.key == page.from {
                let key = page.from.clone();
                self.stop(tab, key, now);
            }
        }
    }

    /// The video on a waiting page is not new.
    fn known(&self, tab: Tab) -> bool {
        let page = &self.pages[&tab];
        if [self.front, self.peek, self.leaving].contains(&Some(tab)) || page.skips >= MAX_SKIPS {
            return false;
        }
        let id = video_id(&page.state.key);
        self.seen.iter().any(|k| k == id)
            || self.pages.iter().any(|(t, p)| *t != tab && t.site == tab.site && video_id(&p.state.key) == id)
    }

    /// The site shows no next video, so it leaves the mix.
    fn stop(&mut self, tab: Tab, key: String, now: u64) {
        let page = self.page(tab);
        page.stuck = Some(key);
        page.stuck_at = now;
        // Signed out, the sites end their feed after a few videos.
        let login = self.login(tab.site);
        if !login.signed && !login.warned {
            login.warned = true;
            self.warn(tab.site);
        }
    }

    fn warn(&mut self, site: Site) {
        self.notice(format!("{0} stops here until you sign in. Connect {0} in your profile.", site.label()));
    }

    /// Runs after every event: starts the feed, ends waits, hides idle pages.
    fn advance(&mut self, now: u64) {
        match self.front {
            None => {
                if let Some(t) = self.tabs().into_iter().find(|t| self.ready(*t)) {
                    self.go(t, "cut", now);
                }
            }
            Some(f) => {
                self.check_wait(f, now);
                self.check_trouble(f, now);
            }
        }
        for s in Site::ALL {
            if self.logins[&s].connected.is_some_and(|t| now >= t) {
                self.end_sign_in(s, now);
            }
        }
        self.check_search(now);
        self.choose_early(now);
        self.grow(now);
        for t in self.tabs() {
            let p = &self.pages[&t];
            let over = p.stuck.is_some() && p.busy.is_none() && now > p.stuck_at + RESTART;
            let away = self.front != Some(t) && self.leaving != Some(t);
            if over && away && self.logins[&t.site].signed && self.enabled(t.site) {
                self.load(t, t.site.feed_url().into(), now);
            }
            let on = !away || self.peek == Some(t) || (self.enabled(t.site) && self.pages[&t].busy.is_some());
            let page = self.page(t);
            if page.shown != on {
                page.shown = on;
                self.cmds.push(Cmd::Show { page: t, on });
            }
        }
        self.dirty |= self.writer.failed();
        // Writing down the profile takes time, so not while pages slide.
        if self.dirty && self.leaving.is_none() && now > self.saved_at + SAVE_EVERY {
            self.save(now);
        }
    }

    /// How many pages each site gets. Signed out, TikTok and Instagram end their feed
    /// after a few videos, so more pages would only ask for the same sign-in.
    fn wanted(&self) -> BTreeMap<Site, u8> {
        let on = Site::ALL.into_iter().filter(|s| self.enabled(*s));
        let mut out: BTreeMap<Site, u8> = on.map(|s| (s, 1)).collect();
        let most = |s: Site| if s == Site::Shorts || self.logins[&s].signed { MAX_TABS } else { 1 };
        for n in 2..=MAX_TABS {
            // YouTube has no next video ready on its page, so it comes first.
            for s in Site::ALL.into_iter().rev() {
                if out.values().sum::<u8>() < self.room
                    && n <= most(s)
                    && let Some(have) = out.get_mut(&s)
                {
                    *have = n;
                }
            }
        }
        out
    }

    /// Opens or closes extra pages until the wanted number of videos waits.
    fn grow(&mut self, now: u64) {
        let resting = self.wait.is_none() && self.leaving.is_none() && !self.open;
        if !resting || self.front.is_none() || now < self.started + GROW_AFTER || now < self.grow_at {
            return;
        }
        let wanted = self.wanted();
        for t in self.tabs() {
            let used = self.front == Some(t) || self.peek == Some(t);
            if t.n > 0 && t.n >= wanted.get(&t.site).copied().unwrap_or(0) && !used {
                self.close(t);
            }
        }
        // One at a time, because the pages share one processor thread.
        if self.pages.values().any(|p| p.busy.is_some() && p.from.is_empty()) {
            return;
        }
        let open = |t: &Tab| self.pages.contains_key(t);
        let fine = |s: Site| self.pages.get(&Tab::first(s)).is_some_and(playable) && !self.logins[&s].signing_in;
        let next = (1..MAX_TABS)
            .flat_map(|n| Site::ALL.into_iter().rev().map(move |site| Tab { site, n }))
            .find(|t| wanted.get(&t.site).is_some_and(|w| t.n < *w) && !open(t) && fine(t.site));
        if let Some(t) = next {
            self.load(t, t.site.feed_url().into(), now);
        }
    }

    fn check_wait(&mut self, f: Tab, now: u64) {
        let Some(Wait { from, since: Some(since), want, .. }) = &self.wait else { return };
        let (since, from) = (*since, from.clone());
        let page = &self.pages[&f];
        let key = &page.state.key;
        let moved = playable(page) && want.as_ref().map_or(*key != from, |(k, _)| key == k);
        let late = now > since + MOVE_TIMEOUT / 2;
        // YouTube has another video before the first one, and its numbers never change.
        let wrong = f.site == Site::Shorts && playable(page) && *key != from;
        let back_failed = wrong || now > since + BACK_TIMEOUT;
        if let Some((want, url)) = want.clone().filter(|w| !moved && back_failed && may_open(&w.1)) {
            // From here any video counts, because some sites give the same video a new key;
            // only not the wrong one, which the page still reports until the new address opens.
            let from = if *key == want { String::new() } else { key.clone() };
            self.wait = Some(Wait { from, since: Some(now + LOAD_TIMEOUT / 2), step: -1, nudge: None, want: None });
            self.cmds.push(Cmd::Cover);
            return self.load(f, f.site.video_url(&url), now);
        }
        if !moved && let Some(w) = self.wait.as_mut().filter(|w| w.nudge.is_some_and(|t| now >= t)) {
            w.nudge = None;
            let step = w.step;
            return self.eval(f, format!("roll({step})"));
        }
        let forward = self.wait.as_ref().is_some_and(|w| w.step > 0);
        let empty = !moved || !self.pages[&f].state.loaded;
        if forward
            && empty
            && now > since + TAKE_OVER
            && let Some(other) = self.choose().filter(|t| *t != f)
        {
            self.wait = None;
            self.eval(f, "active(false)");
            // It goes on loading in the background, like every page that leaves.
            let page = self.page(f);
            (page.from, page.busy) = (from, Some(now));
            self.leaving = Some(f);
            return self.go(other, "up", now);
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
                        if self.logins[&f.site].signed {
                            self.notice(format!("{} has no next video.", f.site.label()));
                        } else {
                            self.warn(f.site);
                        }
                    }
                }
            }
            self.cmds.push(Cmd::Reveal);
        }
    }

    /// A sign-in or cookie question on the page in front has to be seen.
    fn check_trouble(&mut self, f: Tab, now: u64) {
        let p = &self.pages[&f];
        let fine = self.wait.is_some() || p.busy.is_some() || (p.state.feed && !p.state.blocked);
        self.trouble = if fine { None } else { self.trouble.or(Some(now)) };
    }

    fn in_trouble(&self, now: u64) -> bool {
        self.trouble.is_some_and(|t| now >= t + TROUBLE_DELAY)
    }

    // ----------------------------------------------------------------- movement

    fn choose(&mut self) -> Option<Tab> {
        let roll = self.roll();
        let mut waiting: Vec<Tab> =
            self.tabs().into_iter().filter(|t| Some(*t) != self.front && self.ready(*t)).collect();
        // The site in front has to load its next video first, so it only goes on by itself
        // when nothing else is ready.
        if waiting.is_empty()
            && let Some(f) = self.front
            && self.enabled(f.site)
            && self.pages[&f].stuck.is_none()
        {
            waiting.push(f);
        }
        // The next video of the page in front is not known yet.
        let topics = |t: &Tab| if Some(*t) == self.front { vec![] } else { self.topics(*t) };
        let videos: Vec<_> = waiting.iter().map(|t| (t.site, topics(t))).collect();
        self.profile.mixer.pick(&videos, roll).map(|i| waiting[i])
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
        let page = self.peek.filter(|p| up && Some(*p) != self.front);
        let inside = if up { page.is_none() } else { self.back.last().is_some_and(|b| Some(b.0) == self.front) };
        self.cmds.push(Cmd::Peek { page, inside });
    }

    fn on_swipe(&mut self, up: bool, felt: bool, now: u64) {
        let Some(front) = self.front else { return };
        let from = self.pages[&front].state.key.clone();
        if !up {
            let Some((target, key, url)) = self.back.pop() else { return };
            let target = if self.pages.contains_key(&target) { target } else { Tab::first(target.site) };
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
        let id = video_id(&v.key).to_string();
        self.back.push((front, v.key.clone(), v.url.clone()));
        if self.back.len() > 50 {
            self.back.remove(0);
        }
        if !id.is_empty() && !self.seen.contains(&id) {
            self.seen.push_back(id);
        }
        if self.seen.len() > MAX_SEEN {
            self.seen.pop_front();
        }
        let target = self.peek.take().or_else(|| self.choose()).unwrap_or(front);
        if target == front {
            self.profile.mixer.shown(front.site);
            self.wait = Some(Wait { from, since: None, step: 1, nudge: None, want: None });
            self.roll_page(front, 1, felt, now);
        } else {
            self.eval(front, "active(false)");
            self.leaving = Some(front);
            self.page(front).busy = None;
            self.go(target, "up", now);
        }
    }

    /// The next video is on the same site, so the site itself scrolls to it.
    fn roll_page(&mut self, page: Tab, step: i32, felt: bool, now: u64) {
        if let Some(w) = &mut self.wait {
            w.since = Some(now);
            w.nudge = felt.then_some(now + NUDGE);
        }
        self.cmds.push(Cmd::Front { page, via: "roll" });
        if !felt {
            self.eval(page, format!("roll({step})"));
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
        let waits = |t: &Tab| *t != front && self.enabled(t.site) && self.pages[t].stuck.is_none();
        let ready = self.tabs().into_iter().filter(waits).filter(|t| self.ready(*t)).count();
        let all = self.tabs().into_iter().filter(waits).count();
        if ready > 0 && (ready > 1 || ready == all || now > self.started + CHOOSE_LATEST) {
            self.peek = self.choose();
        }
    }

    /// The slide has ended; pages may move without being seen.
    fn on_settled(&mut self, now: u64) {
        if let Some(old) = self.leaving.take()
            && self.front != Some(old)
        {
            let page = self.page(old);
            // A page that was too slow is already on its way.
            if page.busy.is_none() || page.state.key == page.from {
                page.from = page.state.key.clone();
                page.busy = Some(now);
                page.loaded_at = None;
                self.eval(old, "move(1)");
            }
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

    fn go(&mut self, page: Tab, via: &'static str, now: u64) {
        if via == "cut" {
            if let Some(old) = self.front.filter(|o| *o != page) {
                self.eval(old, "active(false)");
            }
            self.wait = None;
        }
        self.front = Some(page);
        self.peek = None;
        self.trouble = None;
        self.profile.mixer.shown(page.site);
        self.cmds.push(Cmd::Front { page, via });
        if via != "wait_down" {
            let on = self.active;
            self.eval(page, format!("active({on})"));
        }
        self.started = now;
    }

    /// Learns from the video that the user leaves.
    fn finish_video(&mut self, tab: Tab, now: u64) {
        let v = &self.pages[&tab].state;
        // An ad, or a video hidden by a dialog, says nothing about the user's taste.
        if v.blocked || !v.feed || v.ad || v.key.is_empty() {
            return;
        }
        let liked = v.liked || Profile::has(&self.profile.liked, &v.url);
        let (watched, rating) = (v.watched, mixer::rate(v.watched, v.duration, liked));
        let topics = self.topics(tab);
        let video = self.video(tab, now);
        self.profile.mixer.learn(tab.site, &topics, rating);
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
        let Login { signed, told, .. } = self.logins[&f.site];
        if !v.url.is_empty() && ours != on {
            self.cmds.push(Cmd::Keep { url: v.poster.clone() });
            Profile::toggle(&mut self.profile.liked, v);
        }
        if signed {
            self.eval(f, format!("like({on})"));
        } else if on && !told {
            self.login(f.site).told = true;
            self.notice(format!("Liked in Doomscroll. Connect {} to like it there too.", f.site.label()));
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
            self.load_feed(site, now);
        }
        if value == 0.0 {
            if let Some(old) = self.front.filter(|f| f.site == site) {
                match self.choose() {
                    Some(other) => self.go(other, "cut", now),
                    None => {
                        self.eval(old, "active(false)");
                        self.front = None;
                    }
                }
            }
            self.close_extra(site);
        }
    }

    // ----------------------------------------------------------------- accounts

    /// Cookie store of the account in use; None is the app's own store.
    fn account(&self, site: Site) -> Option<String> {
        let id = self.logins[&site].trial.or(self.profile.accounts.get(&site).map(|a| a.active));
        id.and_then(|id| store(site, id))
    }

    /// Opens the site's page again with the cookies of the current account.
    fn use_account(&mut self, site: Site) {
        let store = self.account(site);
        // Extra pages would keep the cookies of the account before.
        self.close_extra(site);
        self.cmds.push(Cmd::Account { site, store });
        let login = self.login(site);
        (login.signed, login.warned) = (false, false);
        self.page(Tab::first(site)).state = PageState::default();
    }

    fn change_account(&mut self, site: Site, now: u64) {
        self.login(site).trial = None;
        self.use_account(site);
        self.load_feed(site, now);
        self.open = false;
        self.save(now);
    }

    fn sign_in(&mut self, site: Site, now: u64) {
        self.visit(site, site.login_url().into(), now);
        self.close_extra(site);
        let login = self.login(site);
        (login.signing_in, login.connected) = (true, None);
    }

    /// Back to the feed, with the new account when the sign-in worked.
    fn end_sign_in(&mut self, site: Site, now: u64) {
        let login = self.login(site);
        (login.signing_in, login.connected, login.warned) = (false, None, false);
        let signed = login.signed;
        if let Some(id) = login.trial.take() {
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
        self.load_feed(site, now);
        if self.front == Some(Tab::first(site)) {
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
            let urls = site.search_urls(&words, self.logins[&site].signed);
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
        self.load(Tab::first(site), url, now);
        self.show_site(Tab::first(site), now);
    }

    fn show_site(&mut self, page: Tab, now: u64) {
        if self.front != Some(page) {
            self.go(page, "cut", now);
        }
        self.open = true;
        self.eval(page, "clean(false)");
    }

    fn on_close_site(&mut self, now: u64) {
        self.open = false;
        let Some(f) = self.front else { return };
        self.eval(f, "clean(true)");
        let login = self.login(f.site);
        (login.signing_in, login.connected) = (false, None);
        if login.trial.is_some() {
            // The user gave up; the account from before returns.
            return self.end_sign_in(f.site, now);
        }
        let p = &self.pages[&f];
        if p.state.feed && !p.state.blocked {
            return;
        }
        // The page stays as it is, or goes back to its feed, and the others play on.
        if p.state.feed {
            let key = p.state.key.clone();
            self.page(f).stuck = Some(key);
        } else {
            self.load(f, f.site.feed_url().into(), now);
        }
        if let Some(t) = self.tabs().into_iter().find(|t| *t != f && self.ready(*t)) {
            self.go(t, "cut", now);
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
        let p = &self.pages[&Tab::first(s)];
        let other = || self.pages.iter().any(|(t, p)| t.site == s && playable(p));
        if !self.enabled(s) {
            "off"
        } else if p.state.blocked {
            "ask"
        } else if other() {
            "ready"
        } else if p.stuck.is_some() {
            "stuck"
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
                "mode": mode, "site": f.site, "page": f, "label": f.site.label(), "signed": self.logins[&f.site].signed,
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
                            "signed": self.logins[s].signed, "boost": p.mixer.boost[s],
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

/// The page shows the video it moved to, and its first picture is there.
fn arrived(p: &Page) -> bool {
    playable(p) && p.state.loaded && p.state.key != p.from
}

/// Instagram's key is an address whose server part differs from page to page.
fn video_id(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or(key)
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
        /// Number of the video on every open page.
        video: BTreeMap<Tab, i32>,
        blocked: BTreeMap<Site, bool>,
        /// Sites that ignore a swipe.
        dead: Vec<Site>,
        /// Sites that cannot go back.
        one_way: bool,
        active: BTreeMap<Tab, bool>,
        shown: BTreeMap<Tab, bool>,
    }

    impl Phone {
        fn new(name: &str) -> Phone {
            let dir = std::env::temp_dir().join(format!("ds-app-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Phone {
                app: App::open(&dir, 1_000),
                now: 1_000,
                video: BTreeMap::new(),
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
                let page = serde_json::from_value::<Tab>(c["page"].clone()).ok();
                match (c["c"].as_str().unwrap(), page) {
                    ("eval", Some(s)) => {
                        let js = c["js"].as_str().unwrap();
                        if let Some(n) = js.strip_prefix("move(").or_else(|| js.strip_prefix("roll("))
                            && !self.dead.contains(&s.site)
                        {
                            *self.video.get_mut(&s).unwrap() += n.trim_end_matches(')').parse::<i32>().unwrap();
                        }
                        if js.starts_with("active(") {
                            self.active.insert(s, js == "active(true)");
                        }
                    }
                    ("load", Some(s)) => {
                        let url = c["url"].as_str().unwrap();
                        let wanted = url.strip_prefix("https://x/").and_then(|u| u.split('/').nth(1));
                        // A new page of a site starts two videos after the first one.
                        let n = wanted.map_or(1 + 2 * i32::from(s.n), |n| n.parse().unwrap());
                        if wanted.is_some() || !self.video.contains_key(&s) || s.n > 0 {
                            self.video.insert(s, n);
                        }
                    }
                    ("close", Some(s)) => {
                        self.video.remove(&s);
                        self.active.remove(&s);
                        self.shown.remove(&s);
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
                for (page, n) in self.video.clone() {
                    let s = page.site;
                    out = self.send(json!({"t": "page", "page": page, "state": {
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
            for s in p.app.tabs() {
                assert_eq!(p.active.get(&s).copied().unwrap_or(false), s.site == front);
                assert!(p.shown[&s] || s.site != front);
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
        p.video.insert(Tab::first(Site::Tiktok), 9);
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
        p.app.login(Site::Tiktok).signed = true;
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
            let out = p.send(json!({"t": "page", "page": "tiktok", "state": {"feed": false}}));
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
    fn instagram_comments_open_over_the_video() {
        let mut p = Phone::new("comments");
        p.send(json!({"t": "boost", "site": "tiktok", "value": 0.0}));
        p.send(json!({"t": "boost", "site": "shorts", "value": 0.0}));
        p.send(json!({"t": "start"}));
        p.run(3);
        let reels = Tab::first(Site::Reels);
        p.app.page(reels).state.url = "https://www.instagram.com/reel/abc/".into();
        let cmd = |out: &Value, name: &str| {
            out["cmds"].as_array().unwrap().iter().find(|c| c["c"] == name).cloned().unwrap_or_default()
        };
        let out = p.send(json!({"t": "comments"}));
        assert!(cmd(&out, "notice")["text"].as_str().unwrap().contains("Connect Instagram"));
        p.app.page(reels).state.no_comments = true;
        assert!(cmd(&p.send(json!({"t": "comments"})), "notice")["text"].as_str().unwrap().contains("no comments"));
        p.app.page(reels).state.no_comments = false;
        p.app.login(Site::Reels).signed = true;
        let out = p.send(json!({"t": "comments"}));
        assert_eq!(cmd(&out, "sheet")["url"], "https://www.instagram.com/p/abc/comments/");
        assert_eq!(p.run(1)["ui"]["mode"], "feed");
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
        p.send(json!({"t": "injected", "page": "shorts"}));
        assert!(p.active[&Tab::first(Site::Shorts)]);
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
        p.send(json!({"t": "page", "page": "reels", "state": state}));
        let a = p.app.profile.accounts[&Site::Reels].clone();
        assert_eq!((a.list.len(), a.active, a.name()), (2, 1, "second"));

        let out = p.send(json!({"t": "switch_account", "site": "reels", "id": 0}));
        assert_eq!(cmds(&out, "account")[0]["store"], Value::Null);
        signed(&mut p, true);
        state["me"] = json!("first");
        p.send(json!({"t": "page", "page": "reels", "state": state}));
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
        assert_eq!(p.video[&Tab::first(Site::Shorts)], 1, "the site moves by itself");
        p.send(json!({"t": "settled"}));
        assert_eq!(p.run(4)["ui"]["mode"], "feed");
        assert_eq!(p.video[&Tab::first(Site::Shorts)], 2);
    }

    fn waiting(p: &Phone) -> usize {
        p.app.tabs().into_iter().filter(|t| p.app.front != Some(*t) && p.app.ready(*t)).count()
    }

    #[test]
    fn five_videos_wait_while_one_plays() {
        let mut p = Phone::new("ahead");
        p.send(json!({"t": "start", "pages": 6}));
        p.send(json!({"t": "accounts", "signed": {"tiktok": true, "reels": true, "shorts": true}}));
        p.run(20);
        assert_eq!((p.app.pages.len(), waiting(&p)), (6, 5));
        let mut keys = vec![];
        for i in 0..40 {
            assert!(waiting(&p) >= 3, "swipe {i}");
            let ui = p.swipe(true)["ui"].clone();
            assert_eq!(ui["mode"], "feed");
            assert!(!keys.contains(&ui["key"]), "{} came twice", ui["key"]);
            keys.push(ui["key"].clone());
        }
    }

    #[test]
    fn fast_swipes_never_wait_for_a_site() {
        let mut p = Phone::new("fast");
        p.send(json!({"t": "start", "pages": 6}));
        p.send(json!({"t": "accounts", "signed": {"tiktok": true, "reels": true, "shorts": true}}));
        p.run(20);
        for i in 0..5 {
            let out = p.send(json!({"t": "drag", "up": true}));
            assert_eq!(cmds(&out, "peek")[0]["inside"], false, "swipe {i} has a page that is ready");
            p.send(json!({"t": "drop", "up": true, "commit": true}));
            p.now += 250;
            assert_eq!(p.send(json!({"t": "settled"}))["ui"]["mode"], "feed");
        }
    }

    #[test]
    fn signed_out_only_youtube_gets_more_pages() {
        let mut p = Phone::new("signed-out");
        p.send(json!({"t": "start", "pages": 6}));
        p.run(20);
        let count = |p: &Phone, s| p.app.tabs().iter().filter(|t| t.site == s).count();
        assert_eq!(Site::ALL.map(|s| count(&p, s)), [1, 1, 3]);
        p.send(json!({"t": "accounts", "signed": {"tiktok": true, "reels": true, "shorts": false}}));
        p.run(30);
        assert_eq!(Site::ALL.map(|s| count(&p, s)), [2, 2, 2]);
        // Another account must not keep a page with the old cookies.
        let out = p.send(json!({"t": "sign_in", "site": "reels"}));
        assert_eq!(cmds(&out, "close")[0]["page"], "reels:1");
        p.send(json!({"t": "close_site"}));
        p.send(json!({"t": "boost", "site": "shorts", "value": 0.0}));
        assert_eq!(count(&p, Site::Shorts), 1);
        assert_eq!(p.run(5)["ui"]["mode"], "feed");
    }

    #[test]
    fn swipe_down_works_after_the_page_was_closed() {
        let mut p = Phone::new("closed");
        p.send(json!({"t": "start", "pages": 6}));
        p.run(20);
        let mut keys = vec![];
        for _ in 0..12 {
            keys.push(p.swipe(true)["ui"]["key"].clone());
        }
        for t in p.app.tabs() {
            if t.n > 0 && p.app.front != Some(t) {
                p.app.close(t);
                p.video.remove(&t);
            }
        }
        for want in keys.iter().rev().skip(1).take(6) {
            assert_eq!(p.swipe(false)["ui"]["key"], *want);
        }
    }

    #[test]
    fn a_page_that_is_ready_replaces_one_that_hangs() {
        let mut p = Phone::new("hang");
        p.send(json!({"t": "start", "pages": 6}));
        p.run(20);
        for t in p.app.tabs() {
            // Nothing else is ready at the moment of the swipe.
            if p.app.front != Some(t) {
                p.app.page(t).busy = Some(p.now);
                p.app.page(t).state = PageState::default();
            }
        }
        p.app.peek = None;
        let site = p.app.front.unwrap().site;
        p.dead.push(site);
        p.send(json!({"t": "drag", "up": true}));
        p.send(json!({"t": "drop", "up": true, "commit": true}));
        p.send(json!({"t": "settled"}));
        p.run(2);
        p.send(json!({"t": "settled"}));
        let ui = p.run(1)["ui"].clone();
        assert_eq!(ui["mode"], "feed");
        assert_ne!(ui["site"], json!(site));
    }
}
