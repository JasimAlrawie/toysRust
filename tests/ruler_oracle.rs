//! Compares Screen Ruler with PowerToys' own code, recorded by `oracle/ruler/build.sh`.
use serde_json::{Value, json};
use toysrust::{measure::*, zones::Rect};

/// The same pictures as `oracle/ruler/main.cpp`.
struct Random(u32);
impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    fn within(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo + 1) as u32) as i32
    }
    fn picture(&mut self, w: i32, h: i32, noise: i32) -> Vec<u32> {
        let mut px = vec![self.next(); (w * h) as usize];
        for _ in 0..self.within(0, 6) {
            let color = self.next();
            let (l, t) = (self.within(0, w - 1), self.within(0, h - 1));
            let (r, b) = (self.within(l, w - 1), self.within(t, h - 1));
            for y in t..=b {
                px[(y * w + l) as usize..=(y * w + r) as usize].fill(color);
            }
        }
        for p in &mut px {
            *p = u32::from_le_bytes(p.to_le_bytes().map(|c| (c as i32 + self.within(-noise, noise)).clamp(0, 255) as u8));
        }
        px
    }
}

#[test]
fn matches_powertoys() {
    let (mut pictures, mut texts) = (0, 0);
    for line in include_str!("data/ruler.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let int = |k: &str| v[k].as_i64().unwrap() as i32;
        if v.get("seed").is_some() {
            let mut rng = Random((int("seed") as u32).wrapping_mul(2654435761));
            let (w, h) = (rng.within(3, 60), rng.within(3, 60));
            let noise = if rng.within(0, 1) != 0 { rng.within(0, 40) } else { 0 };
            let px = rng.picture(w, h, noise);
            let at = (rng.within(-2, w + 1), rng.within(-2, h + 1));
            let value = if rng.within(0, 3) != 0 { rng.within(0, 90) } else { rng.within(0, 255) } as u8;
            for per_channel in [false, true] {
                let r = edges((w, h), at, Tolerance { value, per_channel }, |x, y| px[(y * w + x) as usize]);
                assert_eq!(json!([r.left, r.top, r.right, r.bottom]), v["edges"][per_channel as usize], "{line} per channel: {per_channel}");
            }
            pictures += 1;
        } else {
            let rect = Rect::new(0, 0, v["size"][0].as_i64().unwrap() as i32, v["size"][1].as_i64().unwrap() as i32);
            let density = Density { mm: (int("mm") > 0).then(|| int("mm") as f32 / int("pixels") as f32), dpi: int("dpi") as f32 };
            let unit = Unit::from_index(int("unit"));
            let all: Vec<_> = [Tool::Horizontal, Tool::Vertical, Tool::Cross].iter().flat_map(|t| [t.label(&rect, density, unit), format!("\n{}", t.plain(&rect, density, unit))]).collect();
            assert_eq!(json!(all), v["texts"], "{line}");
            texts += 1;
        }
    }
    assert!(pictures == 1500 && texts == 1200, "recording is incomplete");
}
