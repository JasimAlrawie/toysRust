//! The `**bold**` of PowerToys' Markdown texts.
use super::{gfx::*, *};

/// The text without its marks, and the bold runs as (start, length) in UTF-16.
fn runs(s: &str) -> (Vec<u16>, Vec<(u32, u32)>) {
    let (mut text, mut bold) = (Vec::new(), Vec::new());
    for (n, part) in s.replace('`', "").split("**").enumerate() {
        let start = text.len() as u32;
        text.extend(part.encode_utf16());
        if n % 2 == 1 {
            bold.push((start, text.len() as u32 - start));
        }
    }
    (text, bold)
}

impl Ui {
    fn lay_markdown(&mut self, s: &str, st: Style, w: f32) -> std::rc::Rc<Layout> {
        let (text, bold) = runs(s);
        self.text.rich(&text, &bold, st.wrap(Wrap::Words), w)
    }
    /// A paragraph from `y` down. Returns its height.
    pub fn markdown(&mut self, s: &str, st: Style, x: f32, y: f32, w: f32, c: Argb) -> f32 {
        let l = self.lay_markdown(s, st, w);
        self.put(&l, x, y, c);
        l.h
    }
    pub fn markdown_height(&mut self, s: &str, st: Style, w: f32) -> f32 {
        self.lay_markdown(s, st, w).h
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn marks_become_runs_in_utf16() {
        let (text, bold) = super::runs("Pulsa **Mayús** y `arrastra` 🪟 **ya**");
        assert_eq!(String::from_utf16(&text).unwrap(), "Pulsa Mayús y arrastra 🪟 ya");
        assert_eq!(bold, [(6, 5), (26, 2)]);
    }
}
