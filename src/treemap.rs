//! La carte : des rectangles dont la surface est proportionnelle à la taille, aussi carrés que
//! possible (algorithme « squarified » de Bruls, Huizing et van Wijk).

use eframe::egui::{Rect, pos2, vec2};

/// `sizes` : du plus grand au plus petit, tous positifs.
pub fn layout(sizes: &[f64], area: Rect) -> Vec<Rect> {
    let total: f64 = sizes.iter().sum();
    let mut out = Vec::with_capacity(sizes.len());
    if total <= 0.0 || area.width() <= 0.0 || area.height() <= 0.0 {
        return vec![Rect::from_min_size(area.min, vec2(0.0, 0.0)); sizes.len()];
    }
    let scale = area.width() as f64 * area.height() as f64 / total;
    let mut left = area;
    let mut i = 0;
    while i < sizes.len() {
        let side = left.width().min(left.height()).max(0.001) as f64;
        // Le pire allongement d'une rangée, si elle s'arrête là.
        let worst = |sum: f64, max: f64, min: f64| {
            let (s2, w2) = (sum * sum, side * side);
            (w2 * max / s2).max(s2 / (w2 * min))
        };
        let first = sizes[i] * scale;
        let (mut n, mut sum, mut ratio) = (1, first, worst(first, first, first));
        while let Some(next) = sizes.get(i + n).map(|s| s * scale) {
            let r = worst(sum + next, first, next);
            if r > ratio {
                break;
            }
            (n, sum, ratio) = (n + 1, sum + next, r);
        }
        let thick = (sum / side) as f32;
        let wide = left.width() >= left.height();
        let mut at = left.min;
        for s in &sizes[i..i + n] {
            let len = (s * scale / sum * side) as f32;
            let size = if wide { vec2(thick, len) } else { vec2(len, thick) };
            out.push(Rect::from_min_size(at, size));
            if wide { at.y += len } else { at.x += len }
        }
        left.min = if wide { pos2(left.min.x + thick, left.min.y) } else { pos2(left.min.x, left.min.y + thick) };
        i += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_match_and_nothing_overlaps() {
        let sizes = [600.0, 300.0, 200.0, 100.0, 60.0, 20.0, 3.0, 1.0];
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(640.0, 400.0));
        let rects = layout(&sizes, area);
        let total: f64 = sizes.iter().sum();
        for (i, (r, s)) in rects.iter().zip(sizes).enumerate() {
            let part = r.area() as f64 / area.area() as f64;
            assert!((part - s / total).abs() < 0.001, "{part} contre {}", s / total);
            assert!(area.expand(0.1).contains_rect(*r));
            assert!(rects[..i].iter().all(|o| !o.shrink(0.1).intersects(r.shrink(0.1).intersect(*r)) || r.width() < 0.3));
        }
        // Les gros blocs restent lisibles, pas des lamelles.
        assert!(rects[..5].iter().all(|r| r.aspect_ratio().max(1.0 / r.aspect_ratio()) < 4.0));
        assert!(layout(&[], area).is_empty());
    }
}
