//! Publications, grouped by kind. Every paper is a selectable item. Published
//! papers get a clickable DOI link and preprints an arXiv link; ⏎ opens the
//! DOI if there is one, else the preprint.

use ratzilla::ratatui::{
    style::{Modifier, Style},
    text::Span,
};
use unicode_width::UnicodeWidthStr;

use super::{Ctx, doc::Doc};
use crate::{
    app::Action,
    content::{ME, PUBLICATIONS, PubKind, Publication},
    theme::Theme,
};

const INDENT: usize = 5;

pub fn build(ctx: &Ctx) -> Doc {
    let t = ctx.theme;
    let mut doc = Doc::new(ctx.width);

    let count = |k: PubKind| PUBLICATIONS.iter().filter(|p| p.kind == k).count();
    let summary = format!(
        "{} journal · {} conference · {} workshop",
        count(PubKind::Journal),
        count(PubKind::Conference),
        count(PubKind::Workshop)
    );
    doc.heading("PUBLICATIONS", &summary, t);
    doc.paragraph(
        vec![Span::styled(
            "j/k select · ⏎ or click a link to open the paper",
            Style::new().fg(t.dim),
        )],
        1,
    );
    doc.blank();

    let indent = || vec![Span::raw(" ".repeat(INDENT))];
    for kind in PubKind::ALL {
        doc.rule(kind.heading(), t);
        doc.blank();
        for p in PUBLICATIONS.iter().filter(|p| p.kind == kind) {
            doc.begin_item();
            doc.wrapped(
                vec![Span::styled(
                    p.title,
                    Style::new().fg(t.fg).add_modifier(Modifier::BOLD),
                )],
                vec![Span::styled(
                    format!("{:<INDENT$}", p.year),
                    Style::new().fg(t.accent2),
                )],
                indent(),
            );
            doc.wrapped(authors(p.authors, t), indent(), indent());

            let mut venue = vec![Span::styled(
                p.venue,
                Style::new().fg(t.accent3).add_modifier(Modifier::ITALIC),
            )];
            if !p.note.is_empty() {
                venue.push(Span::styled(" · ", Style::new().fg(t.dim)));
                venue.push(Span::styled(p.note, Style::new().fg(t.dim)));
            }
            doc.wrapped(venue, indent(), indent());

            let links = paper_links(p, doc.width as usize - INDENT);
            for (label, url) in &links {
                doc.link(
                    indent(),
                    label.clone(),
                    url,
                    Style::new().fg(t.accent).add_modifier(Modifier::UNDERLINED),
                );
            }
            doc.end_item(links.into_iter().next().map(|(_, url)| Action::Open(url)));
            doc.blank();
        }
    }
    doc
}

/// `(label, url)` of a paper's links, the published version first. A label
/// that would not fit in `max_width` columns is shortened to its kind, since
/// links do not wrap.
fn paper_links(p: &Publication, max_width: usize) -> Vec<(String, String)> {
    let link = |kind: &str, id: &str, url: String| {
        let full = format!("{kind}:{id} ↗");
        let label = if full.width() <= max_width {
            full
        } else {
            format!("{kind} ↗")
        };
        (label, url)
    };
    let mut links = Vec::new();
    if !p.doi.is_empty() {
        links.push(link("DOI", p.doi, format!("https://doi.org/{}", p.doi)));
    }
    if !p.arxiv.is_empty() {
        links.push(link(
            "arXiv",
            p.arxiv,
            format!("https://arxiv.org/abs/{}", p.arxiv),
        ));
    }
    links
}

/// Author list with the site owner's name highlighted.
fn authors(list: &'static str, t: &Theme) -> Vec<Span<'static>> {
    let other = Style::new().fg(t.dim);
    let me = Style::new().fg(t.fg).add_modifier(Modifier::BOLD);
    let mut spans = Vec::new();
    let mut rest = list;
    while let Some(i) = rest.find(ME) {
        if i > 0 {
            spans.push(Span::styled(&rest[..i], other));
        }
        spans.push(Span::styled(ME, me));
        rest = &rest[i + ME.len()..];
    }
    if !rest.is_empty() {
        spans.push(Span::styled(rest, other));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::NORD;

    #[test]
    fn own_name_is_highlighted() {
        let spans = authors("O. Gamache, M. Boxan, and F. Pomerleau", &NORD);
        let texts: Vec<&str> = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(
            texts,
            vec!["O. Gamache, ", "M. Boxan", ", and F. Pomerleau"]
        );
        assert!(spans[1].style.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn every_paper_is_an_item_with_its_links() {
        let ctx = Ctx {
            width: 60,
            theme: &NORD,
            cell_aspect: 0.5,
        };
        let doc = build(&ctx);
        assert_eq!(doc.items.len(), PUBLICATIONS.len());
        let ids = PUBLICATIONS
            .iter()
            .map(|p| !p.doi.is_empty() as usize + !p.arxiv.is_empty() as usize);
        assert_eq!(doc.links.len(), ids.sum::<usize>());
        assert!(doc.lines.iter().all(|l| l.width() <= 60 + 2));
        let narrow = build(&Ctx { width: 36, ..ctx });
        assert!(
            narrow.lines.iter().all(|l| l.width() <= 36),
            "long DOIs are shortened"
        );
    }

    #[test]
    fn enter_opens_the_doi_before_the_preprint() {
        let p = Publication {
            kind: PubKind::Journal,
            year: 2026,
            title: "",
            authors: "",
            venue: "",
            note: "",
            arxiv: "2608.27628",
            doi: "10.1109/TFR.2025.3566694",
        };
        let links = paper_links(&p, 80);
        assert_eq!(
            links[0],
            (
                "DOI:10.1109/TFR.2025.3566694 ↗".into(),
                "https://doi.org/10.1109/TFR.2025.3566694".into()
            )
        );
        assert_eq!(links[1].1, "https://arxiv.org/abs/2608.27628");
        assert_eq!(paper_links(&p, 20)[0].0, "DOI ↗");
    }
}
