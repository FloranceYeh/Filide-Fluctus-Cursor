//! Lightweight, dependency-free Markdown parser and MD3 renderer for release notes.
//!
//! Supports headings (`#`–`####`), paragraphs, bullet and ordered lists (with nesting),
//! block quotes, fenced code blocks, horizontal rules, inline emphasis/strong/strikethrough/code,
//! `[label](url)` links, and GitHub auto-linked URLs (with compact labels for PR/Issue/Compare URLs).

use std::ops::Range;

use eframe::egui::text::{CCursor, LayoutJob, TextFormat};
use eframe::egui::{self, CornerRadius, FontFamily, FontId, Margin, Sense, Stroke};

use crate::md3_theme::{semibold_family, Md3Tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListMarker {
    Bullet,
    Ordered(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MdBlock {
    Heading {
        level: u8,
        inlines: Vec<MdInline>,
    },
    Paragraph(Vec<MdInline>),
    ListItem {
        indent: usize,
        marker: ListMarker,
        inlines: Vec<MdInline>,
    },
    Quote(Vec<MdBlock>),
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    HorizontalRule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MdInline {
    Text(String),
    Strong(Vec<MdInline>),
    Emphasis(Vec<MdInline>),
    Strikethrough(Vec<MdInline>),
    Code(String),
    Link { label: String, url: String },
}

#[derive(Debug, Clone, Copy)]
struct InlineStyle {
    size: f32,
    color: egui::Color32,
    strong: bool,
    italic: bool,
    strikethrough: bool,
}

/// Parses a Markdown document into block-level AST nodes.
pub(crate) fn parse_markdown(input: &str) -> Vec<MdBlock> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if let Some((fence_char, fence_len, lang)) = parse_fence_open(line) {
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if is_fence_close(lines[i], fence_char, fence_len) {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(MdBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        if is_horizontal_rule(trimmed) {
            blocks.push(MdBlock::HorizontalRule);
            i += 1;
            continue;
        }

        if let Some((level, text)) = parse_heading(trimmed) {
            blocks.push(MdBlock::Heading {
                level,
                inlines: parse_inlines(text),
            });
            i += 1;
            continue;
        }

        if let Some(first_quote) = strip_quote_prefix(line) {
            let mut quote_lines = vec![first_quote];
            i += 1;
            while i < lines.len() {
                if let Some(next_quote) = strip_quote_prefix(lines[i]) {
                    quote_lines.push(next_quote);
                    i += 1;
                } else {
                    break;
                }
            }
            let inner = parse_markdown(&quote_lines.join("\n"));
            blocks.push(MdBlock::Quote(inner));
            continue;
        }

        if let Some((indent, marker, text)) = parse_list_item(line) {
            blocks.push(MdBlock::ListItem {
                indent,
                marker,
                inlines: parse_inlines(text),
            });
            i += 1;
            continue;
        }

        let mut para_lines = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next = lines[i];
            let next_trimmed = next.trim();
            if next_trimmed.is_empty()
                || parse_fence_open(next).is_some()
                || is_horizontal_rule(next_trimmed)
                || parse_heading(next_trimmed).is_some()
                || strip_quote_prefix(next).is_some()
                || parse_list_item(next).is_some()
            {
                break;
            }
            para_lines.push(next_trimmed);
            i += 1;
        }
        blocks.push(MdBlock::Paragraph(parse_inlines(&para_lines.join(" "))));
    }

    blocks
}

fn parse_fence_open(line: &str) -> Option<(char, usize, Option<String>)> {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    let ch = chars.next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == ch).count();
    if count < 3 {
        return None;
    }
    let rest = trimmed[count * ch.len_utf8()..].trim();
    if ch == '`' && rest.contains('`') {
        return None;
    }
    let lang = rest
        .split_whitespace()
        .next()
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    Some((ch, count, lang))
}

fn is_fence_close(line: &str, fence_char: char, min_len: usize) -> bool {
    let trimmed = line.trim_start();
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count * fence_char.len_utf8()..].trim().is_empty()
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let mut rule_char: Option<char> = None;
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if !matches!(ch, '-' | '*' | '_') {
            return false;
        }
        match rule_char {
            None => rule_char = Some(ch),
            Some(prev) if prev != ch => return false,
            Some(_) => {}
        }
        count += 1;
    }
    count >= 3
}

fn parse_heading(trimmed: &str) -> Option<(u8, &str)> {
    let level = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &trimmed[level..];
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let mut text = rest.trim();
    // Strip optional closing ATX hashes preceded by whitespace.
    let no_trail_hashes = text.trim_end_matches('#');
    if no_trail_hashes.len() < text.len()
        && (no_trail_hashes.is_empty() || no_trail_hashes.ends_with([' ', '\t']))
    {
        text = no_trail_hashes.trim_end();
    }
    Some((level.min(4) as u8, text))
}

fn strip_quote_prefix(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn parse_list_item(line: &str) -> Option<(usize, ListMarker, &str)> {
    let mut spaces = 0usize;
    let mut byte_idx = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => {
                spaces += 1;
                byte_idx += 1;
            }
            '\t' => {
                spaces += 2;
                byte_idx += 1;
            }
            _ => break,
        }
    }
    let rest = &line[byte_idx..];
    let indent = (spaces / 2).min(4);

    if let Some(after) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        return Some((indent, ListMarker::Bullet, after.trim()));
    }

    let digit_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len > 0 && digit_len <= 9 {
        let after_digits = &rest[digit_len..];
        if let Some(after) = after_digits
            .strip_prefix(". ")
            .or_else(|| after_digits.strip_prefix(") "))
        {
            if let Ok(num) = rest[..digit_len].parse::<u32>() {
                return Some((indent, ListMarker::Ordered(num), after.trim()));
            }
        }
    }

    None
}

