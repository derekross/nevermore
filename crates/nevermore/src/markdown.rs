//! Long-form (NIP-23) markdown into blocks the reader shows: rich-text runs
//! built here from escaped text, and images on their own (loaded lazily, and
//! only when media from the author may load). Raw HTML in an article is shown
//! as text, never rendered.

use nm_core::nostr_sdk::prelude::*;
use pulldown_cmark::{Event as Md, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::Serialize;

use crate::content::escape;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Block {
    /// Rich text (Qt's subset): headings, paragraphs, lists, quotes, code.
    Html {
        html: String,
    },
    Image {
        url: String,
        alt: String,
    },
}

const LINK: &str = "color:#010203;text-decoration:none";
/// The real host shown after a link (muted).
const HOST: &str = "color:#888888;font-size:small";

fn safe_href(url: &str) -> Option<String> {
    let u = url.trim();
    (u.starts_with("https://") || u.starts_with("http://") || u.starts_with("nostr:")).then(|| escape(u))
}

/// Render an article's markdown. `name` gives display names for mentions.
pub fn render(md: &str, name: impl Fn(&PublicKey) -> Option<String>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut html = String::new();
    // Inside a link: its text is plain (no nested anchors).
    let mut in_link = 0usize;
    let mut in_code = false;
    // The open link's real host and its visible text, so a link whose text
    // names somewhere else (`[mybank.com](https://evil.example)`) shows where
    // it really goes.
    let mut link_host: Option<String> = None;
    let mut link_text = String::new();
    let mut image: Option<(String, String)> = None;
    let flush = |html: &mut String, out: &mut Vec<Block>| {
        if !html.trim().is_empty() {
            out.push(Block::Html { html: std::mem::take(html) });
        }
        html.clear();
    };
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for ev in Parser::new_ext(md, opts) {
        if let Some((_, alt)) = image.as_mut() {
            match ev {
                Md::End(TagEnd::Image) => {
                    let (url, alt) = image.take().expect("in an image");
                    flush(&mut html, &mut out);
                    out.push(Block::Image { url, alt });
                }
                Md::Text(t) | Md::Code(t) => alt.push_str(&t),
                _ => {}
            }
            continue;
        }
        match ev {
            Md::Start(tag) => match tag {
                Tag::Paragraph => html.push_str("<p>"),
                Tag::Heading { level, .. } => {
                    let n = match level {
                        HeadingLevel::H1 => 2,
                        HeadingLevel::H2 => 3,
                        _ => 4,
                    };
                    html.push_str(&format!("<h{n}>"));
                }
                Tag::BlockQuote(_) => html.push_str("<blockquote>"),
                Tag::CodeBlock(_) => {
                    in_code = true;
                    html.push_str("<pre>");
                }
                Tag::List(Some(start)) => html.push_str(&format!("<ol start=\"{start}\">")),
                Tag::List(None) => html.push_str("<ul>"),
                Tag::Item => html.push_str("<li>"),
                Tag::Emphasis => html.push_str("<i>"),
                Tag::Strong => html.push_str("<b>"),
                Tag::Strikethrough => html.push_str("<s>"),
                Tag::Link { dest_url, .. } => {
                    in_link += 1;
                    link_text.clear();
                    link_host = Url::parse(dest_url.trim())
                        .ok()
                        .filter(|u| matches!(u.scheme(), "http" | "https"))
                        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_lowercase()));
                    match safe_href(&dest_url) {
                        Some(href) => html.push_str(&format!("<a href=\"{href}\" style=\"{LINK}\">")),
                        None => html.push_str("<span>"),
                    }
                }
                Tag::Image { dest_url, .. } => {
                    let url = dest_url.trim().to_string();
                    if url.starts_with("https://") || url.starts_with("http://") {
                        image = Some((url, String::new()));
                    }
                }
                Tag::Table(_) => html.push_str("<table border=\"1\" cellpadding=\"4\" cellspacing=\"0\">"),
                Tag::TableHead => html.push_str("<tr>"),
                Tag::TableRow => html.push_str("<tr>"),
                Tag::TableCell => html.push_str("<td>"),
                _ => {}
            },
            Md::End(tag) => match tag {
                TagEnd::Paragraph => html.push_str("</p>"),
                TagEnd::Heading(level) => {
                    let n = match level {
                        HeadingLevel::H1 => 2,
                        HeadingLevel::H2 => 3,
                        _ => 4,
                    };
                    html.push_str(&format!("</h{n}>"));
                }
                TagEnd::BlockQuote(_) => html.push_str("</blockquote>"),
                TagEnd::CodeBlock => {
                    in_code = false;
                    html.push_str("</pre>");
                }
                TagEnd::List(true) => html.push_str("</ol>"),
                TagEnd::List(false) => html.push_str("</ul>"),
                TagEnd::Item => html.push_str("</li>"),
                TagEnd::Emphasis => html.push_str("</i>"),
                TagEnd::Strong => html.push_str("</b>"),
                TagEnd::Strikethrough => html.push_str("</s>"),
                TagEnd::Link => {
                    in_link = in_link.saturating_sub(1);
                    // Closes whichever opened (<a> or <span>): Qt accepts either.
                    html.push_str("</a>");
                    if let Some(host) = link_host.take() {
                        let text = link_text.trim().to_lowercase();
                        if !text.contains(&host) {
                            html.push_str(&format!(" <span style=\"{HOST}\">({})</span>", escape(&host)));
                        }
                    }
                }
                TagEnd::Table => html.push_str("</table>"),
                TagEnd::TableHead | TagEnd::TableRow => html.push_str("</tr>"),
                TagEnd::TableCell => html.push_str("</td>"),
                _ => {}
            },
            Md::Text(t) if in_code || in_link > 0 => {
                if in_link > 0 {
                    link_text.push_str(&t);
                }
                html.push_str(&escape(&t))
            }
            // Plain text: nostr mentions, bare links and hashtags as in notes.
            Md::Text(t) => {
                let c = crate::content::parse_with_emoji(&t, &Default::default());
                html.push_str(&crate::content::to_styled(&c.segs, &name, false));
            }
            Md::Code(t) => html.push_str(&format!("<code>{}</code>", escape(&t))),
            // Never render HTML from an article; show it as written.
            Md::Html(t) | Md::InlineHtml(t) => {
                let t = t.trim();
                if t.eq_ignore_ascii_case("<br>") || t.eq_ignore_ascii_case("<br/>") || t.eq_ignore_ascii_case("<br />")
                {
                    html.push_str("<br>");
                } else {
                    html.push_str(&escape(t));
                }
            }
            Md::SoftBreak => html.push(' '),
            Md::HardBreak => html.push_str("<br>"),
            Md::Rule => html.push_str("<hr>"),
            Md::TaskListMarker(done) => html.push_str(if done { "☑ " } else { "☐ " }),
            _ => {}
        }
    }
    flush(&mut html, &mut out);
    out
}

