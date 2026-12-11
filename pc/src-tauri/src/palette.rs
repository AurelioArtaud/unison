//! Couleurs dominantes d'une pochette, pour teinter l'interface.
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Palette {
    pub colors: Vec<String>,
    pub dark: bool,
}

fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (if h < 0.0 { h + 360.0 } else { h }, if max == 0.0 { 0.0 } else { d / max }, max)
}

fn hsv_to_hex(h: f32, s: f32, v: f32) -> String {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 % 6 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    format!("#{:02x}{:02x}{:02x}", ((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}

pub fn from_bytes(bytes: &[u8]) -> Option<Palette> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(48, 48).to_rgb8();
    const BINS: usize = 12;
    let mut weight = [0f32; BINS];
    let mut sat = [0f32; BINS];
    let mut val = [0f32; BINS];
    let mut total_v = 0f32;
    let n = (img.width() * img.height()) as f32;
    for p in img.pixels() {
        let (h, s, v) = rgb_to_hsv(p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        total_v += v;
        if s < 0.18 || v < 0.15 {
            continue;
        }
        let bin = ((h / 360.0) * BINS as f32) as usize % BINS;
        let w = s * (0.4 + v);
        weight[bin] += w;
        sat[bin] += s * w;
        val[bin] += v * w;
    }
    let mut order: Vec<usize> = (0..BINS).collect();
    order.sort_by(|a, b| weight[*b].partial_cmp(&weight[*a]).unwrap_or(std::cmp::Ordering::Equal));
    let mut colors = vec![];
    let mut used: Vec<usize> = vec![];
    for b in order {
        if weight[b] < n * 0.01 {
            break;
        }
        if used.iter().any(|u| (*u as i32 - b as i32).abs().min(BINS as i32 - (*u as i32 - b as i32).abs()) < 2) {
            continue;
        }
        used.push(b);
        let h = (b as f32 + 0.5) / BINS as f32 * 360.0;
        let s = (sat[b] / weight[b]).clamp(0.35, 0.9);
        let v = (val[b] / weight[b]).clamp(0.55, 0.95);
        colors.push(hsv_to_hex(h, s, v));
        if colors.len() == 3 {
            break;
        }
    }
    if colors.is_empty() {
        let g = (total_v / n).clamp(0.3, 0.7);
        colors.push(hsv_to_hex(260.0, 0.35, g + 0.2));
    }
    Some(Palette { colors, dark: total_v / n < 0.45 })
}
