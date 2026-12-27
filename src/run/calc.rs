//! The Calculator plugin's arithmetic.

#[derive(Clone, Copy)]
pub enum Angle {
    Radians,
    Degrees,
    Gradians,
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
    angle: Angle,
    depth: u32,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.s.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }
    fn peek(&mut self) -> u8 {
        self.space();
        self.s.get(self.at).copied().unwrap_or(0)
    }
    fn eat(&mut self, c: u8) -> bool {
        let yes = self.peek() == c;
        self.at += yes as usize;
        yes
    }
    fn word(&mut self) -> &str {
        self.space();
        let from = self.at;
        while self.s.get(self.at).is_some_and(|c| c.is_ascii_alphabetic() || (self.at > from && c.is_ascii_digit())) {
            self.at += 1;
        }
        std::str::from_utf8(&self.s[from..self.at]).unwrap_or("")
    }

    fn expr(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let mut v = self.term()?;
        loop {
            if self.eat(b'+') {
                v += self.term()?;
            } else if self.eat(b'-') {
                v -= self.term()?;
            } else {
                break;
            }
        }
        self.depth -= 1;
        Some(v)
    }

    fn term(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat(b'*') {
                v *= self.unary()?;
            } else if self.eat(b'/') {
                v /= self.unary()?;
            } else if self.eat(b'%') {
                v %= self.unary()?;
            } else if self.s[self.at..].starts_with(b"mod") {
                self.at += 3;
                v %= self.unary()?;
            } else if matches!(self.peek(), b'(') || self.peek().is_ascii_alphabetic() {
                // 2(3+4) and 2pi.
                v *= self.unary()?;
            } else {
                return Some(v);
            }
        }
    }

    fn unary(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 100 {
            return None;
        }
        let v = if self.eat(b'-') {
            -self.unary()?
        } else if self.eat(b'+') {
            self.unary()?
        } else {
            let mut v = self.primary()?;
            while self.eat(b'!') {
                v = factorial(v)?;
            }
            if self.eat(b'^') {
                v = v.powf(self.unary()?);
            }
            v
        };
        self.depth -= 1;
        Some(v)
    }

    fn number(&mut self) -> Option<f64> {
        let rest = &self.s[self.at..];
        let base = match rest {
            [b'0', b'x' | b'X', ..] => 16,
            [b'0', b'b' | b'B', ..] => 2,
            [b'0', b'o' | b'O', ..] => 8,
            _ => 10,
        };
        if base != 10 {
            self.at += 2;
            let from = self.at;
            while self.s.get(self.at).is_some_and(u8::is_ascii_alphanumeric) {
                self.at += 1;
            }
            return u64::from_str_radix(std::str::from_utf8(&self.s[from..self.at]).ok()?, base).ok().map(|v| v as f64);
        }
        let from = self.at;
        let digits = |p: &mut Self| {
            while p.s.get(p.at).is_some_and(u8::is_ascii_digit) {
                p.at += 1;
            }
        };
        digits(self);
        if self.s.get(self.at) == Some(&b'.') {
            self.at += 1;
            digits(self);
        }
        // An exponent, unless the `e` is the constant.
        if matches!(self.s.get(self.at), Some(b'e' | b'E')) {
            let sign = matches!(self.s.get(self.at + 1), Some(b'+' | b'-')) as usize;
            if self.s.get(self.at + 1 + sign).is_some_and(u8::is_ascii_digit) {
                self.at += 1 + sign;
                digits(self);
            }
        }
        std::str::from_utf8(&self.s[from..self.at]).ok()?.parse().ok()
    }

    fn primary(&mut self) -> Option<f64> {
        let c = self.peek();
        if c.is_ascii_digit() || c == b'.' {
            return self.number();
        }
        if self.eat(b'(') {
            let v = self.expr()?;
            // A forgotten closing parenthesis at the end is forgiven.
            return (self.eat(b')') || self.peek() == 0).then_some(v);
        }
        let name = self.word().to_ascii_lowercase();
        let constant = match name.as_str() {
            "pi" => Some(std::f64::consts::PI),
            "e" => Some(std::f64::consts::E),
            _ => None,
        };
        if let Some(v) = constant {
            return Some(v);
        }
        if !self.eat(b'(') {
            return None;
        }
        let mut args = vec![self.expr()?];
        while self.eat(b';') || self.eat(b',') {
            args.push(self.expr()?);
        }
        if !self.eat(b')') && self.peek() != 0 {
            return None;
        }
        let turn = match self.angle {
            Angle::Radians => std::f64::consts::TAU,
            Angle::Degrees => 360.,
            Angle::Gradians => 400.,
        };
        let rad = |v: f64| v * std::f64::consts::TAU / turn;
        let back = |v: f64| v * turn / std::f64::consts::TAU;
        Some(match (name.as_str(), args[..].first().copied()?, args.get(1).copied(), args.len()) {
            ("sin", v, None, _) => rad(v).sin(),
            ("cos", v, None, _) => rad(v).cos(),
            ("tan", v, None, _) => rad(v).tan(),
            ("asin" | "arcsin", v, None, _) => back(v.asin()),
            ("acos" | "arccos", v, None, _) => back(v.acos()),
            ("atan" | "arctan", v, None, _) => back(v.atan()),
            ("sinh", v, None, _) => v.sinh(),
            ("cosh", v, None, _) => v.cosh(),
            ("tanh", v, None, _) => v.tanh(),
            ("sqrt", v, None, _) => v.sqrt(),
            ("cbrt", v, None, _) => v.cbrt(),
            ("abs", v, None, _) => v.abs(),
            ("ceil" | "ceiling", v, None, _) => v.ceil(),
            ("floor", v, None, _) => v.floor(),
            ("round", v, None, _) => v.round(),
            ("trunc", v, None, _) => v.trunc(),
            ("sign", v, None, _) => if v == 0. { 0. } else { v.signum() },
            ("exp", v, None, _) => v.exp(),
            ("ln", v, None, _) => v.ln(),
            ("log" | "log10", v, None, _) => v.log10(),
            ("log2", v, None, _) => v.log2(),
            ("log", v, Some(base), 2) => v.log(base),
            ("pow", v, Some(p), 2) => v.powf(p),
            ("min", v, _, _) => args.iter().copied().fold(v, f64::min),
            ("max", v, _, _) => args.iter().copied().fold(v, f64::max),
            ("avg", ..) => args.iter().sum::<f64>() / args.len() as f64,
            _ => return None,
        })
    }
}

