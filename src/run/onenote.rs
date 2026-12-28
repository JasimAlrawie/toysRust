//! The OneNote plugin: pages found by OneNote itself.
use super::{Action, Item};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Page {
    pub id: String,
    pub name: String,
    pub notebook: String,
    pub section: String,
}

fn unescape(text: &str) -> String {
    let mut parts = text.split('&');
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        let known = part.split_once(';').and_then(|(entity, rest)| {
            let c = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = entity.strip_prefix('#')?;
                    let code = number.strip_prefix('x').map_or_else(|| number.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
                    char::from_u32(code)?
                }
            };
            Some((c, rest))
        });
        match known {
            Some((c, rest)) => {
                out.push(c);
                out += rest;
            }
            None => out = out + "&" + part,
        }
    }
    out
}

/// The value of `name="…"` in a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(unescape(&tag[start..start + tag[start..].find('"')?]))
}

/// The pages of the XML that `FindPages` answers.
pub fn pages(xml: &str) -> Vec<Page> {
    let (mut notebook, mut section) = (String::new(), String::new());
    let mut out = vec![];
    for tag in xml.split('<').filter_map(|t| t.split_once('>')).map(|t| t.0) {
        let element = tag.split(char::is_whitespace).next().unwrap_or("");
        match element.strip_prefix("one:").unwrap_or(element) {
            "Notebook" => notebook = attribute(tag, "name").unwrap_or_default(),
            "Section" => section = attribute(tag, "name").unwrap_or_default(),
            "Page" if attribute(tag, "isInRecycleBin").as_deref() != Some("true") => {
                if let (Some(id), Some(name)) = (attribute(tag, "ID"), attribute(tag, "name")) {
                    out.push(Page { id, name, notebook: notebook.clone(), section: section.clone() });
                }
            }
            _ => {}
        }
    }
    out
}

pub fn items(found: Vec<Page>) -> Vec<Item> {
    found.into_iter().map(|p| Item::new(p.name, format!("{}\\{}", p.notebook, p.section), "oneNote", 0, Action::OneNote(p.id))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_pages_found() {
        let xml = r#"<?xml version="1.0"?><one:Notebooks xmlns:one="x"><one:Notebook name="Work &amp; play"><one:SectionGroup name="g"><one:Section name="S"><one:Page ID="{1}{B0}" name="A &#x263a; &q" /><one:Page ID="2" name="gone" isInRecycleBin="true" /></one:Section></one:SectionGroup></one:Notebook></one:Notebooks>"#;
        let found = pages(xml);
        assert_eq!(found, [Page { id: "{1}{B0}".into(), name: "A \u{263a} &q".into(), notebook: "Work & play".into(), section: "S".into() }]);
        assert_eq!(items(found)[0].sub, "Work & play\\S");
    }
}