/// Parses inline Markdown spans including code, links, auto-links, strong, emphasis, and strikethrough.
pub(crate) fn parse_inlines(input: &str) -> Vec<MdInline> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut i = 0usize;
    let bytes = input.as_bytes();

    while i < input.len() {
        let Some(ch) = input[i..].chars().next() else {
            break;
        };

        // Backslash escapes for common Markdown punctuation.
        if ch == '\\' && i + 1 < input.len() {
            if let Some(next_ch) = input[i + 1..].chars().next() {
                if matches!(
                    next_ch,
                    '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '~' | '#'
                ) {
                    buf.push(next_ch);
                    i += 1 + next_ch.len_utf8();
                    continue;
                }
            }
        }

        // Inline code span.
        if ch == '`' {
            let tick_len = input[i..].bytes().take_while(|&b| b == b'`').count();
            let search_start = i + tick_len;
            if let Some(code_end) = find_closing_backticks(input, search_start, tick_len) {
                flush_text(&mut out, &mut buf);
                let raw_code = &input[search_start..code_end];
                out.push(MdInline::Code(raw_code.to_owned()));
                i = code_end + tick_len;
                continue;
            }
        }

        // Explicit Markdown link: [label](url).
        if ch == '[' {
            if let Some((label, url, next_i)) = parse_md_link(input, i) {
                flush_text(&mut out, &mut buf);
                if is_safe_markdown_url(&url) {
                    out.push(MdInline::Link { label, url });
                } else {
                    out.push(MdInline::Text(label));
                }
                i = next_i;
                continue;
            }
        }

        // Bare https:// or http:// URL auto-linking.
        if input[i..].starts_with("https://") || input[i..].starts_with("http://") {
            let prev_is_word = i > 0
                && input[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|p| p.is_ascii_alphanumeric());
            if !prev_is_word {
                let (url, consumed) = consume_bare_url(&input[i..]);
                if is_safe_markdown_url(url) {
                    flush_text(&mut out, &mut buf);
                    let label = compact_url_label(url);
                    out.push(MdInline::Link {
                        label,
                        url: url.to_owned(),
                    });
                    i += consumed;
                    continue;
                }
            }
        }

        // Strong: **...** or __...__.
        if input[i..].starts_with("**") {
            if let Some(end) = find_delimited(input, i + 2, "**") {
                if end > i + 2 {
                    flush_text(&mut out, &mut buf);
                    out.push(MdInline::Strong(parse_inlines(&input[i + 2..end])));
                    i = end + 2;
                    continue;
                }
            }
        }
        if input[i..].starts_with("__") && !is_word_char_before(input, i) {
            if let Some(end) = find_delimited_word_boundary(input, i + 2, "__") {
                if end > i + 2 {
                    flush_text(&mut out, &mut buf);
                    out.push(MdInline::Strong(parse_inlines(&input[i + 2..end])));
                    i = end + 2;
                    continue;
                }
            }
        }

        // Strikethrough: ~~...~~.
        if input[i..].starts_with("~~") {
            if let Some(end) = find_delimited(input, i + 2, "~~") {
                if end > i + 2 {
                    flush_text(&mut out, &mut buf);
                    out.push(MdInline::Strikethrough(parse_inlines(&input[i + 2..end])));
                    i = end + 2;
                    continue;
                }
            }
        }

        // Emphasis: *...*.
        if ch == '*' && bytes.get(i + 1) != Some(&b'*') {
            let next_is_space = input[i + 1..]
                .chars()
                .next()
                .map_or(true, char::is_whitespace);
            if !next_is_space {
                if let Some(end) = find_single_asterisk_close(input, i + 1) {
                    flush_text(&mut out, &mut buf);
                    out.push(MdInline::Emphasis(parse_inlines(&input[i + 1..end])));
                    i = end + 1;
                    continue;
                }
            }
        }

        buf.push(ch);
        i += ch.len_utf8();
    }

    flush_text(&mut out, &mut buf);
    merge_adjacent_text(out)
}