fn factorial(v: f64) -> Option<f64> {
    (v >= 0. && v.fract() == 0. && v <= 170.).then(|| (1..=v as u32).map(f64::from).product())
}

/// The decimal separator is `.`.
pub fn evaluate(input: &str, angle: Angle) -> Option<f64> {
    let input = input.trim().trim_end_matches('=').replace('×', "*").replace('÷', "/").replace('π', "pi");
    let mut p = Parser { s: input.as_bytes(), at: 0, angle, depth: 0 };
    let v = p.expr()?;
    (p.peek() == 0 && v.is_finite()).then_some(v)
}

/// Up to ten decimals; very large or small numbers keep their exponent.
pub fn format(v: f64) -> String {
    if v != 0. && (v.abs() >= 1e15 || v.abs() < 1e-9) {
        return format!("{v:E}");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(s: &str) -> Option<String> {
        evaluate(s, Angle::Radians).map(format)
    }

    #[test]
    fn arithmetic() {
        for (i, o) in [("2+3*4", "14"), ("(2+3)*4", "20"), ("-2^2", "-4"), ("2^3^2", "512"), ("5!", "120"), ("10 mod 3", "1"), ("2pi", "6.2831853072"), ("2(3+4)", "14"), ("0.1+0.2", "0.3"), ("0x1F+1", "32"), ("sqrt(16)", "4"), ("max(1;7;3)", "7"), ("1.5e3*2", "3000"), ("2*e", "5.4365636569"), ("5*(2+1", "15"), ("7=", "7")] {
            assert_eq!(r(i).as_deref(), Some(o), "{i}");
        }
        for bad in ["", "abc", "2+", "1/0", "sqrt(-1)", "note 2", &"(".repeat(5000), &"-".repeat(5000)] {
            assert_eq!(r(bad), None, "{bad}");
        }
        assert_eq!(format(evaluate("sin(90)", Angle::Degrees).unwrap()), "1");
    }
}
