//! The conversions of PowerToys' Advanced Paste: `AdvancedPaste.Core` and `HtmlToTextHelper`.
use super::markup::{self, Node};
use serde_json::{Map, Value, json};

/// The fragment of a `CF_HTML` block, or everything if it has no offsets.
pub fn fragment(cf_html: &[u8]) -> String {
    let head = String::from_utf8_lossy(&cf_html[..cf_html.len().min(512)]).into_owned();
    let offset = |key: &str| head.split(key).nth(1)?.lines().next()?.trim().parse::<usize>().ok();
    let part = offset("StartFragment:").zip(offset("EndFragment:")).and_then(|(a, b)| cf_html.get(a..b));
    String::from_utf8_lossy(part.unwrap_or(cf_html)).trim_end_matches('\0').to_string()
}

const BLOCKS: [&str; 30] = ["address", "article", "aside", "blockquote", "dd", "details", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hr", "li", "main", "nav", "ol", "p", "pre", "section", "table"];

/// Text of an HTML fragment, keeping the boundaries of blocks and preformatted space.
pub fn html_to_text(html: &str) -> String {
    #[derive(Default)]
    struct Out {
        text: String,
        /// Length up to the last character that comes from the document.
        content: usize,
        space: bool,
    }
    fn line_break(text: &mut String) {
        if !text.is_empty() && !text.ends_with(['\r', '\n']) {
            text.push('\n');
        }
    }
    fn walk(nodes: &[Node], pre: bool, o: &mut Out) {
        for node in nodes {
            match node {
                Node::Text(value) | Node::Cdata(value) => {
                    for c in value.chars() {
                        if !pre && matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0C') {
                            o.space = true;
                            continue;
                        }
                        if o.space && !o.text.is_empty() && !o.text.ends_with(['\r', '\n', '\t']) {
                            o.text.push(' ');
                        }
                        o.space = false;
                        o.text.push(c);
                        o.content = o.text.len();
                    }
                }
                Node::Element { name, attrs, children, .. } => {
                    let name = name.as_str();
                    if matches!(name, "head" | "script" | "style" | "template") || attrs.iter().any(|a| a.0 == "hidden") {
                        continue;
                    }
                    if name == "br" {
                        o.text.push('\n');
                        o.space = false;
                        continue;
                    }
                    let block = BLOCKS.contains(&name) || matches!(name, "tr" | "ul");
                    let cell = matches!(name, "td" | "th");
                    if block {
                        line_break(&mut o.text);
                        o.space = false;
                    }
                    walk(children, pre || name == "pre", o);
                    if block || cell {
                        o.space = false;
                        if cell {
                            o.text.push('\t');
                        } else {
                            if name == "tr" {
                                while o.text.len() > o.content && o.text.ends_with('\t') {
                                    o.text.pop();
                                }
                            }
                            line_break(&mut o.text);
                        }
                    }
                }
            }
        }
    }
    let mut o = Out::default();
    walk(&markup::parse(html, false).unwrap_or_default(), false, &mut o);
    o.text.truncate(o.content);
    crlf(&o.text)
}

pub fn crlf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n")
}

/// HTML (or plain text, read as HTML as PowerToys does) to Markdown.
pub fn markdown(html: &str) -> String {
    let html = html.replace("<!--StartFragment-->", "").replace("<!--EndFragment-->", "");
    let all = blocks(&markup::parse(&html, false).unwrap_or_default(), 0);
    let mut out = String::new();
    let mut empty = 0;
    for line in all.lines() {
        empty = if line.trim().is_empty() { empty + 1 } else { 0 };
        if empty < 2 {
            out.push_str(if empty == 1 { "" } else { line });
            out.push('\n');
        }
    }
    crlf(out.trim_matches('\n').trim_end())
}

/// PowerToys' cleaning of text nodes: runs of space become one and line breaks disappear.
fn squeeze(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    for c in s.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(char::is_ascii_whitespace) {
            run.push(c);
            continue;
        }
        if run.len() > 1 {
            out.push(' ');
        } else if !matches!(run.as_str(), "\r" | "\n") {
            out.push_str(&run);
        }
        run.clear();
        out.extend(c);
    }
    out
}

