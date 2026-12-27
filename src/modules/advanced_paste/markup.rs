//! A small HTML and XML reader: tolerant for HTML, strict for XML.

#[derive(Debug, PartialEq)]
pub enum Node {
    Element { name: String, attrs: Vec<(String, String)>, children: Vec<Node>, empty: bool },
    Text(String),
    Cdata(String),
}

/// Deeper elements are kept as siblings, so that walking the tree cannot overflow the stack.
const DEPTH: usize = 256;
const VOID: [&str; 14] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
/// Names of U+00A0 to U+00FF.
const LATIN1: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";
const NAMED: [(&str, char); 17] = [("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("trade", '™'), ("hellip", '…'), ("mdash", '—'), ("ndash", '–'), ("lsquo", '‘'), ("rsquo", '’'), ("ldquo", '“'), ("rdquo", '”'), ("euro", '€'), ("bull", '•'), ("larr", '←'), ("rarr", '→')];

/// Replaces character references. Strict (XML) knows only five names and accepts no stray `&`.
fn decode(s: &str, strict: bool) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let found = rest.find(';').filter(|&e| e <= 10).and_then(|end| {
            let name = &rest[..end];
            let c = match name.strip_prefix('#') {
                Some(n) => n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32),
                None => NAMED.iter().take(if strict { 5 } else { NAMED.len() }).find(|n| n.0 == name).map(|n| n.1)
                    .or_else(|| (!strict).then(|| LATIN1.split(' ').position(|n| n == name)).flatten().and_then(|i| char::from_u32(0xA0 + i as u32))),
            };
            c.map(|c| (c, end))
        });
        match found {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None if strict => return None,
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    Some(out)
}

struct Open {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
}

/// Closes the elements from position `keep` on.
fn close(stack: &mut Vec<Open>, keep: usize) {
    while stack.len() > keep {
        let o = stack.pop().unwrap();
        let node = Node::Element { name: o.name, attrs: o.attrs, children: o.children, empty: false };
        stack.last_mut().unwrap().children.push(node);
    }
}

/// HTML elements that end when another of their kind starts, unless one of the containers is between them.
fn implied(name: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match name {
        "li" => (&["li"], &["ul", "ol"]),
        "p" => (&["p"], &["div", "td", "th", "li", "blockquote", "body"]),
        "tr" => (&["tr"], &["table"]),
        "td" | "th" => (&["td", "th"], &["tr", "table"]),
        _ => return None,
    })
}

/// The attributes of a start tag and whether it closes itself. `rest` is left after the `>`.
fn attributes(rest: &mut &str, strict: bool) -> Option<(Vec<(String, String)>, bool)> {
    let mut attrs: Vec<(String, String)> = vec![];
    loop {
        *rest = rest.trim_start();
        if let Some(r) = rest.strip_prefix('>') {
            *rest = r;
            return Some((attrs, false));
        }
        if let Some(r) = rest.strip_prefix("/>").or_else(|| rest.strip_prefix("?>")) {
            *rest = r;
            return Some((attrs, true));
        }
        if rest.is_empty() {
            return (!strict).then_some((attrs, false));
        }
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/')).unwrap_or(rest.len());
        if end == 0 {
            if strict {
                return None;
            }
            *rest = &rest[1..];
            continue;
        }
        let name = if strict { rest[..end].to_string() } else { rest[..end].to_ascii_lowercase() };
        *rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start();
            if let Some(q) = r.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                let end = r[1..].find(q);
                if strict && end.is_none() {
                    return None;
                }
                let end = end.unwrap_or(r.len() - 1);
                value = &r[1..1 + end];
                *rest = r.get(end + 2..).unwrap_or("");
            } else {
                if strict {
                    return None;
                }
                let end = r.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(r.len());
                value = &r[..end];
                *rest = &r[end..];
            }
        } else if strict {
            return None;
        }
        if strict && (value.contains('<') || attrs.iter().any(|a| a.0 == name)) {
            return None;
        }
        attrs.push((name, decode(value, strict)?));
    }
}

