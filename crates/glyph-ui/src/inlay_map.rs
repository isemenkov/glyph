use std::ops;

use glyph_render::ColorSpan;

/// A text put into a row in place of `bytes` of it, or before a byte when
/// they are empty.
pub(crate) struct Insert<'t> {
    pub(crate) bytes: ops::Range<usize>,
    pub(crate) text: &'t str,
    /// Its look; `None` for that of the first byte it is in place of.
    pub(crate) look: Option<ColorSpan>,
}

/// `text` with each of `inserts`, sorted and not overlapping, put in, and
/// `colors`, sorted, moved with the bytes they cover: a span an insert
/// falls inside goes on on both sides of it.
pub(crate) fn insert_texts<'t>(
    text: &str,
    colors: &[ColorSpan],
    inserts: impl IntoIterator<Item = Insert<'t>>,
) -> (String, Vec<ColorSpan>) {
    let mut out = String::with_capacity(text.len());
    // The runs of `text` that stay, and where each starts in `out`.
    let mut kept: Vec<(ops::Range<usize>, usize)> = Vec::new();
    let mut spans = Vec::new();
    let mut last = 0;
    for insert in inserts {
        let start = insert.bytes.start.clamp(last, text.len());
        if start > last {
            kept.push((last..start, out.len()));
            out.push_str(&text[last..start]);
        }
        last = insert.bytes.end.clamp(start, text.len());
        let look = insert.look.or_else(|| {
            let at = colors.partition_point(|span| span.bytes.end <= start);
            let span = colors.get(at)?;
            (span.bytes.start <= start).then(|| span.clone())
        });
        let from = out.len();
        out.push_str(insert.text);
        if let Some(look) = look.filter(|_| !insert.text.is_empty()) {
            spans.push(ColorSpan {
                bytes: from..out.len(),
                ..look
            });
        }
    }
    if last < text.len() {
        kept.push((last..text.len(), out.len()));
        out.push_str(&text[last..]);
    }
    for span in colors {
        let first = kept.partition_point(|(run, _)| run.end <= span.bytes.start);
        for (run, at) in kept[first..]
            .iter()
            .take_while(|(run, _)| run.start < span.bytes.end)
        {
            let start = span.bytes.start.max(run.start);
            let end = span.bytes.end.min(run.end);
            spans.push(ColorSpan {
                bytes: at + (start - run.start)..at + (end - run.start),
                ..span.clone()
            });
        }
    }
    spans.sort_by_key(|span| span.bytes.start);
    (out, spans)
}

#[cfg(test)]
mod tests {
    use glyph_render::{Face, Rgba};

    use super::*;

    fn span(bytes: ops::Range<usize>, n: u8) -> ColorSpan {
        ColorSpan {
            bytes,
            color: Rgba::rgb(n, n, n),
            face: Face::Regular,
        }
    }

    fn insert(bytes: ops::Range<usize>, text: &str, look: Option<u8>) -> Insert<'_> {
        Insert {
            bytes,
            text,
            look: look.map(|n| span(0..0, n)),
        }
    }

    fn texts<'a>(shown: &'a str, spans: &[ColorSpan]) -> Vec<(&'a str, u8)> {
        spans
            .iter()
            .map(|span| (&shown[span.bytes.clone()], span.color.0[0]))
            .collect()
    }

    #[test]
    fn inserts_move_and_cut_the_colors() {
        let text = "fn mé(x)";
        let colors = [span(0..2, 1), span(3..6, 2), span(6..9, 3)];
        let (shown, moved) = insert_texts(
            text,
            &colors,
            [
                insert(0..0, "<", Some(9)),
                insert(4..4, "!!", Some(9)),
                insert(7..7, "x: ", Some(9)),
            ],
        );
        assert_eq!(shown, "<fn m!!é(x: x)");
        assert_eq!(
            texts(&shown, &moved),
            [
                ("<", 9),
                ("fn", 1),
                ("m", 2),
                ("!!", 9),
                ("é", 2),
                ("(", 3),
                ("x: ", 9),
                ("x)", 3)
            ]
        );
    }

    #[test]
    fn stand_ins_replace_their_bytes_in_their_color() {
        let text = "- a **bé** c";
        let colors = [span(0..1, 1), span(4..11, 2), span(12..13, 3)];
        let (shown, moved) = insert_texts(
            text,
            &colors,
            [
                insert(0..1, "•", None),
                insert(4..6, "", None),
                insert(9..11, "", None),
                insert(12..12, "+", Some(9)),
            ],
        );
        assert_eq!(shown, "• a bé +c");
        assert_eq!(
            texts(&shown, &moved),
            [("•", 1), ("bé", 2), ("+", 9), ("c", 3)]
        );
        let (shown, moved) = insert_texts("a|", &[], [insert(1..2, "│", None)]);
        assert_eq!((shown.as_str(), moved.len()), ("a│", 0));
    }
}
