//! About page: name, short bio, facts and email, with the profile photo at
//! the top right (below them on narrow screens), followed by the education
//! and experience timelines. A small snowman stands at the bottom right.

use ratzilla::ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use super::{
    Ctx,
    doc::{Doc, DocImage},
    timeline,
};
use crate::{content, gallery, theme::Theme};

/// Width of the key column in the facts list.
const KEY_W: usize = 14;
/// Width of the framed profile photo in columns, frame included.
const PHOTO_W: usize = 24;
/// Narrowest the bio may get when the photo stands beside it.
const INTRO_MIN_W: usize = 48;
/// Columns between the bio and the photo.
const PHOTO_GAP: usize = 4;

pub fn build(ctx: &Ctx) -> Doc {
    let t = ctx.theme;
    let width = ctx.width as usize;
    let mut doc = Doc::new(ctx.width);

    match gallery::profile_photo() {
        Some(i) if width >= INTRO_MIN_W + PHOTO_GAP + PHOTO_W => {
            let mut left = Doc::new((width - PHOTO_GAP - PHOTO_W) as u16);
            intro(&mut left, t);
            let mut right = Doc::new(PHOTO_W as u16);
            framed_photo(&mut right, i, PHOTO_W, ctx.cell_aspect, t);
            doc.columns(left, right, PHOTO_GAP);
        }
        photo => {
            intro(&mut doc, t);
            if let Some(i) = photo {
                doc.blank();
                framed_photo(&mut doc, i, PHOTO_W.min(width), ctx.cell_aspect, t);
            }
        }
    }

    let sections = [
        ("EDUCATION", "", content::EDUCATION),
        ("EXPERIENCE", "work & internships", content::EXPERIENCE),
    ];
    for (title, subtitle, entries) in sections {
        doc.blank();
        doc.blank();
        timeline::section(&mut doc, t, title, subtitle, entries);
    }
    doc.blank();
    doc.lines.extend(snowman(width, t));
    doc
}

/// Name, bio, the facts list and the links (one clickable row each).
fn intro(doc: &mut Doc, t: &Theme) {
    doc.heading(content::NAME, content::LOCATION, t);
    doc.blank();
    for para in content::BIO {
        doc.paragraph(vec![Span::styled(*para, Style::new().fg(t.fg))], 0);
        doc.blank();
    }

    let key_style = Style::new().fg(t.accent).add_modifier(Modifier::BOLD);
    let key = |k: &str| Span::styled(format!("{k:<KEY_W$}"), key_style);
    for fact in content::FACTS {
        doc.wrapped(
            vec![Span::styled(fact.value, Style::new().fg(t.fg))],
            vec![key(fact.key)],
            vec![Span::raw(" ".repeat(KEY_W))],
        );
    }
    for link in content::LINKS {
        let label = format!("{} ↗", link.label);
        // Links do not wrap: when the row would be too long, the link goes
        // on its own row under the key.
        let prefix = if KEY_W + label.width() <= doc.width as usize {
            vec![key(link.key)]
        } else {
            doc.line(Line::from(key(link.key)));
            vec![Span::raw("  ")]
        };
        doc.link(
            prefix,
            label,
            link.url,
            Style::new().fg(t.fg).add_modifier(Modifier::UNDERLINED),
        );
    }
}

/// Appends a rounded frame `w` columns wide, sized to the photo's aspect
/// ratio, with photo `i` inside it.
fn framed_photo(doc: &mut Doc, i: usize, w: usize, cell_aspect: f64, t: &Theme) {
    let Some(photo) = gallery::photos().get(i) else {
        return;
    };
    let inner_w = w.saturating_sub(2);
    let inner_h = (inner_w as f64 * cell_aspect / photo.aspect()).round() as usize;
    if inner_w < 4 || inner_h < 2 {
        return;
    }
    let frame = Style::new().fg(t.dim);
    let top = doc.len();
    doc.line(Span::styled(format!("╭{}╮", "─".repeat(inner_w)), frame));
    for _ in 0..inner_h {
        doc.line(Span::styled(format!("│{}│", " ".repeat(inner_w)), frame));
    }
    doc.line(Span::styled(format!("╰{}╯", "─".repeat(inner_w)), frame));
    doc.image(DocImage {
        photo: i,
        row: top + 1,
        x: 1,
        w: inner_w as u16,
        h: inner_h as u16,
    });
}

/// Each row: the art and a same-length color mask
/// (h = hat, f = snow, a = nose/buttons, d = stick arms).
const SNOWMAN: &[(&str, &str)] = &[
    ("    ___    ", "    hhh    "),
    ("  _|___|_  ", "  hhhhhhh  "),
    ("   (o>o)   ", "   ffaff   "),
    ("\\__( • )__/", "dddffaffddd"),
    ("  (  •  )  ", "  fffafff  "),
];
const SNOWMAN_W: usize = 11;
const GROUND_W: usize = 17;

/// The snowman on its patch of snow, at the right edge of `width` columns.
fn snowman(width: usize, t: &Theme) -> Vec<Line<'static>> {
    let ground_x = width.saturating_sub(GROUND_W);
    let left = |w: usize| " ".repeat(ground_x + (GROUND_W - w) / 2);
    let mut lines = Vec::new();
    for (art, mask) in SNOWMAN {
        let mut spans = vec![Span::raw(left(SNOWMAN_W))];
        let mut run = String::new();
        let mut run_role = None;
        for (ch, role) in art.chars().zip(mask.chars()) {
            if run_role.is_some_and(|r| r != role) {
                spans.push(Span::styled(
                    std::mem::take(&mut run),
                    role_style(run_role.unwrap(), t),
                ));
            }
            run_role = Some(role);
            run.push(ch);
        }
        if let Some(role) = run_role {
            spans.push(Span::styled(run, role_style(role, t)));
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(vec![
        Span::raw(left(GROUND_W)),
        Span::styled("▔".repeat(GROUND_W), Style::new().fg(t.dim)),
    ]));
    lines
}