/// Wraps in `mark`, leaving the space around the content outside.
fn around(content: &str, open: &str, close: &str) -> String {
    let inner = content.trim();
    if inner.is_empty() {
        return content.to_string();
    }
    let start = &content[..content.len() - content.trim_start().len()];
    let end = &content[content.trim_end().len()..];
    format!("{start}{open}{inner}{close}{end}")
}

/// Text of the nodes without any formatting, for code.
fn raw(nodes: &[Node]) -> String {
    nodes.iter().map(|n| match n {
        Node::Text(t) | Node::Cdata(t) => squeeze(t),
        Node::Element { name, .. } if name == "br" => "\n".into(),
        Node::Element { children, .. } => raw(children),
    }).collect()
}

fn rows<'a>(nodes: &'a [Node], out: &mut Vec<&'a [Node]>) {
    for n in nodes {
        if let Node::Element { name, children, .. } = n {
            if name == "tr" { out.push(children) } else { rows(children, out) }
        }
    }
}

fn blocks(nodes: &[Node], depth: usize) -> String {
    let mut out = String::new();
    for node in nodes {
        let (name, attrs, children) = match node {
            Node::Text(t) | Node::Cdata(t) => {
                let t = squeeze(t);
                // Space between blocks is layout, not text.
                if !(t.trim().is_empty() && (out.is_empty() || out.ends_with('\n'))) {
                    out.push_str(&t);
                }
                continue;
            }
            Node::Element { name, attrs, children, .. } => (name.as_str(), attrs, children),
        };
        if matches!(name, "script" | "sup" | "o:p" | "style" | "head" | "template" | "meta" | "link" | "title") {
            continue;
        }
        let attr = |k: &str| attrs.iter().find(|a| a.0 == k).map_or("", |a| a.1.as_str());
        let inner = || blocks(children, depth);
        let piece = match name {
            "p" | "div" | "section" | "article" | "header" | "footer" | "figure" => format!("\n{}\n\n", inner().trim()),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => format!("\n{} {}\n\n", "#".repeat(name[1..].parse().unwrap()), inner().trim()),
            "strong" | "b" => around(&inner(), "**", "**"),
            "em" | "i" => around(&inner(), "*", "*"),
            "del" | "s" | "strike" => around(&inner(), "~~", "~~"),
            "code" => around(&raw(children), "`", "`"),
            "br" => "  \n".into(),
            "hr" => "\n* * *\n".into(),
            "a" => {
                let (content, href, title) = (inner(), attr("href"), attr("title"));
                let title = if title.is_empty() { String::new() } else { format!(" \"{title}\"") };
                if href.is_empty() || content.trim().is_empty() { content } else { around(&content, "[", &format!("]({href}{title})")) }
            }
            "img" => format!("![{}]({})", attr("alt"), attr("src")),
            "pre" => format!("\n{}\n", raw(children).trim_matches('\n').lines().map(|l| format!("    {l}\n")).collect::<String>()),
            "blockquote" => format!("\n{}\n\n", inner().trim().lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n")),
            "ul" | "ol" => {
                let mut list = String::new();
                let items = children.iter().filter_map(|c| match c {
                    Node::Element { name, children, .. } => Some((name == "li", children)),
                    _ => None,
                });
                let mut number = 0;
                for (item, children) in items {
                    let content = blocks(children, depth + 1);
                    let content = content.trim_matches(['\n', ' ']);
                    if !item {
                        list.push_str(content);
                        list.push('\n');
                        continue;
                    }
                    number += 1;
                    let mark = if name == "ol" { format!("{number}. ") } else { "- ".into() };
                    let content = content.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
                    list.push_str(&format!("{}{mark}{content}\n", "    ".repeat(depth)));
                }
                if depth == 0 { format!("\n{list}\n") } else { format!("\n{list}") }
            }
            "table" => {
                let mut all = vec![];
                rows(children, &mut all);
                let mut table = String::from("\n");
                for (i, row) in all.iter().enumerate() {
                    let cells: Vec<String> = row.iter().filter_map(|c| match c {
                        Node::Element { name, children, .. } if name == "td" || name == "th" => Some(blocks(children, 0).trim().replace("  \n", " ").replace('\n', " ")),
                        _ => None,
                    }).collect();
                    table.push_str(&format!("| {} |\n", cells.join(" | ")));
                    if i == 0 {
                        table.push_str(&format!("|{}\n", " --- |".repeat(cells.len())));
                    }
                }
                table + "\n"
            }
            _ => inner(),
        };
        // An indented line must stay so, but not the space left before a block.
        if piece.starts_with('\n') {
            out.truncate(out.trim_end_matches(' ').len());
        }
        out.push_str(&piece);
    }
    out
}

fn split_lines(text: &str) -> Vec<&str> {
    text.split(['\r', '\n']).filter(|l| !l.is_empty()).collect()
}

/// Newtonsoft's indented form, which is also serde's but for the line endings.
fn pretty(v: &Value) -> String {
    crlf(&format!("{v:#}"))
}

/// JSON stays as it is; XML, INI and CSV are converted; anything else becomes a list of its lines.
pub fn to_json(text: &str) -> String {
    if serde_json::from_str::<Value>(text).is_ok() {
        return text.to_string();
    }
    let v = xml(text).or_else(|| ini(text)).or_else(|| csv(text)).unwrap_or_else(|| json!(split_lines(text)));
    pretty(&v)
}

/// Adds under `key`, making a list of repeated keys.
fn add(map: &mut Map<String, Value>, lists: &mut Vec<String>, key: &str, v: Value) {
    match map.get_mut(key) {
        None => _ = map.insert(key.into(), v),
        Some(old) => {
            if !lists.iter().any(|k| k == key) {
                lists.push(key.into());
                *old = Value::Array(vec![old.take()]);
            }
            old.as_array_mut().unwrap().push(v);
        }
    }
}

/// `JsonConvert.SerializeXmlNode`, without comments.
fn xml(text: &str) -> Option<Value> {
    fn element(attrs: &[(String, String)], children: &[Node], empty: bool) -> Value {
        match children {
            [] if attrs.is_empty() => return if empty { Value::Null } else { json!("") },
            [Node::Text(t)] if attrs.is_empty() => return json!(t),
            _ => {}
        }
        let mut map = Map::new();
        for (k, v) in attrs {
            map.insert(format!("@{k}"), json!(v));
        }
        group(&mut map, children);
        Value::Object(map)
    }
    fn group(map: &mut Map<String, Value>, nodes: &[Node]) {
        let mut lists = vec![];
        for n in nodes {
            match n {
                Node::Text(t) => add(map, &mut lists, "#text", json!(t)),
                Node::Cdata(t) => add(map, &mut lists, "#cdata-section", json!(t)),
                Node::Element { name, attrs, children, empty } => add(map, &mut lists, name, element(attrs, children, *empty)),
            }
        }
    }
    if !text.trim_start().starts_with('<') {
        return None;
    }
    let mut map = Map::new();
    group(&mut map, &markup::parse(text, true)?);
    Some(Value::Object(map))
}

fn ini(text: &str) -> Option<Value> {
    let section = |l: &str| l.strip_prefix('[').and_then(|r| r.rfind(']').filter(|&e| e > 0).map(|e| r[..e].trim().to_string()));
    let pair = |l: &str| l.split_once('=').filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k.trim().to_string(), v.trim_start().to_string()));
    let lines: Vec<&str> = split_lines(text).into_iter().filter(|l| !l.starts_with(';')).collect();
    if lines.len() < 2 || section(lines[0]).is_none() || (section(lines[1]).is_none() && pair(lines[1]).is_none()) {
        return None;
    }
    let mut ini = Map::new();
    let mut last = String::new();
    for line in lines {
        if let Some(name) = section(line) {
            if name.is_empty() || ini.insert(name.clone(), json!({})).is_some() {
                return None;
            }
            last = name;
        } else {
            let (key, value) = pair(line).filter(|p| !p.0.is_empty())?;
            if ini.get_mut(&last)?.as_object_mut()?.insert(key, json!(value)).is_some() {
                return None;
            }
        }
    }
    Some(Value::Object(ini))
}

