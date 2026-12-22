//! Woodcut home landscape: typeset marks from the desktop Estampe plate, warm ink on the
//! palette's canvas, with the local-time sun or crescent. Generated once into a `Pixels` buffer
//! so the phone spends no shader time on it.

use rune::Pixels;

pub const GRID: (usize, usize) = (251, 64);
const PRINT: &str = include_str!("estampe.ascii");
const CELL_W: usize = 5;
const CELL_H: usize = 8;
pub const W: u32 = (GRID.0 * CELL_W) as u32;
pub const H: u32 = (GRID.1 * CELL_H) as u32;

fn pattern(c: u8) -> Option<([u8; 5], f32)> {
    // 3×5 marks, centred in the 5×8 cell.
    let p = match c {
        b'.' => [0b000, 0b000, 0b010, 0b000, 0b000],
        b':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        b';' => [0b000, 0b010, 0b000, 0b010, 0b100],
        b'-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        b'~' => [0b000, 0b010, 0b101, 0b010, 0b000],
        b'=' => [0b000, 0b101, 0b000, 0b101, 0b000],
        b'+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        b'x' => [0b000, 0b101, 0b010, 0b101, 0b000],
        b'*' => [0b101, 0b010, 0b111, 0b010, 0b101],
        b'o' => [0b000, 0b010, 0b101, 0b010, 0b000],
        b'O' => [0b010, 0b101, 0b111, 0b101, 0b010],
        b'0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        b'@' => [0b111, 0b101, 0b100, 0b101, 0b111],
        _ => return None,
    };
    let tone = match c {
        b'.' => 0.48,
        b':' => 0.54,
        b';' => 0.66,
        b'-' => 0.60,
        b'~' => 0.74,
        b'=' => 0.58,
        b'+' => 0.68,
        b'x' => 0.70,
        b'*' => 0.82,
        b'o' => 0.56,
        b'O' => 0.68,
        b'0' => 0.78,
        b'@' => 0.94,
        _ => return None,
    };
    Some((p, tone))
}

fn blend_pixel(buf: &mut [u8], x: i32, y: i32, color: [f32; 3], alpha: f32) {
    if x < 0 || y < 0 || x as u32 >= W || y as u32 >= H || alpha <= 0.0 {
        return;
    }
    let i = ((y as u32 * W + x as u32) * 4) as usize;
    let a = alpha.clamp(0.0, 1.0);
    let dst_a = buf[i + 3] as f32 / 255.0;
    let out_a = a + dst_a * (1.0 - a);
    if out_a <= 0.0 {
        return;
    }
    for (k, ch) in color.iter().enumerate() {
        let src = *ch;
        let dst = buf[i + k] as f32 / 255.0;
        let out = (src * a + dst * dst_a * (1.0 - a)) / out_a;
        buf[i + k] = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    buf[i + 3] = (out_a.min(1.0) * 255.0).round() as u8;
}

pub fn render_rgba(dark: bool, hour: u32, minute: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (W * H * 4) as usize];
    // Straight sRGB floats matching the palette's #F2F1EE ink and #21211F light ink.
    let ink = if dark {
        [0.949, 0.945, 0.933]
    } else {
        [0.129, 0.129, 0.122]
    };
    let rows: Vec<&str> = PRINT.lines().collect();
    for (cy, line) in rows.iter().enumerate().take(GRID.1) {
        let row = line.strip_suffix('|').unwrap_or(line);
        for (cx, c) in row.bytes().enumerate().take(GRID.0) {
            let Some((pat, tone)) = pattern(c) else {
                continue;
            };
            let lake = cy > 46;
            let ripple =
                ((cy as f32 * 4.3 + cx as f32 * 0.21 + minute.minute_phase()).sin()) * 0.5 + 0.5;
            let base = if lake {
                tone * (0.56 + 0.20 * ripple)
            } else {
                tone
            };
            let grain = 0.92 + 0.08 * ((cx as f32 * 12.9898 + cy as f32 * 78.233).sin());
            let alpha = (base * grain * 0.92).clamp(0.0, 1.0);
            for (py, bits) in pat.iter().enumerate() {
                for px in 0..3 {
                    if bits & (0b100 >> px) == 0 {
                        continue;
                    }
                    let x = (cx * CELL_W + 1 + px) as i32;
                    let y = (cy * CELL_H + 1 + py) as i32;
                    blend_pixel(&mut buf, x, y, ink, if lake { alpha * 0.85 } else { alpha });
                }
            }
        }
    }
    // Local solar motif: sun from 06:00 to 20:00, crescent otherwise.
    let day = (6..20).contains(&hour);
    let phase = if day {
        (hour as f32 - 6.0) / 14.0
    } else {
        let h = ((hour as f32 + 4.0) % 24.0) / 24.0;
        h * 2.4
    };
    let cx = 0.854 * W as f32;
    let cy = (0.098 - 0.023 * (phase * std::f32::consts::PI).sin()) * H as f32;
    let r = 46.0_f32;
    let sun = if day { [0.961, 0.541, 0.180] } else { ink };
    let r2 = r * 0.82;
    let ox = cx + r * 0.42;
    let oy = cy - r * 0.32;
    let x0 = (cx - r - 2.0).floor() as i32;
    let x1 = (cx + r + 2.0).ceil() as i32;
    let y0 = (cy - r - 2.0).floor() as i32;
    let y1 = (cy + r + 2.0).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let edge = (r - d + 0.5).clamp(0.0, 1.0);
            if edge <= 0.0 {
                continue;
            }
            if !day {
                let d2 = ((x as f32 - ox).powi(2) + (y as f32 - oy).powi(2)).sqrt();
                if d2 < r2 {
                    continue;
                }
            }
            blend_pixel(&mut buf, x, y, sun, edge * 0.92);
        }
    }
    buf
}

