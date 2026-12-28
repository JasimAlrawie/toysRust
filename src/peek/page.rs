//! The pages the web view shows for what it cannot read by itself: Markdown and source code, which
//! can then be selected and copied.
use super::{draw::token_colour, highlight::{self, State}, markdown::{Block, Rich}};
use crate::settings::Argb;
use std::fmt::Write;

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn css(size: f32, wrap: bool) -> String {
    let white = if wrap { "pre-wrap" } else { "pre" };
    let mut out = format!(
        ":root{{color-scheme:light dark}}body{{font:14px 'Segoe UI',sans-serif;margin:16px;background:Canvas;color:CanvasText}}\
         pre,code{{font-family:'Cascadia Mono',Consolas,monospace}}pre{{font-size:{size}px;white-space:{white};tab-size:4;margin:0}}\
         blockquote{{border-left:3px solid #888;margin-left:0;padding-left:12px;opacity:.8}}\
         table{{border-collapse:collapse}}th,td{{border:1px solid #8886;padding:4px 10px;text-align:left}}\
         .doc pre{{background:#8882;padding:12px;border-radius:4px}}.item{{margin:4px 0}}img{{max-width:100%}}"
    );
    for dark in [false, true] {
        if dark {
            out += "@media(prefers-color-scheme:dark){";
        }
        for token in highlight::TOKENS {
            let Argb { r, g, b, .. } = token_colour(token, dark);
            let _ = write!(out, ".t{}{{color:#{r:02x}{g:02x}{b:02x}}}", token as u8);
        }
        if dark {
            out.push('}');
        }
    }
    out
}

/// `base` is the folder the file is in, for the pictures and links written relative to it.
fn page(base: &str, size: f32, wrap: bool, body: &str) -> String {
    format!("<!DOCTYPE html><meta charset=\"utf-8\"><base href=\"{}\"><style>{}</style>{body}", escape(base), css(size, wrap))
}

/// Source code, coloured as the window's own view colours it.
pub fn code(lines: &[String], name: &str, base: &str, size: f32, wrap: bool) -> String {
    let language = highlight::language(name);
    let mut state = State::Code;
    let mut body = String::from("<pre>");
    for line in lines {
        let mut at = 0;
        for (a, b, token) in language.map_or(vec![], |l| l.line(line, &mut state)) {
            if a >= at && b > a {
                let _ = write!(body, "{}<span class=\"t{}\">{}</span>", escape(&line[at..a]), token as u8, escape(&line[a..b]));
                at = b;
            }
        }
        body += &escape(&line[at..]);
        body.push('\n');
    }
    page(base, size, wrap, &(body + "</pre>"))
}

/// Text with its bold, links and so on. Spans are in UTF-16 units and do not overlap.
fn rich(r: &Rich) -> String {
    let units: Vec<u16> = r.text.encode_utf16().collect();
    let text = |a: usize, b: usize| escape(&String::from_utf16_lossy(&units[a.min(units.len())..b.min(units.len())])).replace('\n', "<br>");
    let (mut out, mut at) = (String::new(), 0);
    for s in &r.spans {
        out += &text(at, s.start);
        let mut inner = text(s.start, s.end);
        // A picture next to the file is shown; one from the web would tell its owner who looks.
        if let Some(src) = s.image.as_ref().filter(|u| !u.contains(':') && !u.starts_with(['/', '\\'])) {
            inner = format!("<img src=\"{}\" alt=\"{inner}\">", escape(src));
        }
        for (on, tag) in [(s.code, "code"), (s.strike, "s"), (s.italic && s.image.is_none(), "em"), (s.bold, "strong")] {
            if on {
                inner = format!("<{tag}>{inner}</{tag}>");
            }
        }
        if let Some(link) = &s.link {
            inner = format!("<a href=\"{}\">{inner}</a>", escape(link));
        }
        out += &inner;
        at = s.end;
    }
    out + &text(at, units.len())
}

pub fn markdown(blocks: &[Block], base: &str, size: f32) -> String {
    let mut body = String::from("<div class=\"doc\">");
    for block in blocks {
        let _ = match block {
            Block::Heading(level, t) => write!(body, "<h{level}>{}</h{level}>", rich(t)),
            Block::Paragraph(t) => write!(body, "<p>{}</p>", rich(t)),
            Block::Item(depth, sign, t) => write!(body, "<div class=\"item\" style=\"margin-left:{}px\">{} {}</div>", 16 + 24 * *depth as usize, escape(sign), rich(t)),
            Block::Quote(t) => write!(body, "<blockquote>{}</blockquote>", rich(t)),
            Block::Code(_, lines) => write!(body, "<pre>{}</pre>", escape(&lines.join("\n"))),
            Block::Table(rows) => {
                body += "<table>";
                for (i, row) in rows.iter().enumerate() {
                    let tag = if i == 0 { "th" } else { "td" };
                    body += "<tr>";
                    for cell in row {
                        let _ = write!(body, "<{tag}>{}</{tag}>", rich(cell));
                    }
                    body += "</tr>";
                }
                body += "</table>";
                Ok(())
            }
            Block::Rule => write!(body, "<hr>"),
        };
    }
    page(base, size, true, &(body + "</div>"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peek::markdown::parse;

    #[test]
    fn writes_pages_without_live_html() {
        let md = markdown(&parse("# A <b>\n\nx **y** [z](http://a?b&c \"t\") ![p](pic.png) ![q](http://evil/q.png)\n"), "file:///C:/d/", 14.);
        // Tags are left out by the parser, so none reaches the page.
        assert!(md.contains("<h1>A</h1>"), "{md}");
        assert!(md.contains("<strong>y</strong>") && md.contains("<a href=\"http://a?b&amp;c\">z</a>"));
        assert!(md.contains("<img src=\"pic.png\"") && !md.contains("src=\"http"));
        let code = code(&["let s = \"<script>\"; // ñ".into()], "a.rs", "file:///C:/d/", 14., false);
        assert!(!code.contains("<script>") && code.contains("&lt;script&gt;") && code.contains("class=\"t"));
    }
}