fn flush_text(out: &mut Vec<MdInline>, buf: &mut String) {
    if !buf.is_empty() {
        out.push(MdInline::Text(std::mem::take(buf)));
    }
}

fn merge_adjacent_text(items: Vec<MdInline>) -> Vec<MdInline> {
    let mut merged: Vec<MdInline> = Vec::with_capacity(items.len());
    for item in items {
        match (merged.last_mut(), item) {
            (Some(MdInline::Text(prev)), MdInline::Text(next)) => prev.push_str(&next),
            (_, other) => merged.push(other),
        }
    }
    merged
}

fn find_closing_backticks(input: &str, start: usize, tick_len: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if run == tick_len {
                return Some(i);
            }
            i += run;
        } else {
            i += 1;
        }
    }
    None
}

fn find_delimited(input: &str, start: usize, delim: &str) -> Option<usize> {
    let mut i = start;
    while i < input.len() {
        let rest = &input[i..];
        if rest.starts_with('\\') && i + 1 < input.len() {
            let next_len = rest.chars().nth(1).map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }
        if rest.starts_with(delim) {
            return Some(i);
        }
        let step = rest.chars().next().map_or(1, char::len_utf8);
        i += step;
    }
    None
}

fn is_word_char_before(input: &str, idx: usize) -> bool {
    input[..idx]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric())
}

fn is_word_char_after(input: &str, idx: usize) -> bool {
    input[idx..]
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric())
}

fn find_delimited_word_boundary(input: &str, start: usize, delim: &str) -> Option<usize> {
    let mut i = start;
    while i < input.len() {
        let rest = &input[i..];
        if rest.starts_with(delim) && !is_word_char_after(input, i + delim.len()) {
            return Some(i);
        }
        let step = rest.chars().next().map_or(1, char::len_utf8);
        i += step;
    }
    None
}

fn find_single_asterisk_close(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        let ch = input[i..].chars().next()?;
        if ch == '\\' && i + 1 < input.len() {
            let next_len = input[i + 1..].chars().next().map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }
        if ch == '`' {
            let tick_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(code_end) = find_closing_backticks(input, i + tick_len, tick_len) {
                i = code_end + tick_len;
                continue;
            }
        }
        if ch == '*' {
            let prev_is_space = input[..i]
                .chars()
                .next_back()
                .map_or(true, char::is_whitespace);
            let is_double = bytes.get(i + 1) == Some(&b'*');
            if !prev_is_space && !is_double && i > start {
                return Some(i);
            }
            if is_double {
                i += 2;
                continue;
            }
        }
        i += ch.len_utf8();
    }
    None
}

