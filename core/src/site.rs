//! The three video sites.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Tiktok,
    Reels,
    Shorts,
}

impl Site {
    pub const ALL: [Site; 3] = [Site::Tiktok, Site::Reels, Site::Shorts];

    pub fn label(self) -> &'static str {
        match self {
            Site::Tiktok => "TikTok",
            Site::Reels => "Instagram",
            Site::Shorts => "YouTube",
        }
    }

    pub fn feed_url(self) -> &'static str {
        match self {
            Site::Tiktok => "https://www.tiktok.com/foryou",
            Site::Reels => "https://www.instagram.com/reels/",
            Site::Shorts => "https://m.youtube.com/shorts",
        }
    }

    pub fn login_url(self) -> &'static str {
        match self {
            Site::Tiktok => "https://www.tiktok.com/login",
            Site::Reels => "https://www.instagram.com/accounts/login/",
            Site::Shorts => {
                "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fm.youtube.com%2Fshorts"
            }
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Site::Tiktok => "tiktok",
            Site::Reels => "reels",
            Site::Shorts => "shorts",
        }
    }

    /// The signed-in user's own page.
    pub fn my_url(self, name: &str) -> String {
        match self {
            Site::Shorts => "https://m.youtube.com/feed/library".into(),
            _ if name.is_empty() => self.feed_url().into(),
            Site::Tiktok => format!("https://www.tiktok.com/@{name}"),
            Site::Reels => format!("https://www.instagram.com/{name}/"),
        }
    }

    /// Address of a creator's page.
    pub fn author_url(self, author: &str) -> String {
        match self {
            Site::Tiktok => format!("https://www.tiktok.com/@{author}"),
            Site::Reels => format!("https://www.instagram.com/{author}/reels/"),
            Site::Shorts => format!("https://m.youtube.com/@{author}/shorts"),
        }
    }

    /// Addresses of the site's own search, best first. Instagram's full search
    /// needs an account; its page of popular videos does not.
    pub fn search_urls(self, words: &str, signed: bool) -> Vec<String> {
        let slug = encode(&words.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-"));
        match self {
            Site::Tiktok => vec![format!("https://www.tiktok.com/discover/{slug}")],
            Site::Shorts => {
                // The code at the end asks for Shorts only.
                vec![format!("https://m.youtube.com/results?search_query={}&sp=EgIQCQ%253D%253D", encode(words))]
            }
            Site::Reels => {
                let popular = format!("https://www.instagram.com/popular/{slug}/");
                let full = format!("https://www.instagram.com/explore/search/keyword/?q={}", encode(words));
                if signed { vec![full, popular] } else { vec![popular] }
            }
        }
    }

    /// Page with only the comments of a video. The other sites show them over the
    /// video; on Instagram the button in the feed does nothing in a small page.
    pub fn comments_url(self, url: &str) -> Option<String> {
        let code = url.strip_prefix("https://www.instagram.com/reel/").filter(|_| self == Site::Reels)?;
        Some(format!("https://www.instagram.com/p/{}/comments/", code.trim_end_matches('/')))
    }

    /// Address that opens a saved video inside the site's own feed.
    pub fn video_url(self, url: &str) -> String {
        match self {
            Site::Shorts => url.replace("://www.", "://m."),
            Site::Reels => url.replace("/reel/", "/reels/"),
            Site::Tiktok => url.to_string(),
        }
    }

    fn domain(self) -> &'static str {
        match self {
            Site::Tiktok => "tiktok.com",
            Site::Reels => "instagram.com",
            Site::Shorts => "youtube.com",
        }
    }

    /// True for the site's home page, where a site lands after sign-in.
    pub fn is_home(self, url: &str) -> bool {
        split(url).is_some_and(|(_, host, path)| self.owns(host) && path.trim_matches('/').is_empty())
    }

    fn owns(self, host: &str) -> bool {
        host == self.domain() || host.strip_suffix(self.domain()).is_some_and(|h| h.ends_with('.'))
    }
}

/// One page of a site. Several pages of a site hold several of its videos ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Tab {
    pub site: Site,
    pub n: u8,
}

