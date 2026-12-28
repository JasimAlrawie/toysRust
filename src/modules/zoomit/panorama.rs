//! ZoomIt's scrolling screenshot: pictures of a region are taken while the user scrolls it, and each one adds the
//! rows that came into view. Only vertical scrolling downwards is followed; what stays put at the top and at the
//! bottom (title bars, status bars) is kept once.

/// Columns each row is summarized in.
const PARTS: usize = 16;
/// Largest picture, in pixels: 256 MB.
const MOST: usize = 64 << 20;
/// Rows two pictures must share to be joined.
const OVERLAP: usize = 24;

/// The average brightness of each part of each row.
fn features(pixels: &[u32], width: usize) -> Vec<[i32; PARTS]> {
    pixels
        .chunks_exact(width)
        .map(|row| {
            std::array::from_fn(|i| {
                let part = &row[i * width / PARTS..((i + 1) * width / PARTS).max(i * width / PARTS + 1).min(width)];
                let sum: u32 = part.iter().map(|p| (p >> 16 & 0xFF) + 2 * (p >> 8 & 0xFF) + (p & 0xFF)).sum();
                (sum / part.len().max(1) as u32) as i32
            })
        })
        .collect()
}

fn difference(a: &[i32; PARTS], b: &[i32; PARTS]) -> u64 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum()
}

/// How many rows the content went up from `before` to `now`, the first `top` and the last `bottom` rows being
/// fixed. None if they do not look like the same content moved.
pub fn moved(before: &[[i32; PARTS]], now: &[[i32; PARTS]], top: usize, bottom: usize) -> Option<usize> {
    let end = now.len().checked_sub(bottom)?;
    let body = end.checked_sub(top)?;
    let (mut best, mut cost) = (None, u64::MAX);
    for by in 1..body.saturating_sub(OVERLAP.min(body / 2)) {
        let rows = body - by;
        let mut sum = 0;
        for y in 0..rows {
            sum += difference(&before[top + by + y], &now[top + y]);
            // Already worse than the best one.
            if sum / rows as u64 > cost {
                break;
            }
        }
        // Per row, in thousandths so close ones can be told apart.
        let mean = sum * 1000 / rows as u64;
        if mean < cost.saturating_mul(1000) {
            (best, cost) = (Some(by), mean.div_ceil(1000));
        }
    }
    // Twelve levels of difference on average per part is not the same content.
    best.filter(|_| cost <= 12 * PARTS as u64)
}

pub struct Stitcher {
    width: usize,
    /// The rows collected, without the fixed rows at the bottom once they are known.
    pixels: Vec<u32>,
    last: Vec<u32>,
    last_features: Vec<[i32; PARTS]>,
    /// Fixed rows at the top and at the bottom, known after the first movement.
    fixed: Option<(usize, usize)>,
}

impl Stitcher {
    pub fn new(first: &[u32], width: usize) -> Self {
        Self { width, pixels: first.to_vec(), last: first.to_vec(), last_features: features(first, width), fixed: None }
    }

    /// Takes a picture of the same region. True once no more fits.
    pub fn add(&mut self, frame: &[u32]) -> bool {
        let width = self.width;
        if self.pixels.len() >= MOST {
            return true;
        }
        if frame.len() != self.last.len() || frame == self.last {
            return false;
        }
        let rows = frame.len() / width;
        let now = features(frame, width);
        let same = |y: usize| frame[y * width..][..width] == self.last[y * width..][..width];
        let (top, bottom) = self.fixed.unwrap_or_else(|| {
            ((0..rows / 3).take_while(|&y| same(y)).count(), (0..rows / 3).take_while(|&y| same(rows - 1 - y)).count())
        });
        // Nothing fits after scrolling back or too far: wait until it does.
        let Some(by) = moved(&self.last_features, &now, top, bottom) else { return false };
        if self.fixed.is_none() {
            self.fixed = Some((top, bottom));
            self.pixels.truncate(self.pixels.len() - bottom * width);
        }
        self.pixels.extend_from_slice(&frame[(rows - bottom - by) * width..(rows - bottom) * width]);
        self.last.copy_from_slice(frame);
        self.last_features = now;
        false
    }

    /// The whole picture: rows from the top, and its height.
    pub fn finish(mut self) -> (Vec<u32>, usize) {
        let bottom = self.fixed.map_or(0, |f| f.1);
        self.pixels.extend_from_slice(&self.last[self.last.len() - bottom * self.width..]);
        let height = self.pixels.len() / self.width;
        (self.pixels, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 64;
    /// A page where every row is different, seen from `at`, between a fixed header and footer.
    fn view(at: usize, header: usize, footer: usize) -> Vec<u32> {
        let mixed = |v: usize| (v as u32).wrapping_mul(2_654_435_761) >> 8;
        (0..100)
            .flat_map(|y| {
                let row = if y < header { 9000 + y } else if y >= 100 - footer { 9500 + y } else { at + y };
                (0..W).map(move |x| 0xFF00_0000 | mixed(row * 16 + x * PARTS / W))
            })
            .collect()
    }

    fn page(rows: impl Iterator<Item = usize>) -> Vec<u32> {
        rows.flat_map(|row| view(row, 0, 0)[..W].to_vec()).collect()
    }

    #[test]
    fn joins_what_scrolls_into_view() {
        let mut s = Stitcher::new(&view(0, 0, 0), W);
        for at in [0, 30, 30, 55, 20, 90] {
            s.add(&view(at, 0, 0));
        }
        let (pixels, height) = s.finish();
        // Back to 20 adds nothing, and 90 goes on from 55.
        assert_eq!(height, 190);
        assert!(pixels == page(0..190));
    }

    #[test]
    fn keeps_header_and_footer_once() {
        let mut s = Stitcher::new(&view(0, 10, 5), W);
        for at in [7, 50] {
            s.add(&view(at, 10, 5));
        }
        let (pixels, height) = s.finish();
        assert_eq!(height, 150);
        assert!(pixels == page((9000..9010).chain(10..145).chain(9595..9600)));
    }

    #[test]
    fn another_content_is_not_joined() {
        let mut s = Stitcher::new(&view(0, 0, 0), W);
        s.add(&view(5000, 0, 0));
        assert_eq!(s.finish().1, 100);
    }
}