fn parse_md_link(input: &str, start: usize) -> Option<(String, String, usize)> {
    let close_bracket = find_closing_bracket(input, start + 1)?;
    let after_bracket = close_bracket + 1;
    if !input[after_bracket..].starts_with('(') {
        return None;
    }
    let url_start = after_bracket + 1;
    let mut depth = 0usize;
    let mut i = url_start;
    while i < input.len() {
        let ch = input[i..].chars().next()?;
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    let label = input[start + 1..close_bracket].trim();
                    let url = input[url_start..i].trim();
                    if label.is_empty() || url.is_empty() {
                        return None;
                    }
                    return Some((label.to_owned(), url.to_owned(), i + 1));
                }
                depth -= 1;
            }
            _ => {}
        }
        i += ch.len_utf8();
    }
    None
}

fn find_closing_bracket(input: &str, start: usize) -> Option<usize> {
    let mut i = start;
    while i < input.len() {
        let ch = input[i..].chars().next()?;
        if ch == '\\' && i + 1 < input.len() {
            let next_len = input[i + 1..].chars().next().map_or(1, char::len_utf8);
            i += 1 + next_len;
            continue;
        }
        if ch == ']' {
            return Some(i);
        }
        if ch == '\n' {
            return None;
        }
        i += ch.len_utf8();
    }
    None
}

fn consume_bare_url(slice: &str) -> (&str, usize) {
    let raw_end = slice
        .find(|c: char| {
            c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '，' | '。' | '；' | '）')
        })
        .unwrap_or(slice.len());
    let mut end = raw_end;
    while end > 0 {
        let prefix = &slice[..end];
        let Some(last) = prefix.chars().next_back() else {
            break;
        };
        let strip_punct = matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | ']');
        let strip_unbalanced_paren = last == ')'
            && prefix.chars().filter(|&c| c == ')').count()
                > prefix.chars().filter(|&c| c == '(').count();
        if strip_punct || strip_unbalanced_paren {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    (&slice[..end], end)
}

/// Only allows `http://` and `https://` URLs with no whitespace or control characters.
pub(crate) fn is_safe_markdown_url(url: &str) -> bool {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return false;
    }
    let after_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or("");
    !after_scheme.is_empty() && !trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Shortens common GitHub PR, Issue, and Compare URLs for cleaner display while
/// keeping the full URL intact as the tooltip and click target.
fn compact_url_label(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() == 4 {
            if matches!(parts[2], "pull" | "issues")
                && !parts[3].is_empty()
                && parts[3].bytes().all(|b| b.is_ascii_digit())
            {
                return format!("#{}", parts[3]);
            }
            if parts[2] == "compare" && !parts[3].is_empty() {
                return parts[3].to_owned();
            }
        }
    }
    url.to_owned()
}

/// Renders Markdown release notes using `Md3Tokens` within a finite `max_width`.
pub(crate) fn render_markdown(ui: &mut egui::Ui, source: &str, max_width: f32, tokens: Md3Tokens) {
    let max_w = max_width.max(120.0);
    let blocks = parse_markdown(source);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        render_blocks(ui, &blocks, max_w, tokens);
    });
}