fn csv_line(line: &str, delimiter: char) -> Option<Vec<String>> {
    let (mut values, mut value, mut quoted) = (vec![], String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            value.push(c);
            if quoted && chars.peek() == Some(&'"') {
                value.extend(chars.next());
            } else {
                quoted = !quoted;
            }
        } else if c == delimiter && !quoted {
            values.push(std::mem::take(&mut value));
        } else {
            value.push(c);
        }
    }
    values.push(value);
    (!quoted).then_some(values)
}

/// Removes the quotes around a value and undoubles those inside, as PowerToys' three expressions do.
fn unquote(value: &str) -> String {
    if value == "\"\"" {
        return String::new();
    }
    let cut = |s: &str, start: bool, end: bool| s.get(start as usize..s.len() - end as usize).unwrap_or("").to_string();
    // A lone quote at either side, then one before (or after) a pair of quotes.
    let lone_start = value.strip_prefix('"').is_some_and(|r| !r.starts_with('"'));
    let lone_end = value.strip_suffix('"').is_some_and(|r| !r.ends_with('"'));
    let s = cut(value, lone_start, lone_end);
    cut(&s, s.starts_with("\"\"\""), s.ends_with("\"\"\"")).replace("\"\"", "\"")
}

fn csv(text: &str) -> Option<Value> {
    let lines = split_lines(text);
    let separator = |l: &str| {
        let mut c = l.get(..4).filter(|h| h.eq_ignore_ascii_case("sep=")).map(|_| l[4..].chars())?;
        c.next().filter(|_| c.next().is_none())
    };
    let count = |l: &str, d: char| csv_line(l, d).map(|v| v.len() - 1);
    let (mut delimiter, mut n) = ('\0', 0);
    if lines.len() > 1 && let Some(d) = separator(lines[0]) {
        delimiter = Some(d).filter(|d| !d.is_whitespace())?;
        n = count(lines[1], d)?;
    }
    if !lines.is_empty() && n == 0 {
        for d in [',', ';', '\t'] {
            let first = count(lines[0], d)?;
            let second = if lines.len() > 1 { count(lines[1], d)? } else { 0 };
            if first > n && (second == 0 || second == first) {
                (delimiter, n) = (d, first);
            }
        }
    }
    if n == 0 {
        return None;
    }
    let mut rows = vec![];
    for line in lines.into_iter().filter(|l| separator(l).is_none()) {
        let values = csv_line(line, delimiter).filter(|v| v.len() - 1 == n)?;
        rows.push(json!(values.iter().map(|v| unquote(v)).collect::<Vec<_>>()));
    }
    Some(Value::Array(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HtmlToTextHelperTests`.
    #[test]
    fn html_to_plain_text() {
        for (html, expected) in [
            ("", ""),
            (" \r\n\t ", ""),
            ("<p>Offline text file</p>", "Offline text file"),
            ("<p>first</p><p>second</p>", "first\nsecond"),
            ("<div>first<br>second<br><br>fourth</div>", "first\nsecond\n\nfourth"),
            ("<H1>Heading</H1><P>Paragraph</P>", "Heading\nParagraph"),
            ("<p><b>hel</b><i>lo</i> <a href=\"https://example.test\">world</a></p>", "hello world"),
            ("<div>\n  one\t <b> two </b>\n three \n</div>", "one two three"),
            ("<ul><li>one</li><li>two<ul><li>nested</li></ul></li></ul>", "one\ntwo\nnested"),
            ("<table><tr><th>One</th><th>Two</th></tr><tr><td>A</td><td>B</td></tr></table>", "One\tTwo\nA\tB"),
            ("<p>&lt;tag&gt; &amp; &quot;quote&quot; &#39; &#x1F680; &nbsp;</p>", "<tag> & \"quote\" ' \u{1f680} \u{a0}"),
            ("<p>&amp;lt; is decoded once</p>", "&lt; is decoded once"),
            ("<p>a\u{2009}b\u{202f}c\u{3000}d\u{200b}e</p>", "a\u{2009}b\u{202f}c\u{3000}d\u{200b}e"),
            ("<html><head><title>hidden</title></head><body>visible<script>bad()</script><style>bad{}</style><!-- hidden --><template>hidden</template></body></html>", "visible"),
            ("<div hidden>hidden</div><p>visible</p>", "visible"),
            ("<div>one<br>two<b>three", "one\ntwothree"),
            ("<pre>  first\n\tsecond  \n</pre>", "  first\n\tsecond  \n"),
            ("<pre><table><tr><td>a\t\t</td></tr></table></pre>", "a\t\t"),
        ] {
            assert_eq!(html_to_text(html), crlf(expected), "{html}");
        }
        let deep = format!("{}content{}", "<span>".repeat(2000), "</span>".repeat(2000));
        assert_eq!(html_to_text(&deep), "content");
        assert_eq!(markdown(&deep), "content");
    }

    #[test]
    fn fragment_of_the_clipboard_format() {
        let body = "<html><body>\r\n<!--StartFragment--><p>caf\u{e9}</p><!--EndFragment-->\r\n</body></html>";
        let head = |a: usize, b: usize| format!("Version:0.9\r\nStartHTML:0000000000\r\nStartFragment:{a:010}\r\nEndFragment:{b:010}\r\n");
        let base = head(0, 0).len();
        let (a, b) = (base + body.find("<p>").unwrap(), base + body.find("<!--End").unwrap());
        assert_eq!(fragment(format!("{}{body}\0", head(a, b)).as_bytes()), "<p>caf\u{e9}</p>");
        assert_eq!(fragment(b"<b>x</b>"), "<b>x</b>");
    }

    #[test]
    fn markdown_from_html() {
        for (html, expected) in [
            ("<p>Hello <strong>world</strong></p>", "Hello **world**"),
            ("<html><body><!--StartFragment--><h2 style=\"x\">Title</h2>\n<p>A <a href=\"http://a.test\">link</a><sup>1</sup> and <em> it </em></p><script>bad()</script><!--EndFragment--></body></html>", "## Title\n\nA [link](http://a.test) and  *it*"),
            ("<ul>\n <li>one</li>\n <li>two<ol><li>in</li></ol></li>\n</ul>", "- one\n- two\n    1. in"),
            ("<table>\n<tbody><tr><th>a</th><th>b</th></tr>\n<tr><td>1</td><td>2</td></tr></tbody></table>", "| a | b |\n| --- | --- |\n| 1 | 2 |"),
            ("<blockquote><p>q</p></blockquote><hr><p>a<br>b <code>x_y</code></p>", "> q\n\n* * *\n\na  \nb `x_y`"),
            ("<img src=\"a.png\" alt=\"pic\">", "![pic](a.png)"),
            ("plain  text", "plain text"),
        ] {
            assert_eq!(markdown(html), crlf(expected), "{html}");
        }
    }

    /// `HeadlessTransformServiceTests`.
    #[test]
    fn json_from_text() {
        let check = |input: &str, expected: Value| assert_eq!(serde_json::from_str::<Value>(&to_json(input)).unwrap(), expected, "{input}");
        check("name,age\r\nAda,37", json!([["name", "age"], ["Ada", "37"]]));
        check("name,age\nAda,37", json!([["name", "age"], ["Ada", "37"]]));
        check("a,b\n\"x,y\",\"say \"\"hi\"\"\"", json!([["a", "b"], ["x,y", "say \"hi\""]]));
        check("sep=|\nname|age\nAda|37", json!([["name", "age"], ["Ada", "37"]]));
        check("a;b\n\"\";\"\"\"q\"\"\"", json!([["a", "b"], ["", "\"q\""]]));
        check("<note><title>Hello</title></note>", json!({"note": {"title": "Hello"}}));
        check("<?xml version=\"1.0\"?>\n<a x=\"1\"><b>2</b><b/><c></c><![CDATA[<]]></a>", json!({"?xml": {"@version": "1.0"}, "a": {"@x": "1", "b": ["2", null], "c": "", "#cdata-section": "<"}}));
        check("[section]\nname=value", json!({"section": {"name": "value"}}));
        check("; c\n[a]\n[b]\nk = v = w", json!({"a": {}, "b": {"k": "v = w"}}));
        check("just\n\nsome lines", json!(["just", "some lines"]));
        for bad in ["<a><b></a></b>", "<a/><b/>", "<a>&nope</a>", "<a x=1/>"] {
            check(bad, json!([bad]));
        }
        assert_eq!(to_json("{\"name\":\"Ada\"}"), "{\"name\":\"Ada\"}");
        assert_eq!(to_json("a,b"), "[\r\n  [\r\n    \"a\",\r\n    \"b\"\r\n  ]\r\n]");
        let dense = ",".repeat(100_000);
        assert!(to_json(&dense).len() > 100_000);
        let long = "word ".repeat(100_000);
        check(&long, json!([long]));
    }
}