/// About how long it takes to read (238 words a minute), at least 1.
pub fn reading_minutes(md: &str) -> u32 {
    let words = md.split_whitespace().count() as u32;
    words.div_ceil(238).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_show_where_they_really_go() {
        let html = |md: &str| match &render(md, |_| None)[0] {
            Block::Html { html } => html.clone(),
            _ => panic!(),
        };
        let fake = html("[https://mybank.com](https://evil.example/login)");
        assert!(fake.contains("(evil.example)"), "{fake}");
        let honest = html("[evil.example docs](https://www.evil.example/docs)");
        assert!(!honest.contains("(evil.example)"), "{honest}");
    }

    fn html_of(blocks: &[Block]) -> String {
        blocks
            .iter()
            .filter_map(|b| match b {
                Block::Html { html } => Some(html.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn renders_structure_and_splits_out_images() {
        let b =
            render("# Title\n\nSome *em* and **bold**.\n\n![a cat](https://x.example/cat.jpg)\n\n- one\n- two", |_| {
                None
            });
        assert!(matches!(&b[0], Block::Html { html } if html.contains("<h2>Title</h2>") && html.contains("<i>em</i>")));
        assert_eq!(b[1], Block::Image { url: "https://x.example/cat.jpg".into(), alt: "a cat".into() });
        assert!(html_of(&b).contains("<ul><li>one</li>"));
    }

    #[test]
    fn never_renders_article_html_or_unsafe_links() {
        let b = render(
            "<img src=\"https://tracker.example/p.gif\">\n\nHi <script>x</script> [click](javascript:alert(1))",
            |_| None,
        );
        let h = html_of(&b);
        assert!(!h.contains("<img") && !h.contains("<script"), "{h}");
        assert!(!h.contains("javascript:"), "{h}");
        assert!(b.iter().all(|x| !matches!(x, Block::Image { .. })), "HTML img is not an image block");
    }

    #[test]
    fn mentions_get_names() {
        let k = Keys::generate().public_key();
        let b = render(&format!("Thanks nostr:{}!", k.to_bech32().unwrap()), |_| Some("Mara".into()));
        assert!(html_of(&b).contains("@Mara"));
    }

    #[test]
    fn reading_time() {
        assert_eq!(reading_minutes("word "), 1);
        assert_eq!(reading_minutes(&"word ".repeat(500)), 3);
    }
}