fn render_blocks(ui: &mut egui::Ui, blocks: &[MdBlock], max_w: f32, tokens: Md3Tokens) {
    for (idx, block) in blocks.iter().enumerate() {
        match block {
            MdBlock::Heading { level, inlines } => {
                if idx > 0 {
                    ui.add_space(4.0);
                }
                let (size, color) = match level {
                    1 => (14.5, tokens.on_surface),
                    2 => (13.0, tokens.primary),
                    _ => (12.0, tokens.on_surface),
                };
                render_inline_block(
                    ui,
                    inlines,
                    max_w,
                    InlineStyle {
                        size,
                        color,
                        strong: true,
                        italic: false,
                        strikethrough: false,
                    },
                    tokens,
                );
            }
            MdBlock::Paragraph(inlines) => {
                render_inline_block(
                    ui,
                    inlines,
                    max_w,
                    InlineStyle {
                        size: 11.5,
                        color: tokens.on_surface_variant,
                        strong: false,
                        italic: false,
                        strikethrough: false,
                    },
                    tokens,
                );
            }
            MdBlock::ListItem {
                indent,
                marker,
                inlines,
            } => {
                let indent_px = (*indent as f32) * 14.0;
                let (marker_text, marker_color, marker_w) = match marker {
                    ListMarker::Bullet => {
                        let color = if *indent == 0 {
                            tokens.primary
                        } else {
                            tokens.on_surface_variant
                        };
                        ("•".to_owned(), color, 12.0_f32)
                    }
                    ListMarker::Ordered(n) => {
                        (format!("{n}."), tokens.on_surface_variant, 18.0_f32)
                    }
                };
                let text_w = (max_w - indent_px - marker_w - 4.0).max(80.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if indent_px > 0.0 {
                        ui.add_space(indent_px);
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(marker_w, 16.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(marker_text)
                                    .size(11.5)
                                    .family(semibold_family())
                                    .color(marker_color),
                            );
                        },
                    );
                    ui.add_space(4.0);
                    render_inline_block(
                        ui,
                        inlines,
                        text_w,
                        InlineStyle {
                            size: 11.5,
                            color: tokens.on_surface_variant,
                            strong: false,
                            italic: false,
                            strikethrough: false,
                        },
                        tokens,
                    );
                });
            }
            MdBlock::Quote(inner) => {
                let quote_w = (max_w - 18.0).max(96.0);
                let frame = egui::Frame::new()
                    .fill(tokens.surface_container)
                    .corner_radius(CornerRadius {
                        nw: 2,
                        ne: 8,
                        sw: 2,
                        se: 8,
                    })
                    .inner_margin(Margin {
                        left: 10,
                        right: 8,
                        top: 6,
                        bottom: 6,
                    })
                    .show(ui, |ui| {
                        ui.set_width(quote_w);
                        ui.set_max_width(quote_w);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            render_blocks(ui, inner, quote_w, tokens);
                        });
                    });
                let rect = frame.response.rect;
                let bar_rect =
                    egui::Rect::from_min_max(rect.min, egui::pos2(rect.min.x + 3.0, rect.max.y));
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(1), tokens.primary);
            }
            MdBlock::CodeBlock { lang, code } => {
                let code_w = (max_w - 18.0).max(96.0);
                egui::Frame::new()
                    .fill(tokens.surface_container_high)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(code_w);
                        ui.set_max_width(code_w);
                        if let Some(language) = lang.as_deref() {
                            ui.label(
                                egui::RichText::new(language)
                                    .size(9.5)
                                    .family(semibold_family())
                                    .color(tokens.on_surface_variant),
                            );
                            ui.add_space(2.0);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(code)
                                    .font(FontId::monospace(10.5))
                                    .color(tokens.on_surface),
                            )
                            .wrap(),
                        );
                    });
            }
            MdBlock::HorizontalRule => {
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(2.0);
            }
        }
    }
}

fn render_inline_block(
    ui: &mut egui::Ui,
    inlines: &[MdInline],
    max_width: f32,
    base: InlineStyle,
    tokens: Md3Tokens,
) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_width.max(80.0);
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    let mut char_count = 0usize;
    append_inlines(&mut job, inlines, base, tokens, &mut links, &mut char_count);

    if job.text.is_empty() {
        return;
    }

    let galley = ui.painter().layout_job(job);
    let sense = if links.is_empty() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(galley.size(), sense);
    ui.painter().galley(rect.min, galley.clone(), base.color);

    if links.is_empty() {
        return;
    }

    let hovered_url = resp
        .hover_pos()
        .and_then(|pos| hit_test_link(&galley, rect, pos, &links));
    if let Some(url) = hovered_url {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
        }
        resp.on_hover_text(url);
    }
}

