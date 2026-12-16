//! Crisp vector SVG icons for SupremeCommander's UI and 1×/2× macOS menu bar SC template icons.

use rune::{Icon, TrayIcon};

/// Minimalist SF-inspired magnifying glass.
pub static SEARCH: Icon = Icon {
    name: "sc-search",
    view: 24.0,
    body: r#"<circle cx="10.75" cy="10.75" r="6.75" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><path d="M15.75 15.75L20.5 20.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

/// Equals emblem shown when a math expression evaluates live.
pub static EQUALS: Icon = Icon {
    name: "sc-equals",
    view: 24.0,
    body: r#"<path d="M5.5 9.25H18.5M5.5 14.75H18.5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>"#,
};

/// Clear query (`×`) glyph.
pub static CLOSE: Icon = Icon {
    name: "sc-close",
    view: 24.0,
    body: r#"<path d="M7.5 7.5L16.5 16.5M16.5 7.5L7.5 16.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

/// Checkmark glyph for copy confirmation.
pub static CHECK: Icon = Icon {
    name: "sc-check",
    view: 24.0,
    body: r#"<path d="M5.5 12.5L10 17L18.5 7.5" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Return / enter arrow glyph.
pub static RETURN: Icon = Icon {
    name: "sc-return",
    view: 24.0,
    body: r#"<path d="M18 6V12.5C18 13.88 16.88 15 15.5 15H6.5M6.5 15L10 11.5M6.5 15L10 18.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Copy sheets glyph.
pub static COPY: Icon = Icon {
    name: "sc-copy",
    view: 24.0,
    body: r#"<rect x="9" y="9" width="10.5" height="10.5" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M6.5 15H5.7C4.76 15 4 14.24 4 13.3V5.7C4 4.76 4.76 4 5.7 4H13.3C14.24 4 15 4.76 15 5.7V6.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};

/// Minimalist clipboard outline for Clipboard History toggle and header.
pub static CLIPBOARD: Icon = Icon {
    name: "sc-clipboard",
    view: 24.0,
    body: r#"<rect x="8.5" y="3.5" width="7" height="3.2" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M8.5 5.2H6.7C5.76 5.2 5 5.96 5 6.9V18.3C5 19.24 5.76 20 6.7 20H17.3C18.24 20 19 19.24 19 18.3V6.9C19 5.96 18.24 5.2 17.3 5.2H15.5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><path d="M9 11.2H15M9 15H13.2" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/>"#,
};

/// Chain link glyph for copied URLs.
pub static LINK: Icon = Icon {
    name: "sc-link",
    view: 24.0,
    body: r#"<path d="M10.2 13.8L13.8 10.2" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/><path d="M10.5 16.5L8.7 18.3C7.3 19.7 5.0 19.7 3.6 18.3C2.2 16.9 2.2 14.6 3.6 13.2L5.4 11.4" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/><path d="M13.5 7.5L15.3 5.7C16.7 4.3 19.0 4.3 20.4 5.7C21.8 7.1 21.8 9.4 20.4 10.8L18.6 12.6" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/>"#,
};

/// Code angle brackets glyph for copied snippets and terminal commands.
pub static CODE: Icon = Icon {
    name: "sc-code",
    view: 24.0,
    body: r#"<path d="M8.5 8L4.5 12L8.5 16M15.5 8L19.5 12L15.5 16M13.3 6.5L10.7 17.5" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Clean lines glyph for plain text clips.
pub static TEXT_DOC: Icon = Icon {
    name: "sc-text-doc",
    view: 24.0,
    body: r#"<path d="M5 7.5H19M5 12H16.5M5 16.5H13" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/>"#,
};

/// Minimalist photo frame glyph for image clips.
pub static IMAGE: Icon = Icon {
    name: "sc-image",
    view: 24.0,
    body: r#"<rect x="3.5" y="4.5" width="17" height="15" rx="2.6" fill="none" stroke="currentColor" stroke-width="1.8"/><circle cx="9" cy="9.5" r="1.4" fill="currentColor"/><path d="M4.5 16.8L9.2 12.2C9.7 11.7 10.5 11.7 11 12.2L13.6 14.8L15.4 13C15.9 12.5 16.7 12.5 17.2 13L19.8 15.6" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Compact back chevron for leaving Clipboard History mode.
pub static BACK: Icon = Icon {
    name: "sc-back",
    view: 24.0,
    body: r#"<path d="M14.5 6.5L9 12L14.5 17.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Returns `true` when `(ux, uy)` lies inside the stroked Supreme Commander `SC` monogram
/// defined in [`crate::brand`] (butt caps, harmonic circular arcs, `y ∈ [7, 25]`).
fn point_in_sc_monogram(ux: f32, uy: f32, c_start: f32, half_stroke: f32) -> bool {
    // Letter S: `M19 7H8a4.5 4.5 0 1 0 0 9h6a4.5 4.5 0 1 1 0 9H2`
    if (8.0..=19.0).contains(&ux) && (uy - 7.0).abs() <= half_stroke {
        return true;
    }
    if ux <= 8.0 && ((ux - 8.0).hypot(uy - 11.5) - 4.5).abs() <= half_stroke {
        return true;
    }
    if (8.0..=14.0).contains(&ux) && (uy - 16.0).abs() <= half_stroke {
        return true;
    }
    if ux >= 14.0 && ((ux - 14.0).hypot(uy - 20.5) - 4.5).abs() <= half_stroke {
        return true;
    }
    if (2.0..=14.0).contains(&ux) && (uy - 25.0).abs() <= half_stroke {
        return true;
    }

    // Letter C: `M20 7h-9a9 9 0 0 0 0 18h9` offset horizontally by `c_start`.
    let cx = c_start + 11.0;
    let right = c_start + 20.0;
    if (cx..=right).contains(&ux) && (uy - 7.0).abs() <= half_stroke {
        return true;
    }
    if ux <= cx && ((ux - cx).hypot(uy - 16.0) - 9.0).abs() <= half_stroke {
        return true;
    }
    if (cx..=right).contains(&ux) && (uy - 25.0).abs() <= half_stroke {
        return true;
    }
    false
}

/// Rasterizes the Supreme Commander `SC` monogram into a straight-alpha template RGBA bitmap
/// at `scale` (`1.0` for 1× `24×18`, `2.0` for 2× Retina `48×36`), aligning all three horizontal
/// bars to exact pixel boundaries (`18` brand units = `10 pt`, stroke = `2 pt`).
fn rasterize_sc_tray(width: u32, height: u32, scale: f32) -> Vec<u8> {
    const C_START: f32 = 21.5;
    const HALF_STROKE: f32 = 1.8; // 3.6 brand units = exact 2.0 pt (4 px @ 2×, 2 px @ 1×)
    const SS: u32 = 8;

    let unit_px = (10.0 / 18.0) * scale;
    let min_u = 3.5 - HALF_STROKE;
    let max_u = C_START + 20.0;
    let center_u = 0.5 * (min_u + max_u) - 0.15;
    let center_x = width as f32 * 0.5;
    let center_y = height as f32 * 0.5;
    let inv_ss = 1.0 / SS as f32;
    let inv_samples = 1.0 / (SS * SS) as f32;

    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut hits = 0u32;
            for sy in 0..SS {
                let py = y as f32 + (sy as f32 + 0.5) * inv_ss;
                let uy = 16.0 + (py - center_y) / unit_px;
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) * inv_ss;
                    let ux = center_u + (px - center_x) / unit_px;
                    if point_in_sc_monogram(ux, uy, C_START, HALF_STROKE) {
                        hits += 1;
                    }
                }
            }
            let alpha = (hits as f32 * inv_samples * 255.0).round() as u8;
            let idx = ((y * width + x) * 4) as usize;
            pixels[idx..idx + 4].copy_from_slice(&[255, 255, 255, alpha]);
        }
    }
    pixels
}

/// Generates crisp 2× (`48×36 px`) and 1× (`24×18 px`) macOS template images of the
/// Supreme Commander `SC` monogram (`24×18 pt`) for `NSStatusBar`.
pub fn macos_tray_icon() -> TrayIcon {
    let px_2x = rasterize_sc_tray(48, 36, 2.0);
    let px_1x = rasterize_sc_tray(24, 18, 1.0);
    TrayIcon::rgba(48, 36, px_2x)
        .with_rgba(24, 18, px_1x)
        .point_size(24.0, 18.0)
        .template(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sc_tray_bitmap_is_pixel_aligned_and_bounded() {
        let px_2x = rasterize_sc_tray(48, 36, 2.0);
        assert_eq!(px_2x.len(), 48 * 36 * 4);
        // Top and bottom rows should stay completely transparent (clean vertical padding).
        for x in 0..48 {
            assert_eq!(px_2x[x * 4 + 3], 0);
            assert_eq!(px_2x[(35 * 48 + x) * 4 + 3], 0);
        }
        // Horizontal bars at y=6..10, y=16..20, y=26..30 should contain solid ink (alpha 255).
        let opaque_count = px_2x.as_chunks::<4>().0.iter().filter(|p| p[3] == 255).count();
        assert!(opaque_count > 250, "expected crisp solid SC strokes, got {opaque_count}");

        let px_1x = rasterize_sc_tray(24, 18, 1.0);
        assert_eq!(px_1x.len(), 24 * 18 * 4);
        assert!(px_1x.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
    }
}
