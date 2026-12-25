use crate::models::{OcrItem, Point};

/// Compute TranslatorX-style analysis scale factor so the longest edge stays
/// near `max_side` (default 1280px, mapping 1920x1080 -> 1280x720) while
/// preserving aspect ratio and never upscaling beyond 2.0x.
pub fn compute_analysis_scale(width: u32, height: u32, max_side: u32) -> f32 {
    let max_dim = width.max(height).max(1) as f32;
    let target = max_side.max(320) as f32;
    (target / max_dim).min(2.0)
}

/// Restore bounding-box coordinates from scaled OCR analysis space back to
/// original capture window space.
pub fn restore_box_scale(box_points: [Point; 4], scale: f32) -> [Point; 4] {
    let inv = if scale > 0.0 { 1.0 / scale } else { 1.0 };
    [
        Point { x: box_points[0].x * inv, y: box_points[0].y * inv },
        Point { x: box_points[1].x * inv, y: box_points[1].y * inv },
        Point { x: box_points[2].x * inv, y: box_points[2].y * inv },
        Point { x: box_points[3].x * inv, y: box_points[3].y * inv },
    ]
}

/// TranslatorX-style noise filter: reject empty strings, pure punctuation/symbols,
/// pure numbers, and isolated single Latin hotkey characters (e.g. "E", "F").
pub fn should_translate_text(text: &str) -> bool {
    let compact: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return false;
    }

    let semantic: Vec<char> = compact
        .into_iter()
        .filter(|c| c.is_alphanumeric())
        .collect();

    if semantic.is_empty() || semantic.iter().all(|c| c.is_ascii_digit()) {
        return false;
    }

    if semantic.len() == 1 && semantic[0].is_ascii_alphabetic() {
        return false;
    }

    // Reject lines dominated by the recognizer's "unknown glyph" markers
    // (typical for icons / repeated textures that the detector still boxes).
    let unknown = text
        .chars()
        .filter(|c| matches!(c, '\u{2047}' | '\u{25a1}' | '\u{fffd}' | '?'))
        .count();
    if unknown > 0 && unknown * 3 >= text.chars().count() {
        return false;
    }

    true
}

fn item_rect(item: &OcrItem) -> (f32, f32, f32, f32) {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for p in &item.box_points {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    (min_x, min_y, max_x, max_y)
}

fn has_unclosed_delimiter(text: &str) -> bool {
    let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
    for (open, close) in pairs {
        if text.matches(open).count() > text.matches(close).count() {
            return true;
        }
    }
    if text.matches('"').count() % 2 == 1 {
        return true;
    }
    if text.matches('“').count() > text.matches('”').count()
        || text.matches('‘').count() > text.matches('’').count()
    {
        return true;
    }
    false
}

fn is_continuation(prev: &str, next: &str) -> bool {
    let prev = prev.trim();
    let next = next.trim();
    if prev.is_empty() || next.is_empty() {
        return false;
    }
    if has_unclosed_delimiter(prev) {
        return true;
    }
    if let Some(last) = prev.chars().last() {
        if matches!(last, '.' | '!' | '?' | '。' | '！' | '？') {
            return false;
        }
        if matches!(
            last,
            ',' | '，' | '、' | ':' | '：' | ';' | '；' | '-' | '–' | '—' | '…' | '(' | '[' | '"' | '“'
        ) {
            return true;
        }
    }
    const CONTINUATION_WORDS: &[&str] = &[
        "and", "or", "but", "so", "to", "of", "for", "with", "from", "in", "on", "at", "by",
        "the", "a", "an", "that", "which", "as", "than", "because", "who", "where", "what",
        "when", "why", "how",
    ];
    if let Some(last_word) = prev.split_whitespace().last() {
        let lower = last_word
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        if CONTINUATION_WORDS.contains(&lower.as_str()) {
            return true;
        }
    }
    next.chars().next().map(|c| c.is_lowercase()).unwrap_or(false)
}

/// Conservatively join consecutive OCR lines that clearly belong to one
/// wrapped sentence (ported from TranslatorX's `group_translation_items`).
pub fn group_translation_items(mut items: Vec<OcrItem>) -> Vec<OcrItem> {
    if items.len() < 2 {
        return items;
    }
    items.sort_by(|a, b| {
        let (_, ay, _, _) = item_rect(a);
        let (_, by, _, _) = item_rect(b);
        ay.partial_cmp(&by).unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut heights: Vec<f32> = items
        .iter()
        .map(|it| {
            let (_, y1, _, y2) = item_rect(it);
            (y2 - y1).max(1.0)
        })
        .collect();
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_h = heights[heights.len() / 2];

    let mut result = Vec::new();
    let mut group: Vec<OcrItem> = Vec::new();

    let flush = |group: &mut Vec<OcrItem>, out: &mut Vec<OcrItem>| {
        if group.is_empty() {
            return;
        }
        if group.len() == 1 {
            out.push(group.remove(0));
            return;
        }
        let mut left = f32::MAX;
        let mut top = f32::MAX;
        let mut right = f32::MIN;
        let mut bottom = f32::MIN;
        let mut min_conf = 1.0f32;
        let mut texts = Vec::with_capacity(group.len());
        let mut contains_cjk = false;

        for item in group.drain(..) {
            let (x1, y1, x2, y2) = item_rect(&item);
            left = left.min(x1);
            top = top.min(y1);
            right = right.max(x2);
            bottom = bottom.max(y2);
            min_conf = min_conf.min(item.confidence);
            if item.text.chars().any(|c| ('\u{2e80}'..='\u{9fff}').contains(&c)) {
                contains_cjk = true;
            }
            texts.push(item.text.trim().to_string());
        }
        let sep = if contains_cjk { "" } else { " " };
        out.push(OcrItem {
            box_points: [
                Point { x: left, y: top },
                Point { x: right, y: top },
                Point { x: right, y: bottom },
                Point { x: left, y: bottom },
            ],
            text: texts.join(sep),
            translation: String::new(),
            confidence: min_conf,
        });
    };

    for item in items {
        if let Some(prev) = group.last() {
            let (px1, _, px2, py2) = item_rect(prev);
            let (x1, y1, x2, _) = item_rect(&item);
            let vertical_gap = y1 - py2;
            let close_lines = vertical_gap <= (median_h * 0.75).max(10.0);
            let prev_center = (px1 + px2) * 0.5;
            let curr_center = (x1 + x2) * 0.5;
            let centered = (curr_center - prev_center).abs() <= (median_h * 1.5).max((px2 - px1) * 0.35);
            let left_aligned = (px1 - x1).abs() <= (median_h * 0.8).max(10.0);
            let continuation = is_continuation(&prev.text, &item.text);

            if close_lines && continuation && (centered || left_aligned) {
                group.push(item);
                continue;
            }
        }
        flush(&mut group, &mut result);
        group.push(item);
    }
    flush(&mut group, &mut result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_box_scale_inverts_scale() {
        let pts = [
            Point { x: 10.0, y: 20.0 },
            Point { x: 110.0, y: 20.0 },
            Point { x: 110.0, y: 60.0 },
            Point { x: 10.0, y: 60.0 },
        ];
        let out = restore_box_scale(pts, 0.5);
        assert_eq!(out[0].x, 20.0);
        assert_eq!(out[0].y, 40.0);
        assert_eq!(out[2].x, 220.0);
        assert_eq!(out[2].y, 120.0);
    }
}