fn append_inlines(
    job: &mut LayoutJob,
    inlines: &[MdInline],
    style: InlineStyle,
    tokens: Md3Tokens,
    links: &mut Vec<(Range<usize>, String)>,
    char_count: &mut usize,
) {
    for inline in inlines {
        match inline {
            MdInline::Text(text) => {
                let format = make_text_format(style, None, false, false);
                job.append(text, 0.0, format);
                *char_count += text.chars().count();
            }
            MdInline::Strong(children) => {
                let next = InlineStyle {
                    strong: true,
                    color: if style.strong {
                        style.color
                    } else {
                        tokens.on_surface
                    },
                    ..style
                };
                append_inlines(job, children, next, tokens, links, char_count);
            }
            MdInline::Emphasis(children) => {
                let next = InlineStyle {
                    italic: true,
                    ..style
                };
                append_inlines(job, children, next, tokens, links, char_count);
            }
            MdInline::Strikethrough(children) => {
                let next = InlineStyle {
                    strikethrough: true,
                    ..style
                };
                append_inlines(job, children, next, tokens, links, char_count);
            }
            MdInline::Code(code) => {
                let code_style = InlineStyle {
                    size: (style.size - 0.5).max(10.0),
                    color: tokens.on_surface,
                    strong: false,
                    italic: false,
                    strikethrough: style.strikethrough,
                };
                let format =
                    make_text_format(code_style, Some(tokens.surface_container_high), true, false);
                job.append(code, 0.0, format);
                *char_count += code.chars().count();
            }
            MdInline::Link { label, url } => {
                let start = *char_count;
                let link_style = InlineStyle {
                    color: tokens.primary,
                    ..style
                };
                let format = make_text_format(link_style, None, false, true);
                job.append(label, 0.0, format);
                *char_count += label.chars().count();
                links.push((start..*char_count, url.clone()));
            }
        }
    }
}

fn make_text_format(
    style: InlineStyle,
    background: Option<egui::Color32>,
    monospace: bool,
    underline: bool,
) -> TextFormat {
    let family = if monospace {
        FontFamily::Monospace
    } else if style.strong {
        semibold_family()
    } else {
        FontFamily::Proportional
    };
    TextFormat {
        font_id: FontId::new(style.size, family),
        color: style.color,
        background: background.unwrap_or(egui::Color32::TRANSPARENT),
        italics: style.italic,
        underline: if underline {
            Stroke::new(1.0_f32, style.color)
        } else {
            Stroke::NONE
        },
        strikethrough: if style.strikethrough {
            Stroke::new(1.0_f32, style.color)
        } else {
            Stroke::NONE
        },
        ..Default::default()
    }
}

fn hit_test_link<'a>(
    galley: &egui::Galley,
    rect: egui::Rect,
    pos: egui::Pos2,
    links: &'a [(Range<usize>, String)],
) -> Option<&'a str> {
    if !rect.contains(pos) {
        return None;
    }
    let local = pos - rect.min;
    // Reject hits in empty vertical whitespace outside actual laid-out text rows.
    let in_row = galley.rows.iter().any(|row| {
        local.y >= row.rect.top() && local.y <= row.rect.bottom() && local.x <= row.rect.right()
    });
    if !in_row {
        return None;
    }
    let cursor = galley.cursor_from_pos(local);
    let idx = cursor.ccursor.index;
    for (range, url) in links {
        if range.contains(&idx) {
            return Some(url.as_str());
        }
        // Handle clicks on the trailing half of a link's final character.
        if idx == range.end && range.end > range.start {
            let end_cursor = galley.from_ccursor(CCursor::new(range.end));
            let end_pos = galley.pos_from_cursor(&end_cursor);
            if local.y >= end_pos.top()
                && local.y <= end_pos.bottom()
                && local.x <= end_pos.right() + 2.0
            {
                return Some(url.as_str());
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "tests/markdown.rs"]
mod tests;
