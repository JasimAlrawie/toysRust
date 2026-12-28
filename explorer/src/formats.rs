//! The formats Windows cannot read: QOI, the pictures inside G-code files and STL models.
//! Everything here reads files from anywhere, so no size is believed before it is checked.
use crate::peek::raster::Pixels;
use std::io::{BufRead, Read};

/// More pixels than this is not a picture worth decoding.
const PIXELS: u64 = 1 << 26;
const BLOCK: u64 = 64 << 20;
const TRIANGLES: usize = 5_000_000;

pub fn qoi(data: &[u8]) -> Option<Pixels> {
    let header = data.get(..14)?;
    let number = |i: usize| u32::from_be_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
    let (width, height) = (number(4), number(8));
    if &header[..4] != b"qoif" || width == 0 || height == 0 || !(3..=4).contains(&header[12]) || header[13] > 1 || width as u64 * height as u64 > PIXELS {
        return None;
    }
    let mut rest = data[14..data.len().saturating_sub(8).max(14)].iter().copied();
    let mut index = [[0u8; 4]; 64];
    let mut p = [0u8, 0, 0, 255];
    let mut run = 0;
    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    for _ in 0..width as usize * height as usize {
        if run > 0 {
            run -= 1;
        } else if let Some(b) = rest.next() {
            let mut next = || rest.next().unwrap_or(0);
            match b {
                0xFE => (p[0], p[1], p[2]) = (next(), next(), next()),
                0xFF => p = [next(), next(), next(), next()],
                _ => match b >> 6 {
                    0 => p = index[b as usize],
                    1 => {
                        for (i, shift) in [(0, 4), (1, 2), (2, 0)] {
                            p[i] = p[i].wrapping_add((b >> shift & 3).wrapping_sub(2));
                        }
                    }
                    2 => {
                        let (second, green) = (next(), (b & 63).wrapping_sub(32));
                        p[0] = p[0].wrapping_add(green.wrapping_sub(8).wrapping_add(second >> 4));
                        p[1] = p[1].wrapping_add(green);
                        p[2] = p[2].wrapping_add(green.wrapping_sub(8).wrapping_add(second & 15));
                    }
                    _ => run = b & 63,
                },
            }
            let [r, g, b, a] = p.map(usize::from);
            index[(r * 3 + g * 5 + b * 7 + a * 11) % 64] = p;
        }
        let times = |c: u8| (c as u32 * p[3] as u32 / 255) as u8;
        out.extend([times(p[2]), times(p[1]), times(p[0]), p[3]]);
    }
    Some(Pixels { width, height, data: out })
}