pub fn render(dark: bool, hour: u32, minute: u32) -> Pixels {
    Pixels::from_rgba(W, H, render_rgba(dark, hour, minute))
}

trait MinutePhase {
    fn minute_phase(self) -> f32;
}
impl MinutePhase for u32 {
    fn minute_phase(self) -> f32 {
        self as f32 * 0.045
    }
}

/// Local hours from the device clock and the Kotlin-supplied time-zone offset.
pub fn hour_minute() -> (u32, u32) {
    let offset = crate::platform::tz_offset_min();
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let local = (secs + offset * 60).rem_euclid(86_400);
    ((local / 3600) as u32, ((local % 3600) / 60) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landscape_has_marks_and_local_sun() {
        assert_eq!(W, 1255);
        assert_eq!(H, 512);
        let day = render_rgba(true, 12, 0);
        assert_eq!(day.len(), (W * H * 4) as usize);
        let lit = day.chunks(4).filter(|p| p[3] > 0).count();
        assert!(lit > 10_000, "landscape must contain printed marks ({lit})");
        let orange = day
            .chunks(4)
            .filter(|p| p[3] > 180 && p[0] > 200 && (100..=180).contains(&p[1]) && p[2] < 90)
            .count();
        assert!(orange > 2_000, "day plate needs the orange sun ({orange})");
        let night = render_rgba(true, 23, 0);
        let night_orange = night
            .chunks(4)
            .filter(|p| p[3] > 180 && p[0] > 200 && p[1] < 110 && p[2] < 90)
            .count();
        assert_eq!(night_orange, 0, "night uses a crescent, not the sun");
        let night_lit = night.chunks(4).filter(|p| p[3] > 0).count();
        assert!(night_lit > 10_000);
    }

    #[test]
    fn landscape_is_deterministic_and_adapts_to_theme() {
        assert_eq!(render_rgba(true, 15, 20), render_rgba(true, 15, 20));
        let dark = render_rgba(true, 15, 20);
        let light = render_rgba(false, 15, 20);
        assert_eq!(dark.len(), light.len());
        assert_ne!(dark, light);
        // Light ink is dark, dark ink is light: compare the mean tone of the printed marks.
        let mean = |buf: &[u8]| -> f64 {
            let marks: Vec<&[u8]> = buf.chunks(4).filter(|p| p[3] > 40).collect();
            marks
                .iter()
                .map(|p| (p[0] as f64 + p[1] as f64 + p[2] as f64) / 3.0)
                .sum::<f64>()
                / marks.len() as f64
        };
        assert!(mean(&dark) > mean(&light) + 80.0);
        let (h, m) = hour_minute();
        assert!(h < 24 && m < 60);
    }
}
