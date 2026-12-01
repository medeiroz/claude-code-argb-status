//! The app icon, drawn in code: a ring of the colours the lights use, around the dark centre of a fan, on a
//! rounded badge.

/// Pixel size of the tray icon; Windows scales it down as needed.
pub const TRAY_SIZE: u32 = 32;

/// The ring's colours going round: orange, green, blue, purple, and back to orange.
const STOPS: [[f32; 3]; 5] = [[255.0, 122.0, 26.0], [46.0, 230.0, 107.0], [47.0, 123.0, 255.0], [168.0, 85.0, 247.0], [255.0, 122.0, 26.0]];
const BADGE: [f32; 3] = [20.0, 23.0, 30.0];

fn ring_color(turn: f32) -> [f32; 3] {
    let at = turn.rem_euclid(1.0) * 4.0;
    let (i, t) = (at.floor() as usize, at.fract());
    [0, 1, 2].map(|c| STOPS[i][c] + (STOPS[i + 1][c] - STOPS[i][c]) * t)
}

/// Signed distance to a rounded rectangle centred on the origin.
fn rounded_box(x: f32, y: f32, half: f32, radius: f32) -> f32 {
    let (dx, dy) = (x.abs() - half + radius, y.abs() - half + radius);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
}

/// `size`×`size` RGBA, smooth at any size.
pub fn rgba(size: u32) -> Vec<u8> {
    // The shapes live on a 32×32 grid.
    let scale = size as f32 / 32.0;
    // One pixel of smoothing around the edge of a shape.
    let coverage = |distance: f32| (0.5 - distance * scale).clamp(0.0, 1.0);
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = ((x as f32 + 0.5) / scale - 16.0, (y as f32 + 0.5) / scale - 16.0);
            let ring = coverage(((px.hypot(py)) - 9.5).abs() - 2.6);
            let hub = coverage(px.hypot(py) - 2.4);
            let turn = py.atan2(px) / (2.0 * std::f32::consts::PI);
            let color = ring_color(turn);
            for channel in 0..3 {
                let base = BADGE[channel] + (255.0 - BADGE[channel]) * hub * 0.35;
                pixels.push((base + (color[channel] - base) * ring).round() as u8);
            }
            pixels.push((coverage(rounded_box(px, py, 16.0, 8.0)) * 255.0).round() as u8);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_a_coloured_ring_on_a_rounded_badge_at_any_size() {
        for size in [16, 20, 24, 32, 64, 256] {
            let image = rgba(size);
            assert_eq!(image.len() as u32, size * size * 4);
            // a pixel given by its position on the 32-unit design grid
            let at = |x: f32, y: f32| {
                let to_pixel = |v: f32| (v * size as f32 / 32.0) as u32;
                let i = ((to_pixel(y) * size + to_pixel(x)) * 4) as usize;
                <[u8; 4]>::try_from(&image[i..i + 4]).unwrap()
            };
            assert_eq!(at(0.0, 0.0)[3], 0, "rounded corner, {size}");
            assert_eq!(at(31.9, 31.9)[3], 0, "rounded corner, {size}");
            // the ring is lit all the way round, and the badge shows between its turns
            for (x, y) in [(25.5, 16.0), (6.5, 16.0), (16.0, 6.5), (16.0, 25.5)] {
                let [r, g, b, a] = at(x, y);
                assert!(a == 255 && r.max(g).max(b) > 150, "ring at {x},{y}, {size}");
            }
            let [r, g, b, a] = at(16.0, 16.0);
            assert!(a == 255 && r.max(g).max(b) < 120, "the hub stays dark at {size}");
        }
    }
}
