//! Le logo : un balai, manche en biais et brosse évasée.
//! N'utilise que `std` : `build.rs` l'inclut aussi pour fabriquer l'icône de l'exécutable.

pub const TILE: [u8; 3] = [0xff, 0xd4, 0x00];
pub const EDGE: [u8; 3] = [0xe3, 0xbc, 0x00];
pub const MARK: [u8; 3] = [0x16, 0x18, 0x1a];

/// Le logo en RGBA (sur-échantillonné 8×8 pour des bords lisses).
pub fn logo_rgba(size: u32) -> Vec<u8> {
    let n = size as f32;
    // Coordonnées 0..1. Distance au bord de la tuile arrondie (négative à l'intérieur).
    let tile = |x: f32, y: f32| {
        let r = 0.08;
        let (dx, dy) = ((x - 0.5).abs() - (0.5 - r), (y - 0.5).abs() - (0.5 - r));
        let out = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
        out + dx.max(dy).min(0.0) - r
    };
    // En tout petit, les poils se confondraient : la brosse est pleine.
    let small = size < 32;
    let zoom = if small { 1.15 } else { 1.0 };
    let mark = |x: f32, y: f32| {
        let (x, y) = ((x - 0.5) / zoom, (y - 0.5) / zoom);
        // Repère du balai, penché de 35° : `v` descend le long du manche.
        let (s, c) = 35f32.to_radians().sin_cos();
        let (u, v) = (x * c + y * s, -x * s + y * c);
        let handle = (-0.36..=0.06).contains(&v) && u.abs() <= 0.028;
        let collar = (0.05..=0.10).contains(&v) && u.abs() <= 0.085;
        let wide = 0.095 + (v - 0.12) * 0.42;
        let brush = (0.12..=0.33).contains(&v) && u.abs() <= wide;
        let gap = !small && v > 0.2 && (u.abs() - wide * 0.36).abs() <= 0.009;
        handle || collar || (brush && !gap)
    };
    let edge = (1.0 / n).max(0.012);
    const SS: u32 = 8;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let (mut sum, mut cov) = ([0.0f32; 3], 0.0f32);
            for s in 0..SS * SS {
                let x = (px as f32 + ((s % SS) as f32 + 0.5) / SS as f32) / n;
                let y = (py as f32 + ((s / SS) as f32 + 0.5) / SS as f32) / n;
                let d = tile(x, y);
                if d > 0.0 {
                    continue;
                }
                let c = if d > -edge {
                    EDGE
                } else if mark(x, y) {
                    MARK
                } else {
                    TILE
                };
                cov += 1.0;
                for i in 0..3 {
                    sum[i] += c[i] as f32;
                }
            }
            if cov > 0.0 {
                let i = ((py * size + px) * 4) as usize;
                for c in 0..3 {
                    out[i + c] = (sum[c] / cov).round() as u8;
                }
                out[i + 3] = (cov / (SS * SS) as f32 * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Un fichier `.ico` multi-tailles (images 32 bits BMP), pour l'icône de l'exécutable.
#[allow(dead_code)]
pub fn ico_bytes(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| {
            let rgba = logo_rgba(s);
            let mask_row = s.div_ceil(32) * 4;
            let mut img = Vec::new();
            // BITMAPINFOHEADER (hauteur doublée : image + masque).
            for v in [40u32, s, s * 2] {
                img.extend_from_slice(&v.to_le_bytes());
            }
            img.extend_from_slice(&1u16.to_le_bytes());
            img.extend_from_slice(&32u16.to_le_bytes());
            for v in [0u32, s * s * 4 + mask_row * s, 0, 0, 0, 0] {
                img.extend_from_slice(&v.to_le_bytes());
            }
            // Pixels BGRA, de bas en haut.
            for y in (0..s).rev() {
                for x in 0..s {
                    let i = ((y * s + x) * 4) as usize;
                    img.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
                }
            }
            img.extend(std::iter::repeat_n(0u8, (mask_row * s) as usize));
            img
        })
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&s, img) in sizes.iter().zip(&images) {
        let dim = if s >= 256 { 0 } else { s as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend(img);
    }
    out
}
