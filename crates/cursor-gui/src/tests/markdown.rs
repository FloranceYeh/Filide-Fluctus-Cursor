use super::*;
use crate::md3_theme::{install_filide_font, Md3Tokens};
use cursor_core::ThemeVariant;

#[test]
fn parses_github_release_notes_blocks_and_smart_links() {
    let notes = "\
## What's Changed
* chore(release): bump version to v2.2.1 by @FloranceYeh in https://github.com/FloranceYeh/Filide-Fluctus-Cursor/pull/53
* fix(gui): 修复社区市场预览图缓存问题 by @linnin233 in https://github.com/FloranceYeh/Filide-Fluctus-Cursor/pull/60

**Full Changelog**: https://github.com/FloranceYeh/Filide-Fluctus-Cursor/compare/v2.2.1...v2.3.0";

    let blocks = parse_markdown(notes);
    assert_eq!(blocks.len(), 4);

    assert_eq!(
        blocks[0],
        MdBlock::Heading {
            level: 2,
            inlines: vec![MdInline::Text("What's Changed".to_owned())],
        }
    );
    assert_eq!(
        blocks[2],
        MdBlock::ListItem {
            indent: 0,
            marker: ListMarker::Bullet,
            inlines: vec![
                MdInline::Text("fix(gui): 修复社区市场预览图缓存问题 by @linnin233 in ".to_owned()),
                MdInline::Link {
                    label: "#60".to_owned(),
                    url: "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/pull/60".to_owned(),
                },
            ],
        }
    );
    assert_eq!(
        blocks[3],
        MdBlock::Paragraph(vec![
            MdInline::Strong(vec![MdInline::Text("Full Changelog".to_owned())]),
            MdInline::Text(": ".to_owned()),
            MdInline::Link {
                label: "v2.2.1...v2.3.0".to_owned(),
                url: "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/compare/v2.2.1...v2.3.0"
                    .to_owned(),
            },
        ])
    );
}

#[test]
fn parses_inline_formatting_code_and_rejects_unsafe_links() {
    let inlines = parse_inlines(
        "包含 **加粗**、*斜体*、~~删除~~、`**code**`、foo_bar_baz、[文档](https://example.com/docs) 与 [危险](javascript:alert(1))",
    );
    assert!(inlines.contains(&MdInline::Strong(vec![MdInline::Text("加粗".to_owned())])));
    assert!(inlines.contains(&MdInline::Emphasis(vec![MdInline::Text("斜体".to_owned())])));
    assert!(
        inlines.contains(&MdInline::Strikethrough(vec![MdInline::Text(
            "删除".to_owned()
        )]))
    );
    assert!(inlines.contains(&MdInline::Code("**code**".to_owned())));
    assert!(inlines
        .iter()
        .any(|item| matches!(item, MdInline::Text(t) if t.contains("foo_bar_baz"))));
    assert!(inlines
        .iter()
        .any(|item| matches!(item, MdInline::Text(t) if t.contains("危险"))));
    assert!(inlines.contains(&MdInline::Link {
        label: "文档".to_owned(),
        url: "https://example.com/docs".to_owned(),
    }));
    assert!(!inlines.iter().any(|item| matches!(
        item,
        MdInline::Link { url, .. } if url.starts_with("javascript:")
    )));
    assert!(!is_safe_markdown_url("file:///C:/Windows/System32"));
    assert!(!is_safe_markdown_url("https://bad url.example"));
    assert!(is_safe_markdown_url("https://github.com/FloranceYeh"));
}

#[test]
fn parses_nested_lists_quotes_code_blocks_and_rules() {
    let md = "\
> 引用说明
> 第二行

- 一级条目
  - 二级条目
1. 第一步
2. 第二步

---

```rust
fn main() {}
```";

    let blocks = parse_markdown(md);
    assert!(matches!(&blocks[0], MdBlock::Quote(inner) if inner.len() == 1));
    assert!(matches!(
        &blocks[1],
        MdBlock::ListItem {
            indent: 0,
            marker: ListMarker::Bullet,
            ..
        }
    ));
    assert!(matches!(
        &blocks[2],
        MdBlock::ListItem {
            indent: 1,
            marker: ListMarker::Bullet,
            ..
        }
    ));
    assert!(matches!(
        &blocks[3],
        MdBlock::ListItem {
            indent: 0,
            marker: ListMarker::Ordered(1),
            ..
        }
    ));
    assert!(matches!(blocks[5], MdBlock::HorizontalRule));
    assert_eq!(
        blocks[6],
        MdBlock::CodeBlock {
            lang: Some("rust".to_owned()),
            code: "fn main() {}".to_owned(),
        }
    );
}

#[test]
fn renders_markdown_in_scroll_area_across_themes_and_widths_without_panic() {
    let sample = "\
# 主标题
## What's Changed
### 子标题
> 这是一段 **重要** 提示，详情见 [Release 页面](https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases)。

- 支持 `**行内代码**` 与 *斜体*、~~废弃项~~
  - 嵌套条目与裸链接 https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues/64
1. 第一项
2. 第二项

---

```toml
version = \"2.3.0\"
```";

    let ctx = egui::Context::default();
    install_filide_font(&ctx);

    for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
        let tokens = Md3Tokens::for_theme(theme, [5, 150, 105]);
        for width in [180.0_f32, 480.0_f32] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width + 40.0, 420.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .show(ui, |ui| {
                            render_markdown(ui, sample, width, tokens);
                        });
                });
            });
        }
    }
}
