pub const WIDTH_DEFAULT: u32 = 280;
pub const WIDTH_MIN: u32 = 240;
pub const WIDTH_MAX: u32 = 400;
pub const WIDTH_COLLAPSED: u32 = 20;

pub fn effective_width(logical: u32, collapsed: bool) -> u32 {
    if collapsed {
        WIDTH_COLLAPSED
    } else {
        logical.clamp(WIDTH_MIN, WIDTH_MAX)
    }
}

/// Logical CSS pixels to physical pixels at the monitor DPI (96 = 100%).
pub fn physical_px(logical: u32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi };
    ((logical as f64) * (dpi as f64) / 96.0).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_and_collapses() {
        assert_eq!(effective_width(280, false), 280);
        assert_eq!(effective_width(10, false), WIDTH_MIN);
        assert_eq!(effective_width(900, false), WIDTH_MAX);
        assert_eq!(effective_width(280, true), WIDTH_COLLAPSED);
    }

    #[test]
    fn scales_with_dpi() {
        assert_eq!(physical_px(280, 96), 280);
        assert_eq!(physical_px(280, 144), 420);
        assert_eq!(physical_px(280, 192), 560);
        assert_eq!(physical_px(20, 144), 30);
        assert_eq!(physical_px(280, 0), 280);
    }
}