/// None only for XML that is not well formed.
pub fn parse(source: &str, strict: bool) -> Option<Vec<Node>> {
    let mut stack = vec![Open { name: String::new(), attrs: vec![], children: vec![] }];
    let mut rest = source;
    let text = |stack: &mut Vec<Open>, s: &str| -> Option<()> {
        if strict && s.trim().is_empty() {
            return Some(());
        }
        if strict && stack.len() == 1 {
            return None;
        }
        if !s.is_empty() {
            let s = decode(s, strict)?;
            let children = &mut stack.last_mut().unwrap().children;
            match children.last_mut() {
                Some(Node::Text(t)) => t.push_str(&s),
                _ => children.push(Node::Text(s)),
            }
        }
        Some(())
    };
    while let Some(at) = rest.find('<') {
        text(&mut stack, &rest[..at])?;
        rest = &rest[at..];
        if let Some(r) = rest.strip_prefix("<!--") {
            let end = r.find("-->");
            if strict && end.is_none() {
                return None;
            }
            rest = end.map_or("", |e| &r[e + 3..]);
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>")?;
            stack.last_mut().unwrap().children.push(Node::Cdata(r[..end].into()));
            rest = &r[end + 3..];
        } else if rest.starts_with("<!") || (rest.starts_with("<?") && !rest.starts_with("<?xml ")) {
            rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
        } else if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>');
            if strict && end.is_none() {
                return None;
            }
            let (name, after) = end.map_or((r, ""), |e| (&r[..e], &r[e + 1..]));
            let name = if strict { name.trim_end().to_string() } else { name.trim().to_ascii_lowercase() };
            match stack.iter().rposition(|o| o.name == name).filter(|&i| i > 0) {
                Some(i) if !strict || i == stack.len() - 1 => close(&mut stack, i),
                _ if strict => return None,
                _ => {}
            }
            rest = after;
        } else {
            let end = rest[1..].find(|c: char| c.is_whitespace() || matches!(c, '/' | '>')).map_or(rest.len(), |e| e + 1);
            let name = &rest[1..end];
            let declaration = name == "?xml";
            if !declaration && !name.starts_with(|c: char| c.is_alphabetic() || c == '_') {
                if strict {
                    return None;
                }
                text(&mut stack, "&lt;")?;
                rest = &rest[1..];
                continue;
            }
            let name = if strict { name.to_string() } else { name.to_ascii_lowercase() };
            rest = &rest[end..];
            let (attrs, closed) = attributes(&mut rest, strict)?;
            // A document has a single root.
            if strict && !declaration && stack.len() == 1 && stack[0].children.iter().any(|n| matches!(n, Node::Element { name, .. } if name != "?xml")) {
                return None;
            }
            if !strict
                && let Some((same, containers)) = implied(&name)
                && let Some(i) = stack.iter().rposition(|o| same.contains(&o.name.as_str()) || containers.contains(&o.name.as_str())).filter(|&i| same.contains(&stack[i].name.as_str()))
            {
                close(&mut stack, i);
            }
            if closed || (!strict && VOID.contains(&name.as_str())) || stack.len() > DEPTH {
                stack.last_mut().unwrap().children.push(Node::Element { name, attrs, children: vec![], empty: true });
            } else if !strict && matches!(name.as_str(), "script" | "style") {
                // Their content is not markup.
                let close = format!("</{name}");
                let end = rest.to_ascii_lowercase().find(&close).unwrap_or(rest.len());
                let children = vec![Node::Text(rest[..end].into())];
                stack.last_mut().unwrap().children.push(Node::Element { name, attrs, children, empty: false });
                rest = rest[end..].find('>').map_or("", |e| &rest[end + e + 1..]);
            } else {
                stack.push(Open { name, attrs, children: vec![] });
            }
        }
    }
    text(&mut stack, rest)?;
    if strict && (stack.len() != 1 || !stack[0].children.iter().any(|n| matches!(n, Node::Element { name, .. } if name != "?xml"))) {
        return None;
    }
    close(&mut stack, 1);
    Some(stack.pop().unwrap().children)
}
