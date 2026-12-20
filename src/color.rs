//! Colors and the palette.

use anyhow::{anyhow, bail, Result};
use std::collections::HashMap;

pub type Rgba = [u8; 4];
pub type Palette = HashMap<char, Rgba>;

/// Parse `#rgb`, `#rrggbb`, `#rrggbbaa`, `$p` (palette) or `none`.
pub fn parse_color(s: &str, pal: &Palette) -> Result<Rgba> {
    if s == "none" {
        return Ok([0, 0, 0, 0]);
    }
    if let Some(k) = s.strip_prefix('$') {
        let ch = k.chars().next().ok_or_else(|| anyhow!("empty palette ref '$'"))?;
        return pal
            .get(&ch)
            .copied()
            .ok_or_else(|| anyhow!("unknown palette color '${ch}' (define it with pal)"));
    }
    let h = s
        .strip_prefix('#')
        .filter(|h| h.is_ascii())
        .ok_or_else(|| anyhow!("bad color '{s}' (use #rgb, #rrggbb, #rrggbbaa or $p)"))?;
    let byte = |i: usize, n: usize| -> Result<u8> {
        let v = u8::from_str_radix(&h[i..i + n], 16).map_err(|_| anyhow!("bad hex in color '{s}'"))?;
        Ok(if n == 1 { v * 17 } else { v })
    };
    match h.len() {
        3 => Ok([byte(0, 1)?, byte(1, 1)?, byte(2, 1)?, 255]),
        6 => Ok([byte(0, 2)?, byte(2, 2)?, byte(4, 2)?, 255]),
        8 => Ok([byte(0, 2)?, byte(2, 2)?, byte(4, 2)?, byte(6, 2)?]),
        _ => bail!("bad color '{s}' (use #rgb, #rrggbb or #rrggbbaa)"),
    }
}

/// Multiply RGB by `k`, keep alpha.
pub fn shade(c: Rgba, k: f32) -> Rgba {
    let f = |v: u8| ((v as f32) * k).round().clamp(0.0, 255.0) as u8;
    [f(c[0]), f(c[1]), f(c[2]), c[3]]
}