/// A picture stored inside another file, still encoded.
#[derive(Debug, PartialEq)]
pub enum Embedded {
    /// PNG or JPEG, which Windows decodes.
    Image(Vec<u8>),
    Qoi(Vec<u8>),
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut held) = (Vec::with_capacity(text.len() / 4 * 3), 0, 0u32);
    for c in text.bytes().take_while(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        held = held << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

/// The best of the pictures in the comments of a G-code file: PNG before QOI before JPEG, then the
/// largest.
pub fn gcode(mut reader: impl BufRead) -> Option<Embedded> {
    let mut best: Option<((u8, usize), String)> = None;
    let mut open: Option<(u8, String)> = None;
    let mut line = vec![];
    loop {
        line.clear();
        // A file of one endless line is not G-code.
        if (&mut reader).take(BLOCK).read_until(b'\n', &mut line).ok()? == 0 {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end();
        if let Some(rest) = text.strip_prefix("; thumbnail") {
            let mut parts = rest.split(' ');
            match (parts.next().unwrap_or("").to_uppercase().as_str(), parts.next()) {
                (format, Some("begin")) => {
                    let rank = match format { "" => 3, "_QOI" => 2, "_JPG" => 1, _ => 0 };
                    open = Some((rank, String::new()));
                }
                (_, Some("end")) => {
                    if let Some((rank, data)) = open.take()
                        && rank > 0
                        && best.as_ref().is_none_or(|b| (rank, data.len()) > b.0)
                    {
                        best = Some(((rank, data.len()), data));
                    }
                }
                _ => {}
            }
        } else if let Some((_, data)) = &mut open
            && data.len() < BLOCK as usize
        {
            data.push_str(text.get(2..).unwrap_or(""));
        }
    }
    let ((rank, _), data) = best?;
    let data = base64(&data)?;
    Some(if rank == 2 { Embedded::Qoi(data) } else { Embedded::Image(data) })
}

fn take<const N: usize>(reader: &mut impl Read) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    reader.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn block(reader: &mut impl Read, size: u64) -> Option<Vec<u8>> {
    let mut bytes = vec![];
    (reader.take(size).read_to_end(&mut bytes).ok()? as u64 == size).then_some(bytes)
}

/// The same for binary G-code. A damaged block ends the search with what was found before it.
pub fn bgcode(mut reader: impl Read) -> Option<Embedded> {
    let header: [u8; 10] = take(&mut reader)?;
    if &header[..4] != b"GCDE" || header[4..8] != 1u32.to_le_bytes() {
        return None;
    }
    let checksum = u16::from_le_bytes([header[8], header[9]]) == 1;
    let mut best: Option<((u8, usize), Vec<u8>)> = None;
    let mut next = || -> Option<()> {
        let head: [u8; 8] = take(&mut reader)?;
        let kind = u16::from_le_bytes([head[0], head[1]]);
        let compression = u16::from_le_bytes([head[2], head[3]]);
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as u64;
        let stored = if compression == 0 { size } else { u32::from_le_bytes(take(&mut reader)?) as u64 };
        // Type 5 is a thumbnail; the rest only have their 2 bytes of encoding before the data.
        if kind > 5 {
            return None;
        }
        let parameters: [u8; 2] = take(&mut reader)?;
        if kind == 5 {
            // Width and height.
            take::<4>(&mut reader)?;
            if stored > BLOCK || size > BLOCK {
                return None;
            }
            let mut data = block(&mut reader, stored)?;
            if compression == 1 {
                data = miniz_oxide::inflate::decompress_to_vec_with_limit(&data, size as usize)
                    .or_else(|_| miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, size as usize))
                    .ok()?;
            }
            let rank = match u16::from_le_bytes(parameters) { 0 => 3, 2 => 2, 1 => 1, _ => 0 };
            if compression <= 1 && rank > 0 && best.as_ref().is_none_or(|b| (rank, data.len()) > b.0) {
                best = Some(((rank, data.len()), data));
            }
        } else if std::io::copy(&mut (&mut reader).take(stored), &mut std::io::sink()).ok()? != stored {
            return None;
        }
        if checksum {
            take::<4>(&mut reader)?;
        }
        Some(())
    };
    while next().is_some() {}
    let ((rank, _), data) = best?;
    Some(if rank == 2 { Embedded::Qoi(data) } else { Embedded::Image(data) })
}

type Vector = [f32; 3];

fn sub(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vector, b: Vector) -> Vector {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: Vector) -> Vector {
    let length = dot(a, a).sqrt();
    if length > 0. { a.map(|v| v / length) } else { a }
}

/// The triangles of a binary or ASCII STL file.
pub fn stl(data: &[u8]) -> Vec<[Vector; 3]> {
    let count = data.get(80..84).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let exact = count.is_some_and(|n| n.checked_mul(50).is_some_and(|size| size == data.len() - 84));
    let mut out = vec![];
    if !exact && data.trim_ascii_start().starts_with(b"solid") {
        let text = String::from_utf8_lossy(data);
        let mut corners = vec![];
        let mut words = text.split_ascii_whitespace();
        while let Some(word) = words.next() {
            if word == "vertex" {
                let mut number = || words.next().and_then(|w| w.parse::<f32>().ok()).filter(|n| n.is_finite());
                if let (Some(x), Some(y), Some(z)) = (number(), number(), number()) {
                    corners.push([x, y, z]);
                }
                if corners.len() == 3 {
                    out.push([corners[0], corners[1], corners[2]]);
                    corners.clear();
                    if out.len() >= TRIANGLES {
                        break;
                    }
                }
            }
        }
    }
    if out.is_empty() && data.len() >= 84 {
        for t in data[84..].as_chunks::<50>().0.iter().take(count.unwrap_or(0).min(TRIANGLES)) {
            let number = |i: usize| f32::from_le_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]);
            // The 12 bytes of the normal are not to be trusted.
            let corners = [0, 1, 2].map(|c| [0, 1, 2].map(|a| number(12 + c * 12 + a * 4)));
            if corners.iter().flatten().all(|n| n.is_finite()) {
                out.push(corners);
            }
        }
    }
    out
}

