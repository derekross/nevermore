//! What stands for a deck: a line icon, an emoji, or its initials. The set
//! and the rules are here so the desktop and Android apps draw the same.
//!
//! A deck saves its choice as `icon:<name>`, `emoji:<emoji>`, `initials`,
//! or nothing (automatic: a house for a deck called Home, else initials).

/// A line icon: stroke paths on a 24×24 grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckIcon {
    /// Saved with the deck: never rename one.
    pub name: &'static str,
    pub label: &'static str,
    /// More words to find it by.
    words: &'static str,
    pub path: &'static str,
}

const fn icon(name: &'static str, label: &'static str, words: &'static str, path: &'static str) -> DeckIcon {
    DeckIcon { name, label, words, path }
}

/// What to draw for a deck.
#[derive(Debug, Clone, PartialEq)]
pub enum Shown {
    Line(&'static DeckIcon),
    Emoji(String),
    Initials(String),
}

/// The longest emoji are ten code points (two people, their skin tones and
/// what joins them).
const MAX_EMOJI: usize = 10;

fn find(name: &str) -> Option<&'static DeckIcon> {
    ICONS.iter().find(|i| i.name == name)
}

fn emoji(choice: &str) -> Option<&str> {
    let e = choice.strip_prefix("emoji:")?;
    let plain =
        !e.is_empty() && e.chars().count() <= MAX_EMOJI && !e.chars().any(|c| c.is_whitespace() || c.is_control());
    plain.then_some(e)
}

/// Whether a choice can be saved.
pub fn valid(choice: &str) -> bool {
    matches!(choice, "" | "initials")
        || emoji(choice).is_some()
        || choice.strip_prefix("icon:").is_some_and(|n| find(n).is_some())
}

/// What a deck shows. A choice this version doesn't know (an icon added
/// later, chosen on another device) shows as initials.
pub fn shown(deck_name: &str, choice: &str) -> Shown {
    let line = if choice.is_empty() && deck_name.trim().eq_ignore_ascii_case("home") {
        find("home")
    } else {
        choice.strip_prefix("icon:").and_then(find)
    };
    match (line, emoji(choice)) {
        (Some(i), _) => Shown::Line(i),
        (_, Some(e)) => Shown::Emoji(e.into()),
        _ => Shown::Initials(initials(deck_name)),
    }
}

/// The first letters of a name's first two words.
fn initials(name: &str) -> String {
    let letters: String = name.split_whitespace().take(2).filter_map(|w| w.chars().next()).collect();
    if letters.is_empty() { "?".into() } else { letters.to_uppercase() }
}

/// Icons matching `query` (every word starts one of theirs); all of them
/// when it's empty.
pub fn search(query: &str) -> Vec<&'static DeckIcon> {
    let asked: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    ICONS
        .iter()
        .filter(|i| {
            let label = i.label.to_lowercase();
            asked.iter().all(|a| label.split(' ').chain(i.words.split(' ')).any(|w| w.starts_with(a.as_str())))
        })
        .collect()
}