fn role_style(role: char, t: &Theme) -> Style {
    match role {
        'h' => Style::new().fg(t.accent3).add_modifier(Modifier::BOLD),
        'a' => Style::new().fg(t.accent),
        'd' => Style::new().fg(t.dim),
        _ => Style::new().fg(t.fg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{theme::NORD, ui::doc::DocLink};

    fn build_at(width: u16) -> Doc {
        build(&Ctx {
            width,
            theme: &NORD,
            cell_aspect: 0.5,
        })
    }

    fn text(doc: &Doc) -> String {
        doc.lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn row_of(doc: &Doc, needle: &str) -> usize {
        doc.lines
            .iter()
            .position(|l| l.spans.iter().any(|s| s.content.contains(needle)))
            .unwrap_or_else(|| panic!("{needle} not found"))
    }

    fn email_link(doc: &Doc) -> &DocLink {
        let url = content::LINKS[0].url;
        doc.links.iter().find(|l| l.url == url).expect("email link")
    }

    #[test]
    fn email_is_a_clickable_row_under_the_facts_but_not_selectable() {
        for width in [40, 80, 110] {
            let doc = build_at(width);
            let last_fact = content::FACTS.last().unwrap();
            let email = email_link(&doc);
            assert_eq!(email.row, row_of(&doc, content::LINKS[0].label));
            assert!(email.row > row_of(&doc, last_fact.key), "width {width}");
            assert!(doc.items.is_empty(), "width {width}");
        }
    }

    #[test]
    fn every_link_is_a_clickable_row_at_every_width() {
        for width in [40, 80, 110] {
            let doc = build_at(width);
            for link in content::LINKS {
                let hit = doc
                    .links
                    .iter()
                    .find(|l| l.url == link.url)
                    .unwrap_or_else(|| panic!("{} at width {width}", link.key));
                assert_eq!(hit.row, row_of(&doc, link.label), "width {width}");
                assert!(hit.x + hit.width <= width, "width {width}");
            }
        }
        assert!(
            content::LINKS
                .iter()
                .any(|l| l.url == "https://www.linkedin.com/in/matej-boxan/")
        );
    }

    #[test]
    fn profile_photo_is_top_right_when_wide() {
        let Some(i) = gallery::profile_photo() else {
            return;
        };
        let doc = build_at(110);
        let [img] = doc.images.as_slice() else {
            panic!("one photo");
        };
        assert_eq!((img.photo, img.row), (i, 1), "top-aligned with the name");
        assert_eq!(img.w as usize, PHOTO_W - 2);
        // The frame ends at the right edge, beside the text.
        assert_eq!((img.x + img.w + 1) as usize, 110);
        let email = email_link(&doc);
        assert!(email.x + email.width < img.x);
        assert!(doc.lines.iter().all(|l| l.width() <= 110));
    }

    #[test]
    fn profile_photo_goes_below_the_email_when_narrow() {
        if gallery::profile_photo().is_none() {
            return;
        }
        for width in [36, 70] {
            let doc = build_at(width);
            let [img] = doc.images.as_slice() else {
                panic!("one photo at width {width}");
            };
            assert_eq!(img.x, 1, "width {width}");
            assert_eq!(img.w as usize, PHOTO_W.min(width as usize) - 2);
            assert!(img.row > email_link(&doc).row, "width {width}");
            assert!(img.row < row_of(&doc, "EXPERIENCE"), "width {width}");
            assert!(doc.lines.iter().all(|l| l.width() <= width as usize));
            // The frame closes right below the photo.
            let bottom = &doc.lines[img.row + img.h as usize];
            assert!(bottom.spans[0].content.starts_with('╰'));
        }
    }

    #[test]
    fn snowman_stands_at_the_bottom_right() {
        for width in [50, 100] {
            let doc = build_at(width);
            let ground = doc.len() - 1;
            assert_eq!(row_of(&doc, "▔"), ground);
            assert_eq!(row_of(&doc, "_|___|_"), ground - (SNOWMAN.len() - 1));
            assert!(ground > row_of(&doc, "EXPERIENCE"));
            assert_eq!(doc.lines[ground].width(), width as usize, "flush right");
            assert!(doc.lines.iter().all(|l| l.width() <= width as usize));
        }
    }

    #[test]
    fn snowman_rows_are_aligned() {
        for (art, mask) in SNOWMAN {
            assert_eq!(art.chars().count(), SNOWMAN_W, "{art}");
            assert_eq!(mask.chars().count(), SNOWMAN_W, "{mask}");
        }
    }

    #[test]
    fn about_contains_all_sections_and_every_entry() {
        let doc = build_at(80);
        let all = text(&doc);
        for heading in ["EXPERIENCE", "EDUCATION"] {
            assert!(all.contains(heading), "missing {heading}");
        }
        assert!(row_of(&doc, "EDUCATION") < row_of(&doc, "EXPERIENCE"));
        for e in content::EXPERIENCE.iter().chain(content::EDUCATION) {
            assert!(all.contains(e.title), "missing {}", e.title);
        }
        assert!(doc.lines.iter().all(|l| l.width() <= 80));
    }
}