/// PowerToys' picture of a model: turned half a circle about the vertical, seen from (1, 2, 1) with
/// 20 degrees of view, filling a square of `side` pixels, with Helix's default lights.
pub fn render_stl(triangles: &[[Vector; 3]], side: u32, color: [u8; 3]) -> Option<Pixels> {
    if triangles.is_empty() || side == 0 {
        return None;
    }
    let turned = |v: Vector| [-v[0], -v[1], v[2]];
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in triangles.iter().flatten().map(|&v| turned(v)) {
        for i in 0..3 {
            low[i] = low[i].min(v[i]);
            high[i] = high[i].max(v[i]);
        }
    }
    let centre = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.);
    let radius = triangles.iter().flatten().map(|&v| sub(turned(v), centre)).map(|v| dot(v, v)).fold(0., f32::max).sqrt();
    if !(radius > 0. && radius.is_finite()) {
        return None;
    }
    let forward = unit([-1., -2., -1.]);
    let right = unit(cross(forward, [0., 0., 1.]));
    let up = cross(right, forward);
    let half = 10f32.to_radians();
    let distance = radius / half.sin();
    let eye = [0, 1, 2].map(|i| centre[i] - forward[i] * distance);
    // Drawn at twice the size and averaged, for smooth edges.
    let big = side as usize * 2;
    let scale = big as f32 / 2. / half.tan();
    let lights = [([-1., -1., -1.], 180.), ([1., -1., -0.1], 120.), ([0.1, 1., -0.5], 60.), ([0.1, 0.1, 1.], 50.)];
    let mut depth = vec![0f32; big * big];
    let mut shade = vec![0u8; big * big];
    for triangle in triangles {
        let world = triangle.map(turned);
        let mut normal = unit(cross(sub(world[1], world[0]), sub(world[2], world[0])));
        if dot(normal, forward) > 0. {
            normal = normal.map(|v| -v);
        }
        let light = lights.iter().fold(30., |sum, &(to, power)| sum + power * dot(normal, unit(to)).min(0.).abs());
        let light = light.min(255.) as u8;
        // (x, y, 1/z) on the screen.
        let p = world.map(|v| {
            let v = sub(v, eye);
            let z = dot(v, forward);
            [big as f32 / 2. + dot(v, right) / z * scale, big as f32 / 2. - dot(v, up) / z * scale, 1. / z]
        });
        let edge = |a: Vector, b: Vector, x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let area = edge(p[0], p[1], p[2][0], p[2][1]);
        if area == 0. {
            continue;
        }
        let span = |axis: usize| {
            let (a, b) = p.iter().fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v[axis]), m.1.max(v[axis])));
            (a.floor().max(0.) as usize)..(b.ceil().max(0.) as usize).min(big)
        };
        for y in span(1) {
            for x in span(0) {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let w = [edge(p[1], p[2], cx, cy) / area, edge(p[2], p[0], cx, cy) / area, edge(p[0], p[1], cx, cy) / area];
                if w.iter().all(|&w| w >= 0.) {
                    let z = w[0] * p[0][2] + w[1] * p[1][2] + w[2] * p[2][2];
                    let at = y * big + x;
                    if z > depth[at] {
                        depth[at] = z;
                        shade[at] = light;
                    }
                }
            }
        }
    }
    let side = side as usize;
    let mut data = vec![0; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let (mut light, mut covered) = (0u32, 0u32);
            for at in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| (y * 2 + dy) * big + x * 2 + dx) {
                if depth[at] > 0. {
                    light += shade[at] as u32;
                    covered += 1;
                }
            }
            let pixel = &mut data[(y * side + x) * 4..][..4];
            for (i, c) in [color[2], color[1], color[0]].into_iter().enumerate() {
                pixel[i] = (c as u32 * light / (255 * 4)) as u8;
            }
            pixel[3] = (covered * 255 / 4) as u8;
        }
    }
    Some(Pixels { width: side as u32, height: side as u32, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_every_qoi_chunk() {
        let mut file = b"qoif".to_vec();
        file.extend(7u32.to_be_bytes());
        file.extend(1u32.to_be_bytes());
        file.extend([4, 0]);
        // RGB, a run of one more, a small difference, a luma difference, back to the first, RGBA.
        file.extend([0xFE, 10, 20, 30, 0xC0, 0x40 | 0b11_10_01, 0x80 | 40, 0x9A]);
        let first = (10 * 3 + 20 * 5 + 30 * 7 + 255 * 11) % 64;
        file.extend([first as u8, 0xFF, 200, 100, 50, 0, 0xFE, 1, 2, 3]);
        file.extend([0, 0, 0, 0, 0, 0, 0, 1]);
        let p = qoi(&file).unwrap();
        let pixels: Vec<[u8; 4]> = p.data.as_chunks::<4>().0.to_vec();
        // BGRA, premultiplied.
        assert_eq!(pixels, [[30, 20, 10, 255], [30, 20, 10, 255], [29, 20, 11, 255], [39, 28, 20, 255], [30, 20, 10, 255], [0, 0, 0, 0], [0, 0, 0, 0]]);
        assert!(qoi(&file[..10]).is_none() && qoi(b"qoif\xff\xff\xff\xff\xff\xff\xff\xff\x04\x00").is_none());
    }

    #[test]
    fn takes_the_best_picture_of_a_gcode_file() {
        let file = "G1\n; thumbnail_JPG begin 1x1 4\n; anBlZw==\n; thumbnail_JPG end\n; thumbnail begin 1x1 4\r\n; cG5n\r\n; thumbnail end\r\n; thumbnail_QOI begin 1x1 8\n; cW9pcW9p\n; thumbnail_QOI end\n";
        assert_eq!(gcode(file.as_bytes()), Some(Embedded::Image(b"png".to_vec())));
        assert_eq!(gcode(&b"; thumbnail_QOI begin 1x1 4\n; cW9p\n; thumbnail_QOI end\n"[..]), Some(Embedded::Qoi(b"qoi".to_vec())));
        assert_eq!(gcode(&b"G28\n; thumbnail begin 1x1 4\n; cG5n\n"[..]), None);
    }

    fn bg_block(file: &mut Vec<u8>, kind: u16, compression: u16, parameters: &[u8], data: &[u8]) {
        file.extend(kind.to_le_bytes());
        file.extend(compression.to_le_bytes());
        let stored = if compression == 1 { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
        file.extend((data.len() as u32).to_le_bytes());
        if compression != 0 {
            file.extend((stored.len() as u32).to_le_bytes());
        }
        file.extend(parameters);
        file.extend(stored);
        file.extend([0; 4]);
    }

    #[test]
    fn reads_binary_gcode() {
        let mut file = b"GCDE\x01\0\0\0\x01\0".to_vec();
        bg_block(&mut file, 3, 0, &[0, 0], b"printer=x");
        bg_block(&mut file, 5, 0, &[1, 0, 2, 0, 2, 0], b"a jpeg, longer than the png");
        bg_block(&mut file, 5, 1, &[0, 0, 2, 0, 2, 0], b"pngpngpng");
        assert_eq!(bgcode(&file[..]), Some(Embedded::Image(b"pngpngpng".to_vec())));
        // Cut off: what came before still counts.
        assert_eq!(bgcode(&file[..file.len() - 12]), Some(Embedded::Image(b"a jpeg, longer than the png".to_vec())));
        assert_eq!(bgcode(&b"GCDE\x02\0\0\0\0\0"[..]), None);
    }

    /// The faces of a cube of side 2 about the origin, as a binary file.
    pub(crate) fn cube() -> Vec<u8> {
        let mut file = vec![0; 80];
        file.extend(12u32.to_le_bytes());
        for axis in 0..3 {
            for side in [-1f32, 1.] {
                let corner = |a: f32, b: f32| {
                    let mut v = [0.; 3];
                    v[axis] = side;
                    v[(axis + 1) % 3] = a;
                    v[(axis + 2) % 3] = b;
                    v
                };
                for t in [[corner(-1., -1.), corner(1., -1.), corner(1., 1.)], [corner(-1., -1.), corner(1., 1.), corner(-1., 1.)]] {
                    file.extend([0; 12]);
                    file.extend(t.iter().flatten().flat_map(|n| n.to_le_bytes()));
                    file.extend([0; 2]);
                }
            }
        }
        file
    }

    #[test]
    fn draws_a_model() {
        let triangles = stl(&cube());
        assert_eq!(triangles.len(), 12);
        let ascii = b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid";
        assert_eq!(stl(ascii), [[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]]);
        assert!(stl(b"junk").is_empty() && render_stl(&[], 64, [255; 3]).is_none());
        let p = render_stl(&triangles, 64, [255, 201, 36]).unwrap();
        let at = |x: usize, y: usize| &p.data[(y * 64 + x) * 4..][..4];
        assert_eq!((at(0, 0)[3], at(32, 32)[3]), (0, 255));
        // Yellow, stored blue first.
        assert!(at(32, 32)[2] > at(32, 32)[1] && at(32, 32)[1] > at(32, 32)[0]);
    }
}