// Lucide 1.96 (ISC, some from Feather, MIT: assets/LICENSE-lucide.txt), with
// its shapes written as paths. Arc arguments are all written apart: Qt before
// 6.12 misreads "a1 1 0 011 1".
#[rustfmt::skip]
pub const ICONS: &[DeckIcon] = &[
    icon("home", "Home", "house main start", "M15 21 v-8 a1 1 0 0 0 -1 -1 h-4 a1 1 0 0 0 -1 1 v8 M3 10 a2 2 0 0 1 0.709 -1.528 l7 -6 a2 2 0 0 1 2.582 0 l7 6 A2 2 0 0 1 21 10 v9 a2 2 0 0 1 -2 2 H5 a2 2 0 0 1 -2 -2 z"),
    icon("star", "Star", "favorite best", "M11.525 2.295 a0.53 0.53 0 0 1 0.95 0 l2.31 4.679 a2.12 2.12 0 0 0 1.595 1.16 l5.166 0.756 a0.53 0.53 0 0 1 0.294 0.904 l-3.736 3.638 a2.12 2.12 0 0 0 -0.611 1.878 l0.882 5.14 a0.53 0.53 0 0 1 -0.771 0.56 l-4.618 -2.428 a2.12 2.12 0 0 0 -1.973 0 L6.396 21.01 a0.53 0.53 0 0 1 -0.77 -0.56 l0.881 -5.139 a2.12 2.12 0 0 0 -0.611 -1.879 L2.16 9.795 a0.53 0.53 0 0 1 0.294 -0.906 l5.165 -0.755 a2.12 2.12 0 0 0 1.597 -1.16 z"),
    icon("heart", "Heart", "love friends like", "M2 9.5 a5.5 5.5 0 0 1 9.591 -3.676 0.56 0.56 0 0 0 0.818 0 A5.49 5.49 0 0 1 22 9.5 c0 2.29 -1.5 4 -3 5.5 l-5.492 5.313 a2 2 0 0 1 -3 0.019 L5 15 c-1.5 -1.5 -3 -3.2 -3 -5.5"),
    icon("users", "People", "friends group community follows", "M16 21 v-2 a4 4 0 0 0 -4 -4 H6 a4 4 0 0 0 -4 4 v2 M16 3.128 a4 4 0 0 1 0 7.744 M22 21 v-2 a4 4 0 0 0 -3 -3.87 M5 7 a4 4 0 1 0 8 0 a4 4 0 1 0 -8 0 z"),
    icon("user", "Person", "me profile", "M19 21 v-2 a4 4 0 0 0 -4 -4 H9 a4 4 0 0 0 -4 4 v2 M8 7 a4 4 0 1 0 8 0 a4 4 0 1 0 -8 0 z"),
    icon("bell", "Bell", "notifications alerts", "M10.268 21 a2 2 0 0 0 3.464 0 M3.262 15.326 A1 1 0 0 0 4 17 h16 a1 1 0 0 0 0.74 -1.673 C19.41 13.956 18 12.499 18 8 A6 6 0 0 0 6 8 c0 4.499 -1.411 5.956 -2.738 7.326"),
    icon("message", "Chat", "messages conversations talk replies", "M2.992 16.342 a2 2 0 0 1 0.094 1.167 l-1.065 3.29 a1 1 0 0 0 1.236 1.168 l3.413 -0.998 a2 2 0 0 1 1.099 0.092 10 10 0 1 0 -4.777 -4.719"),
    icon("mail", "Mail", "messages letter inbox", "M22 7 l-8.991 5.727 a2 2 0 0 1 -2.009 0 L2 7 M4 4 h16 a2 2 0 0 1 2 2 v12 a2 2 0 0 1 -2 2 h-16 a2 2 0 0 1 -2 -2 v-12 a2 2 0 0 1 2 -2 z"),
    icon("hash", "Hashtag", "tag topic", "M4 9 L20 9 M4 15 L20 15 M10 3 L8 21 M16 3 L14 21"),
    icon("newspaper", "News", "articles press headlines", "M15 18 h-5 M18 14 h-8 M4 22 h16 a2 2 0 0 0 2 -2 V4 a2 2 0 0 0 -2 -2 H8 a2 2 0 0 0 -2 2 v16 a2 2 0 0 1 -4 0 v-9 a2 2 0 0 1 2 -2 h2 M11 6 h6 a1 1 0 0 1 1 1 v2 a1 1 0 0 1 -1 1 h-6 a1 1 0 0 1 -1 -1 v-2 a1 1 0 0 1 1 -1 z"),
    icon("book", "Book", "reading articles learn", "M12 5 v16 M20.001 19 A2 2 0 0 0 22 17 V5 a2 2 0 0 0 -1.999 -2 L16 3.002 A5 5 0 0 0 12 5 a5 5 0 0 0 -4 -2 H4 a2 2 0 0 0 -2 2 v12 a2 2 0 0 0 1.999 2 H8 a5 5 0 0 1 4 2 5 5 0 0 1 4 -2 z"),
    icon("bookmark", "Bookmark", "saved later", "M17 3 a2 2 0 0 1 2 2 v15 a1 1 0 0 1 -1.496 0.868 l-4.512 -2.578 a2 2 0 0 0 -1.984 0 l-4.512 2.578 A1 1 0 0 1 5 20 V5 a2 2 0 0 1 2 -2 z"),
    icon("feather", "Feather", "writing raven quill", "M14.086 18.412 A2 2 0 0 1 12.67 19 H5 v-7.672 a2 2 0 0 1 0.586 -1.414 L11.75 3.75 a6 6 0 1 1 8.49 8.49 z M16 8 2 22 M17.488 15 H9"),
    icon("code", "Code", "dev programming software", "M16 18 l6 -6 -6 -6 M8 6 l-6 6 6 6"),
    icon("terminal", "Terminal", "dev shell linux", "M12 19 h8 M4 17 l6 -6 -6 -6"),
    icon("git", "Branch", "git dev code", "M15 6 a9 9 0 0 0 -9 9 V3 M15 6 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z M3 18 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z"),
    icon("bug", "Bug", "issues testing", "M12 20 v-9 M14 7 a4 4 0 0 1 4 4 v3 a6 6 0 0 1 -12 0 v-3 a4 4 0 0 1 4 -4 z M14.12 3.88 16 2 M21 21 a4 4 0 0 0 -3.81 -4 M21 5 a4 4 0 0 1 -3.55 3.97 M22 13 h-4 M3 21 a4 4 0 0 1 3.81 -4 M3 5 a4 4 0 0 0 3.55 3.97 M6 13 H2 M8 2 l1.88 1.88 M9 7.13 V6 a3 3 0 1 1 6 0 v1.13"),
    icon("wrench", "Tools", "work build fix", "M14.7 6.3 a1 1 0 0 0 0 1.4 l1.6 1.6 a1 1 0 0 0 1.4 0 l3.106 -3.105 c0.32 -0.322 0.863 -0.22 0.983 0.218 a6 6 0 0 1 -8.259 7.057 l-7.91 7.91 a1 1 0 0 1 -2.999 -3 l7.91 -7.91 a6 6 0 0 1 7.057 -8.259 c0.438 0.12 0.54 0.662 0.219 0.984 z"),
    icon("briefcase", "Work", "job business office", "M16 20 V4 a2 2 0 0 0 -2 -2 h-4 a2 2 0 0 0 -2 2 v16 M4 6 h16 a2 2 0 0 1 2 2 v10 a2 2 0 0 1 -2 2 h-16 a2 2 0 0 1 -2 -2 v-10 a2 2 0 0 1 2 -2 z"),
    icon("bitcoin", "Bitcoin", "money sats btc", "M10 20 v2 M10 2 v2 M14 20 v2 M14 2 v2 M6 12 h9 a4 4 0 0 1 0 8 H7 a1 1 0 0 1 -1 -1 V5 a1 1 0 0 1 1 -1 h7 a4 4 0 0 1 0 8"),
    icon("zap", "Bolt", "zaps lightning fast", "M15.914 4 a1.5 1.5 0 0 0 -2.474 -1.561 l-9 9 A1.5 1.5 0 0 0 5.5 14 h4.002 a0.5 0.5 0 0 1 0.471 0.666 L8.086 20 a1.5 1.5 0 0 0 2.475 1.56 l9 -9 A1.5 1.5 0 0 0 18.5 10 h-3.997 a0.5 0.5 0 0 1 -0.472 -0.667 z"),
    icon("wallet", "Wallet", "money finance", "M19 7 V4 a1 1 0 0 0 -1 -1 H5 a2 2 0 0 0 0 4 h15 a1 1 0 0 1 1 1 v4 h-3 a2 2 0 0 0 0 4 h3 a1 1 0 0 0 1 -1 v-2 a1 1 0 0 0 -1 -1 M3 5 v14 a2 2 0 0 0 2 2 h15 a1 1 0 0 0 1 -1 v-4"),
    icon("chart", "Chart", "stats dashboard analytics numbers", "M3 3 v16 a2 2 0 0 0 2 2 h16 M18 17 V9 M13 17 V5 M8 17 v-3"),
    icon("dashboard", "Dashboard", "widgets panels", "M4 3 h5 a1 1 0 0 1 1 1 v7 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-7 a1 1 0 0 1 1 -1 z M15 3 h5 a1 1 0 0 1 1 1 v3 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-3 a1 1 0 0 1 1 -1 z M15 12 h5 a1 1 0 0 1 1 1 v7 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-7 a1 1 0 0 1 1 -1 z M4 16 h5 a1 1 0 0 1 1 1 v3 a1 1 0 0 1 -1 1 h-5 a1 1 0 0 1 -1 -1 v-3 a1 1 0 0 1 1 -1 z"),
    icon("trending", "Trending", "popular growth", "M16 7 h6 v6 M22 7 l-8.5 8.5 -5 -5 L2 17"),
    icon("flame", "Fire", "hot popular", "M12 3 q1 4 4 6.5 t3 5.5 a1 1 0 0 1 -14 0 5 5 0 0 1 1 -3 1 1 0 0 0 5 0 c0 -2 -1.5 -3 -1.5 -5 q0 -2 2.5 -4"),
    icon("search", "Search", "find explore", "M21 21 l-4.34 -4.34 M3 11 a8 8 0 1 0 16 0 a8 8 0 1 0 -16 0 z"),
    icon("compass", "Compass", "discover explore", "M2 12 a10 10 0 1 0 20 0 a10 10 0 1 0 -20 0 z M16.24 7.76 l-1.804 5.411 a2 2 0 0 1 -1.265 1.265 L7.76 16.24 l1.804 -5.411 a2 2 0 0 1 1.265 -1.265 z"),
    icon("globe", "World", "global international web", "M2 12 a10 10 0 1 0 20 0 a10 10 0 1 0 -20 0 z M12 2 a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0 -20 M2 12 h20"),
    icon("map", "Place", "local city location", "M20 10 c0 4.993 -5.539 10.193 -7.399 11.799 a1 1 0 0 1 -1.202 0 C9.539 20.193 4 14.993 4 10 a8 8 0 0 1 16 0 M9 10 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z"),
    icon("plane", "Travel", "trip flight airplane", "M17.8 19.2 16 11 l3.5 -3.5 C21 6 21.5 4 21 3 c-1 -0.5 -3 0 -4.5 1.5 L13 8 4.8 6.2 c-0.5 -0.1 -0.9 0.1 -1.1 0.5 l-0.3 0.5 c-0.2 0.5 -0.1 1 0.3 1.3 L9 12 l-2 3 H4 l-1 1 3 2 2 3 1 -1 v-3 l3 -2 3.5 5.3 c0.3 0.4 0.8 0.5 1.3 0.3 l0.5 -0.2 c0.4 -0.3 0.6 -0.7 0.5 -1.2"),
    icon("calendar", "Calendar", "events dates", "M8 2 v3 M16 2 v3 M5 3 h14 a2 2 0 0 1 2 2 v14 a2 2 0 0 1 -2 2 h-14 a2 2 0 0 1 -2 -2 v-14 a2 2 0 0 1 2 -2 z M3 9 h18"),
    icon("music", "Music", "songs audio", "M21 16 V3 a1 1 0 0 0 -1.28 -0.96 l-10 2.917 a1 1 0 0 0 -0.72 0.96 V19 M15 16 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z M3 19 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z"),
    icon("mic", "Microphone", "podcast voice audio rooms", "M12 19 v3 M19 10 v2 a7 7 0 0 1 -14 0 v-2 M12 2 h0 a3 3 0 0 1 3 3 v7 a3 3 0 0 1 -3 3 h-0 a3 3 0 0 1 -3 -3 v-7 a3 3 0 0 1 3 -3 z"),
    icon("headphones", "Headphones", "listen podcast music", "M3 14 h3 a2 2 0 0 1 2 2 v3 a2 2 0 0 1 -2 2 H5 a2 2 0 0 1 -2 -2 v-7 a9 9 0 0 1 18 0 v7 a2 2 0 0 1 -2 2 h-1 a2 2 0 0 1 -2 -2 v-3 a2 2 0 0 1 2 -2 h3"),
    icon("camera", "Camera", "photos pictures photography", "M13.997 4 a2 2 0 0 1 1.76 1.05 l0.486 0.9 A2 2 0 0 0 18.003 7 H20 a2 2 0 0 1 2 2 v9 a2 2 0 0 1 -2 2 H4 a2 2 0 0 1 -2 -2 V9 a2 2 0 0 1 2 -2 h1.997 a2 2 0 0 0 1.759 -1.048 l0.489 -0.904 A2 2 0 0 1 10.004 4 z M9 13 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z"),
    icon("image", "Pictures", "photos art gallery", "M5 3 h14 a2 2 0 0 1 2 2 v14 a2 2 0 0 1 -2 2 h-14 a2 2 0 0 1 -2 -2 v-14 a2 2 0 0 1 2 -2 z M7 9 a2 2 0 1 0 4 0 a2 2 0 1 0 -4 0 z M21 15 l-3.086 -3.086 a2 2 0 0 0 -2.828 0 L6 21"),
    icon("video", "Video", "film streams live", "M16 13 l5.223 3.482 a0.5 0.5 0 0 0 0.777 -0.416 V7.87 a0.5 0.5 0 0 0 -0.752 -0.432 L16 10.5 M4 6 h10 a2 2 0 0 1 2 2 v8 a2 2 0 0 1 -2 2 h-10 a2 2 0 0 1 -2 -2 v-8 a2 2 0 0 1 2 -2 z"),
    icon("tv", "TV", "shows streams watch", "M17 2 l-5 5 -5 -5 M4 7 h16 a2 2 0 0 1 2 2 v11 a2 2 0 0 1 -2 2 h-16 a2 2 0 0 1 -2 -2 v-11 a2 2 0 0 1 2 -2 z"),
    icon("radio", "Broadcast", "live radio relay", "M16.247 7.761 a6 6 0 0 1 0 8.478 M19.075 4.933 a10 10 0 0 1 0 14.134 M4.925 19.067 a10 10 0 0 1 0 -14.134 M7.753 16.239 a6 6 0 0 1 0 -8.478 M10 12 a2 2 0 1 0 4 0 a2 2 0 1 0 -4 0 z"),
    icon("palette", "Art", "design paint creative", "M12 22 a1 1 0 0 1 0 -20 10 9 0 0 1 10 9 5 5 0 0 1 -5 5 h-2.25 a1.75 1.75 0 0 0 -1.4 2.8 l0.3 0.4 a1.75 1.75 0 0 1 -1.4 2.8 z M13 6.5 a0.5 0.5 0 1 0 1 0 a0.5 0.5 0 1 0 -1 0 z M17 10.5 a0.5 0.5 0 1 0 1 0 a0.5 0.5 0 1 0 -1 0 z M6 12.5 a0.5 0.5 0 1 0 1 0 a0.5 0.5 0 1 0 -1 0 z M8 7.5 a0.5 0.5 0 1 0 1 0 a0.5 0.5 0 1 0 -1 0 z"),
    icon("game", "Games", "gaming play", "M6 11 L10 11 M8 9 L8 13 M15 12 L15.01 12 M18 10 L18.01 10 M17.32 5 H6.68 a4 4 0 0 0 -3.978 3.59 l-0.017 0.152 C2.604 9.416 2 14.456 2 16 a3 3 0 0 0 3 3 c1 0 1.5 -0.5 2 -1 l1.414 -1.414 A2 2 0 0 1 9.828 16 h4.344 a2 2 0 0 1 1.414 0.586 L17 18 c0.5 0.5 1 1 2 1 a3 3 0 0 0 3 -3 c0 -1.545 -0.604 -6.584 -0.685 -7.258 q-0.01 -0.075 -0.017 -0.151 A4 4 0 0 0 17.32 5"),
    icon("trophy", "Trophy", "sports win", "M10 14.66 V17 a1 1 0 0 1 -1 1 2 2 0 0 0 -2 2 v2 M14 14.66 V17 a1 1 0 0 0 1 1 2 2 0 0 1 2 2 v2 M17.916 10 H19.5 A2.5 2.5 0 0 0 22 7.5 V5 a1 1 0 0 0 -1 -1 h-3 M4 22 h16 M6 9 a6 6 0 0 0 12 0 V3 a1 1 0 0 0 -1 -1 H7 a1 1 0 0 0 -1 1 z M6.084 10 H4.5 A2.5 2.5 0 0 1 2 7.5 V5 a1 1 0 0 1 1 -1 h3"),
    icon("coffee", "Coffee", "break morning cafe", "M10 2 v2 M14 2 v2 M16 8 a1 1 0 0 1 1 1 v8 a4 4 0 0 1 -4 4 H7 a4 4 0 0 1 -4 -4 V9 a1 1 0 0 1 1 -1 h14 a4 4 0 1 1 0 8 h-1 M6 2 v2"),
    icon("food", "Food", "cooking restaurant recipes", "M3 2 v7 c0 1.1 0.9 2 2 2 h4 a2 2 0 0 0 2 -2 V2 M7 2 v20 M21 15 V2 a5 5 0 0 0 -5 5 v6 c0 1.1 0.9 2 2 2 z m0 0 v7"),
    icon("leaf", "Leaf", "nature garden plants", "M11 20 a10 10 0 0 0 10 -10 25.9 25.9 0 0 0 -1.04 -7.281 1 1 0 0 0 -1.755 -0.325 C15.833 5.5 13 5.5 9.8 6.1 A7 7 0 0 0 11 20 M2 21 a5 5 0 0 1 2.911 -4.544 C7.613 15.212 8.351 15.24 11 13"),
    icon("bird", "Bird", "raven nature", "M16 7 h0.01 M3.4 18 H12 a8 8 0 0 0 8 -8 V7 a4 4 0 0 0 -7.28 -2.3 L2 20 M20 7 l2 0.5 -2 0.5 M10 18 v3 M14 17.75 V21 M7 18 a6 6 0 0 0 3.84 -10.61"),
    icon("paw", "Pets", "animals dog cat", "M9 4 a2 2 0 1 0 4 0 a2 2 0 1 0 -4 0 z M16 8 a2 2 0 1 0 4 0 a2 2 0 1 0 -4 0 z M18 16 a2 2 0 1 0 4 0 a2 2 0 1 0 -4 0 z M9 10 a5 5 0 0 1 5 5 v3.5 a3.5 3.5 0 0 1 -6.84 1.045 q-0.64 -2.065 -2.7 -2.705 A3.5 3.5 0 0 1 5.5 10 Z"),
    icon("sun", "Sun", "day morning weather", "M8 12 a4 4 0 1 0 8 0 a4 4 0 1 0 -8 0 z M12 2 v2 M12 20 v2 M4.93 4.93 l1.41 1.41 M17.66 17.66 l1.41 1.41 M2 12 h2 M20 12 h2 M6.34 17.66 l-1.41 1.41 M19.07 4.93 l-1.41 1.41"),
    icon("moon", "Moon", "night late", "M20.985 12.486 a9 9 0 1 1 -9.473 -9.472 c0.405 -0.022 0.617 0.46 0.402 0.803 a6 6 0 0 0 8.268 8.268 c0.344 -0.215 0.825 -0.004 0.803 0.401"),
    icon("cloud", "Cloud", "weather", "M17.5 19 H9 a7 7 0 1 1 6.71 -9 h1.79 a4.5 4.5 0 1 1 0 9"),
    icon("rocket", "Rocket", "launch projects startup", "M12 15 v5 s3.03 -0.55 4 -2 c1.08 -1.62 0 -5 0 -5 M4.5 16.5 c-1.5 1.26 -2 5 -2 5 s3.74 -0.5 5 -2 c0.71 -0.84 0.7 -2.13 -0.09 -2.91 a2.18 2.18 0 0 0 -2.91 -0.09 M9 12 a22 22 0 0 1 2 -3.95 A12.88 12.88 0 0 1 22 2 c0 2.72 -0.78 7.5 -6 11 a22.4 22.4 0 0 1 -4 2 z M9 12 H4 s0.55 -3.03 2 -4 c1.62 -1.08 5 0.05 5 0.05"),
    icon("lightbulb", "Ideas", "idea inspiration", "M15 14 c0.2 -1 0.7 -1.7 1.5 -2.5 1 -0.9 1.5 -2.2 1.5 -3.5 A6 6 0 0 0 6 8 c0 1 0.2 2.2 1.5 3.5 0.7 0.7 1.3 1.5 1.5 2.5 M9 18 h6 M10 22 h4"),
    icon("flask", "Science", "lab research experiments", "M14 2 v6 a2 2 0 0 0 0.245 0.96 l5.51 10.08 A2 2 0 0 1 18 22 H6 a2 2 0 0 1 -1.755 -2.96 l5.51 -10.08 A2 2 0 0 0 10 8 V2 M6.453 15 h11.094 M8.5 2 h7"),
    icon("school", "Learning", "education school study", "M21.42 10.922 a1 1 0 0 0 -0.019 -1.838 L12.83 5.18 a2 2 0 0 0 -1.66 0 L2.6 9.08 a1 1 0 0 0 0 1.832 l8.57 3.908 a2 2 0 0 0 1.66 0 z M22 10 v6 M6 12.5 V16 a6 3 0 0 0 12 0 v-3.5"),
    icon("shield", "Shield", "security privacy safety", "M20 13 c0 5 -3.5 7.5 -7.66 8.95 a1 1 0 0 1 -0.67 -0.01 C7.5 20.5 4 18 4 13 V6 a1 1 0 0 1 1 -1 c2 0 4.5 -1.2 6.24 -2.72 a1.17 1.17 0 0 1 1.52 0 C14.51 3.81 17 5 19 5 a1 1 0 0 1 1 1 z"),
    icon("lock", "Lock", "private secret", "M5 11 h14 a2 2 0 0 1 2 2 v7 a2 2 0 0 1 -2 2 h-14 a2 2 0 0 1 -2 -2 v-7 a2 2 0 0 1 2 -2 z M7 11 V7 a5 5 0 0 1 10 0 v4"),
    icon("eye", "Watch", "lists monitor look", "M2.062 12.348 a1 1 0 0 1 0 -0.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 0.696 10.75 10.75 0 0 1 -19.876 0 M9 12 a3 3 0 1 0 6 0 a3 3 0 1 0 -6 0 z"),
    icon("flag", "Flag", "politics important", "M4 22 V4 a1 1 0 0 1 0.4 -0.8 A6 6 0 0 1 8 2 c3 0 5 2 7.333 2 q2 0 3.067 -0.8 A1 1 0 0 1 20 4 v10 a1 1 0 0 1 -0.4 0.8 A6 6 0 0 1 16 16 c-3 0 -5 -2 -8 -2 a6 6 0 0 0 -4 1.528"),
    icon("sparkle", "Sparkles", "ai lenore magic new", "M11.017 2.814 a1 1 0 0 1 1.966 0 l1.051 5.558 a2 2 0 0 0 1.594 1.594 l5.558 1.051 a1 1 0 0 1 0 1.966 l-5.558 1.051 a2 2 0 0 0 -1.594 1.594 l-1.051 5.558 a1 1 0 0 1 -1.966 0 l-1.051 -5.558 a2 2 0 0 0 -1.594 -1.594 l-5.558 -1.051 a1 1 0 0 1 0 -1.966 l5.558 -1.051 a2 2 0 0 0 1.594 -1.594 z M20 2 v4 M22 4 h-4 M2 20 a2 2 0 1 0 4 0 a2 2 0 1 0 -4 0 z"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_gets_a_house_until_told_otherwise() {
        let house = Shown::Line(find("home").unwrap());
        assert_eq!(shown("Home", ""), house);
        assert_eq!(shown(" hOME ", ""), house);
        assert_eq!(shown("Home", "initials"), Shown::Initials("H".into()));
        assert_eq!(shown("Home", "emoji:🐦‍⬛"), Shown::Emoji("🐦‍⬛".into()));
        assert_eq!(shown("Home base", ""), Shown::Initials("HB".into()));
        assert_eq!(shown("🎵 tunes", ""), Shown::Initials("🎵T".into()));
        assert_eq!(shown("Work", "icon:code"), Shown::Line(find("code").unwrap()));
    }

    #[test]
    fn what_it_does_not_know_shows_as_initials() {
        for choice in ["icon:hologram", "emoji:", "emoji:not an emoji", "emoji:muchtoolong", "picture:x"] {
            assert_eq!(shown("Home", choice), Shown::Initials("H".into()), "{choice}");
            assert!(!valid(choice), "{choice}");
        }
        for choice in ["", "initials", "icon:bird", "emoji:👩🏻‍❤️‍💋‍👨🏼"] {
            assert!(valid(choice), "{choice}");
        }
    }

    #[test]
    fn found_by_label_and_words() {
        assert_eq!(search("").len(), ICONS.len());
        assert_eq!(search("BTC")[0].name, "bitcoin");
        assert!(search("podcast voice").iter().any(|i| i.name == "mic"));
        assert!(search("zzzqqq").is_empty());
    }

    #[test]
    fn names_are_unique_and_arcs_are_spelled_out() {
        for (n, i) in ICONS.iter().enumerate() {
            assert!(ICONS[..n].iter().all(|o| o.name != i.name), "{} twice", i.name);
            assert!(i.path.starts_with('M'), "{}", i.name);
            for part in i.path.split_inclusive(|c: char| c.is_ascii_alphabetic()).collect::<Vec<_>>().windows(2) {
                if part[0].ends_with(['a', 'A']) {
                    let args: Vec<&str> =
                        part[1].trim_end_matches(|c: char| c.is_ascii_alphabetic()).split_whitespace().collect();
                    assert!(args.len().is_multiple_of(7), "{}: {args:?}", i.name);
                    for arc in args.chunks(7) {
                        assert!(arc[3..5].iter().all(|f| matches!(*f, "0" | "1")), "{}: {arc:?}", i.name);
                    }
                }
            }
        }
    }
}