impl Tab {
    /// The page that also opens the site's own views, such as its sign-in.
    pub fn first(site: Site) -> Tab {
        Tab { site, n: 0 }
    }
}

impl From<Tab> for String {
    fn from(t: Tab) -> String {
        if t.n == 0 { t.site.name().into() } else { format!("{}:{}", t.site.name(), t.n) }
    }
}

impl TryFrom<String> for Tab {
    type Error = String;

    fn try_from(s: String) -> Result<Tab, String> {
        let (name, n) = s.split_once(':').unwrap_or((&s, "0"));
        let site = Site::ALL.into_iter().find(|x| x.name() == name).ok_or("unknown site")?;
        Ok(Tab { site, n: n.parse().map_err(|_| "bad page number")? })
    }
}

fn split(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next()?.split(':').next()?;
    let path = rest[end..].split(['?', '#']).next()?;
    Some((scheme, host, path))
}

/// Sites try to open their own apps with custom schemes, or their store page,
/// which would end the feed.
pub fn may_open(url: &str) -> bool {
    if url.starts_with("about:") || url.starts_with("blob:") {
        return true;
    }
    let Some((scheme, host, _)) = split(url) else { return false };
    matches!(scheme, "http" | "https")
        && !matches!(host, "play.google.com" | "apps.apple.com" | "itunes.apple.com")
        && !host.ends_with(".onelink.me")
}

fn encode(s: &str) -> String {
    s.bytes().fold(String::new(), |mut out, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
        out
    })
}

/// "Use TikTok app" on TikTok's sign-in page. Only TikTok's own app may get this
/// link, because it holds the key of the sign-in.
pub fn sign_in_app(url: &str) -> Option<&'static [&'static str]> {
    let (scheme, rest) = url.split_once("://")?;
    let tiktok = matches!(scheme, "tiktok" | "snssdk1180" | "snssdk1233");
    (tiktok && rest.contains("login")).then_some(&["com.zhiliaoapp.musically", "com.ss.android.ugc.trill"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_store_and_app_links() {
        assert!(may_open("https://www.tiktok.com/foryou"));
        assert!(may_open("https://accounts.google.com/x"));
        assert!(!may_open("snssdk1233://feed"));
        assert!(!may_open("intent://instagram.com/#Intent;end"));
        assert!(!may_open("https://play.google.com/store/apps/details?id=x"));
        assert!(!may_open("https://tiktok.onelink.me/a"));
    }

    #[test]
    fn sign_in_links_go_to_the_app_of_the_site() {
        assert!(
            sign_in_app("tiktok://webview?url=https%3A%2F%2Finapp.tiktokv.com%2Funified-wallet%2Flogin-confirm")
                .is_some()
        );
        assert!(sign_in_app("snssdk1233://feed").is_none());
        assert!(sign_in_app("https://www.tiktok.com/login").is_none());
        assert!(sign_in_app("intent://login#Intent;end").is_none());
    }

    #[test]
    fn only_instagram_has_a_page_for_comments() {
        let url = Site::Reels.comments_url("https://www.instagram.com/reel/DhLA4hexjKq/");
        assert_eq!(url.as_deref(), Some("https://www.instagram.com/p/DhLA4hexjKq/comments/"));
        assert_eq!(Site::Reels.comments_url(""), None);
        assert_eq!(Site::Shorts.comments_url("https://www.youtube.com/shorts/a"), None);
    }

    #[test]
    fn search_addresses_keep_every_letter() {
        assert_eq!(
            Site::Tiktok.search_urls("Keçi  peyniri", false),
            ["https://www.tiktok.com/discover/ke%C3%A7i-peyniri"]
        );
        assert_eq!(Site::Reels.search_urls("a&b", true).len(), 2);
        assert!(Site::Reels.search_urls("a&b", true)[0].ends_with("?q=a%26b"));
    }

    #[test]
    fn knows_the_home_page() {
        assert!(Site::Reels.is_home("https://www.instagram.com/?a=1"));
        assert!(!Site::Reels.is_home("https://www.instagram.com/reels/"));
        assert!(!Site::Reels.is_home("https://notinstagram.com/"));
    }
}
