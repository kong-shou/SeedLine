use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub link: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdSpan {
    pub text: String,
    pub style: InlineStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListMarker {
    Bullet,
    Number(u64),
    TaskUnchecked,
    TaskChecked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Heading {
        level: u8,
        spans: Vec<MdSpan>,
    },
    Paragraph {
        spans: Vec<MdSpan>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    BlockQuote {
        blocks: Vec<MdBlock>,
    },
    ListItem {
        depth: usize,
        marker: ListMarker,
        spans: Vec<MdSpan>,
    },
    ThematicBreak,
    Table {
        headers: Vec<Vec<MdSpan>>,
        rows: Vec<Vec<Vec<MdSpan>>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MarkdownDocument {
    pub blocks: Vec<MdBlock>,
}

/// Flattens a slice of styled inline spans into a single UTF-8 string plus UTF-16 code-unit
/// ranges `(start_utf16, len_utf16, style)` suitable for DirectWrite `IDWriteTextLayout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlattenedRichText {
    pub text: String,
    pub ranges: Vec<(u32, u32, InlineStyle)>,
}

pub fn flatten_spans(spans: &[MdSpan]) -> FlattenedRichText {
    let mut text = String::new();
    let mut ranges = Vec::with_capacity(spans.len());
    let mut cursor_utf16: u32 = 0;

    for span in spans {
        if span.text.is_empty() {
            continue;
        }
        let len_utf16 = span.text.encode_utf16().count() as u32;
        if len_utf16 == 0 {
            continue;
        }
        text.push_str(&span.text);
        ranges.push((cursor_utf16, len_utf16, span.style));
        cursor_utf16 = cursor_utf16.saturating_add(len_utf16);
    }

    FlattenedRichText { text, ranges }
}

fn heading_level_to_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn push_span(spans: &mut Vec<MdSpan>, text: &str, style: InlineStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = spans.last_mut() {
        if last.style == style {
            last.text.push_str(text);
            return;
        }
    }
    spans.push(MdSpan {
        text: text.to_string(),
        style,
    });
}

#[derive(Debug, Clone)]
struct ListState {
    next_number: Option<u64>,
}

#[derive(Debug, Clone)]
struct ActiveItem {
    depth: usize,
    marker: ListMarker,
    flushed: bool,
}

#[derive(Debug, Clone, Default)]
struct TableBuilder {
    headers: Vec<Vec<MdSpan>>,
    rows: Vec<Vec<Vec<MdSpan>>>,
    current_row: Vec<Vec<MdSpan>>,
    in_head: bool,
    in_cell: bool,
}

/// Parses a Markdown snippet (typically the first N lines of `README.md`) into a compact
/// block + inline AST ready for native Direct2D + DirectWrite rendering.
pub fn parse_markdown(input: &str) -> MarkdownDocument {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(input, options);

    // Stack of block containers: index 0 is the root document; nested entries are active blockquotes.
    let mut containers: Vec<Vec<MdBlock>> = vec![Vec::new()];
    let mut style = InlineStyle::default();
    let mut bold_depth: usize = 0;
    let mut italic_depth: usize = 0;
    let mut strike_depth: usize = 0;
    let mut link_depth: usize = 0;

    let mut current_spans: Vec<MdSpan> = Vec::new();
    let mut heading_level: Option<u8> = None;
    let mut in_paragraph = false;
    let mut in_code_block = false;
    let mut code_language: Option<String> = None;
    let mut code_buf = String::new();

    let mut list_stack: Vec<ListState> = Vec::new();
    let mut item_stack: Vec<ActiveItem> = Vec::new();
    let mut table_builder: Option<TableBuilder> = None;

    let emit_block = |containers: &mut Vec<Vec<MdBlock>>, block: MdBlock| {
        if let Some(top) = containers.last_mut() {
            top.push(block);
        }
    };

    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    current_spans.clear();
                    heading_level = Some(heading_level_to_u8(level));
                }
                Tag::Paragraph => {
                    if let Some(item) = item_stack.last() {
                        if item.flushed {
                            current_spans.clear();
                            in_paragraph = true;
                        } else if !current_spans.is_empty() {
                            push_span(&mut current_spans, "\n", InlineStyle::default());
                        }
                    } else {
                        current_spans.clear();
                        in_paragraph = true;
                    }
                }
                Tag::BlockQuote(_) => {
                    // Flush any pending parent list item before nesting a blockquote
                    if let Some(item) = item_stack.last_mut() {
                        if !item.flushed && !current_spans.is_empty() {
                            let spans = std::mem::take(&mut current_spans);
                            emit_block(
                                &mut containers,
                                MdBlock::ListItem {
                                    depth: item.depth,
                                    marker: item.marker.clone(),
                                    spans,
                                },
                            );
                            item.flushed = true;
                        }
                    }
                    containers.push(Vec::new());
                }
                Tag::CodeBlock(kind) => {
                    if let Some(item) = item_stack.last_mut() {
                        if !item.flushed && !current_spans.is_empty() {
                            let spans = std::mem::take(&mut current_spans);
                            emit_block(
                                &mut containers,
                                MdBlock::ListItem {
                                    depth: item.depth,
                                    marker: item.marker.clone(),
                                    spans,
                                },
                            );
                            item.flushed = true;
                        }
                    }
                    in_code_block = true;
                    code_buf.clear();
                    code_language = match kind {
                        CodeBlockKind::Fenced(lang) => {
                            let trimmed = lang.trim();
                            if trimmed.is_empty() {
                                None
                            } else {
                                Some(
                                    trimmed
                                        .split_whitespace()
                                        .next()
                                        .unwrap_or(trimmed)
                                        .to_string(),
                                )
                            }
                        }
                        CodeBlockKind::Indented => None,
                    };
                }
                Tag::List(start_num) => {
                    // If entering a nested list inside a list item, flush the parent item's label first.
                    if let Some(item) = item_stack.last_mut() {
                        if !item.flushed && !current_spans.is_empty() {
                            let spans = std::mem::take(&mut current_spans);
                            emit_block(
                                &mut containers,
                                MdBlock::ListItem {
                                    depth: item.depth,
                                    marker: item.marker.clone(),
                                    spans,
                                },
                            );
                            item.flushed = true;
                        }
                    }
                    list_stack.push(ListState {
                        next_number: start_num,
                    });
                }
                Tag::Item => {
                    let depth = list_stack.len().saturating_sub(1);
                    let marker = match list_stack.last_mut() {
                        Some(state) => match state.next_number {
                            Some(n) => {
                                state.next_number = Some(n.saturating_add(1));
                                ListMarker::Number(n)
                            }
                            None => ListMarker::Bullet,
                        },
                        None => ListMarker::Bullet,
                    };
                    current_spans.clear();
                    item_stack.push(ActiveItem {
                        depth,
                        marker,
                        flushed: false,
                    });
                }
                Tag::Table(_) => {
                    table_builder = Some(TableBuilder::default());
                }
                Tag::TableHead => {
                    if let Some(tb) = table_builder.as_mut() {
                        tb.in_head = true;
                        tb.current_row.clear();
                    }
                }
                Tag::TableRow => {
                    if let Some(tb) = table_builder.as_mut() {
                        tb.in_head = false;
                        tb.current_row.clear();
                    }
                }
                Tag::TableCell => {
                    if let Some(tb) = table_builder.as_mut() {
                        tb.in_cell = true;
                    }
                    current_spans.clear();
                }
                Tag::Strong => {
                    bold_depth += 1;
                    style.bold = true;
                }
                Tag::Emphasis => {
                    italic_depth += 1;
                    style.italic = true;
                }
                Tag::Strikethrough => {
                    strike_depth += 1;
                    style.strikethrough = true;
                }
                Tag::Link { .. } => {
                    link_depth += 1;
                    style.link = true;
                }
                Tag::Image { .. } => {}
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Heading(_) => {
                    if let Some(level) = heading_level.take() {
                        let spans = std::mem::take(&mut current_spans);
                        if !spans.is_empty() {
                            emit_block(&mut containers, MdBlock::Heading { level, spans });
                        }
                    }
                }
                TagEnd::Paragraph => {
                    if in_paragraph {
                        in_paragraph = false;
                        let spans = std::mem::take(&mut current_spans);
                        if !spans.is_empty() {
                            emit_block(&mut containers, MdBlock::Paragraph { spans });
                        }
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if containers.len() > 1 {
                        if let Some(blocks) = containers.pop() {
                            if !blocks.is_empty() {
                                emit_block(&mut containers, MdBlock::BlockQuote { blocks });
                            }
                        }
                    }
                }
                TagEnd::CodeBlock => {
                    in_code_block = false;
                    let code = code_buf.trim_end_matches(['\r', '\n']).to_string();
                    code_buf.clear();
                    let language = code_language.take();
                    emit_block(&mut containers, MdBlock::CodeBlock { language, code });
                }
                TagEnd::List(_) => {
                    list_stack.pop();
                }
                TagEnd::Item => {
                    if let Some(item) = item_stack.pop() {
                        if !item.flushed {
                            let spans = std::mem::take(&mut current_spans);
                            if !spans.is_empty()
                                || matches!(
                                    item.marker,
                                    ListMarker::TaskChecked | ListMarker::TaskUnchecked
                                )
                            {
                                emit_block(
                                    &mut containers,
                                    MdBlock::ListItem {
                                        depth: item.depth,
                                        marker: item.marker,
                                        spans,
                                    },
                                );
                            }
                        }
                    }
                }
                TagEnd::TableCell => {
                    if let Some(tb) = table_builder.as_mut() {
                        tb.in_cell = false;
                        let cell_spans = std::mem::take(&mut current_spans);
                        tb.current_row.push(cell_spans);
                    }
                }
                TagEnd::TableHead => {
                    if let Some(tb) = table_builder.as_mut() {
                        tb.headers = std::mem::take(&mut tb.current_row);
                        tb.in_head = false;
                    }
                }
                TagEnd::TableRow => {
                    if let Some(tb) = table_builder.as_mut() {
                        let row = std::mem::take(&mut tb.current_row);
                        if !row.is_empty() {
                            tb.rows.push(row);
                        }
                    }
                }
                TagEnd::Table => {
                    if let Some(tb) = table_builder.take() {
                        if !tb.headers.is_empty() || !tb.rows.is_empty() {
                            emit_block(
                                &mut containers,
                                MdBlock::Table {
                                    headers: tb.headers,
                                    rows: tb.rows,
                                },
                            );
                        }
                    }
                }
                TagEnd::Strong => {
                    bold_depth = bold_depth.saturating_sub(1);
                    style.bold = bold_depth > 0;
                }
                TagEnd::Emphasis => {
                    italic_depth = italic_depth.saturating_sub(1);
                    style.italic = italic_depth > 0;
                }
                TagEnd::Strikethrough => {
                    strike_depth = strike_depth.saturating_sub(1);
                    style.strikethrough = strike_depth > 0;
                }
                TagEnd::Link => {
                    link_depth = link_depth.saturating_sub(1);
                    style.link = link_depth > 0;
                }
                _ => {}
            },
            Event::Text(t) => {
                if in_code_block {
                    code_buf.push_str(&t);
                } else {
                    push_span(&mut current_spans, &t, style);
                }
            }
            Event::Code(c) => {
                if in_code_block {
                    code_buf.push_str(&c);
                } else {
                    let mut code_style = style;
                    code_style.code = true;
                    push_span(&mut current_spans, &c, code_style);
                }
            }
            Event::SoftBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else {
                    push_span(&mut current_spans, " ", style);
                }
            }
            Event::HardBreak => {
                if in_code_block {
                    code_buf.push('\n');
                } else {
                    push_span(&mut current_spans, "\n", style);
                }
            }
            Event::Rule => {
                emit_block(&mut containers, MdBlock::ThematicBreak);
            }
            Event::TaskListMarker(checked) => {
                if let Some(item) = item_stack.last_mut() {
                    item.marker = if checked {
                        ListMarker::TaskChecked
                    } else {
                        ListMarker::TaskUnchecked
                    };
                }
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                let lower = html.trim().to_ascii_lowercase();
                if lower == "<br>" || lower == "<br/>" || lower == "<br />" {
                    if in_code_block {
                        code_buf.push('\n');
                    } else if heading_level.is_some()
                        || in_paragraph
                        || !item_stack.is_empty()
                        || table_builder.as_ref().is_some_and(|t| t.in_cell)
                    {
                        push_span(&mut current_spans, "\n", style);
                    }
                }
            }
            _ => {}
        }
    }

    // Collapse any unclosed blockquote container gracefully (e.g. from line truncation)
    while containers.len() > 1 {
        if let Some(blocks) = containers.pop() {
            if !blocks.is_empty() {
                emit_block(&mut containers, MdBlock::BlockQuote { blocks });
            }
        }
    }

    MarkdownDocument {
        blocks: containers.pop().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_inline_styles_code_and_links() {
        let md = "\
# SeedLine

## 核心特性

支持 **加粗**、*斜体*、~~删除线~~、`inline_code` 与 [GitHub 仓库](https://github.com/kong-shou/SeedLine)。

---
";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 4);

        assert!(matches!(
            &doc.blocks[0],
            MdBlock::Heading { level: 1, spans } if flatten_spans(spans).text == "SeedLine"
        ));
        assert!(matches!(
            &doc.blocks[1],
            MdBlock::Heading { level: 2, spans } if flatten_spans(spans).text == "核心特性"
        ));

        match &doc.blocks[2] {
            MdBlock::Paragraph { spans } => {
                assert!(spans.iter().any(|s| s.text == "加粗" && s.style.bold));
                assert!(spans.iter().any(|s| s.text == "斜体" && s.style.italic));
                assert!(spans
                    .iter()
                    .any(|s| s.text == "删除线" && s.style.strikethrough));
                assert!(spans
                    .iter()
                    .any(|s| s.text == "inline_code" && s.style.code));
                assert!(spans
                    .iter()
                    .any(|s| s.text == "GitHub 仓库" && s.style.link));

                // Verify UTF-16 range calculation for CJK + ASCII mixed text
                let flat = flatten_spans(spans);
                let total_utf16 = flat.text.encode_utf16().count() as u32;
                let last = flat.ranges.last().unwrap();
                assert_eq!(last.0 + last.1, total_utf16);
            }
            other => panic!("expected paragraph, got {other:?}"),
        }

        assert_eq!(doc.blocks[3], MdBlock::ThematicBreak);
    }

    #[test]
    fn parses_lists_tasklists_blockquote_codeblock_and_gfm_table() {
        let md = "\
- [x] 已完成任务
- [ ] 待办任务
  - 嵌套子项

1. 第一步
2. 第二步

> 引用提示：支持 **富文本**

```rust
fn main() {
    println!(\"hi\");
}
```

| 模块 | 状态 |
| --- | --- |
| Core | **稳定** |
| UI | `Direct2D` |
";
        let doc = parse_markdown(md);

        // 3 items from first list (2 tasks + 1 nested bullet), 2 ordered items, 1 blockquote, 1 codeblock, 1 table
        assert_eq!(doc.blocks.len(), 8);

        assert!(matches!(
            &doc.blocks[0],
            MdBlock::ListItem { depth: 0, marker: ListMarker::TaskChecked, spans }
            if flatten_spans(spans).text == "已完成任务"
        ));
        assert!(matches!(
            &doc.blocks[1],
            MdBlock::ListItem { depth: 0, marker: ListMarker::TaskUnchecked, spans }
            if flatten_spans(spans).text == "待办任务"
        ));
        assert!(matches!(
            &doc.blocks[2],
            MdBlock::ListItem { depth: 1, marker: ListMarker::Bullet, spans }
            if flatten_spans(spans).text == "嵌套子项"
        ));
        assert!(matches!(
            &doc.blocks[3],
            MdBlock::ListItem { depth: 0, marker: ListMarker::Number(1), .. }
        ));
        assert!(matches!(
            &doc.blocks[4],
            MdBlock::ListItem { depth: 0, marker: ListMarker::Number(2), .. }
        ));

        match &doc.blocks[5] {
            MdBlock::BlockQuote { blocks } => {
                assert_eq!(blocks.len(), 1);
                assert!(matches!(&blocks[0], MdBlock::Paragraph { .. }));
            }
            other => panic!("expected blockquote, got {other:?}"),
        }

        match &doc.blocks[6] {
            MdBlock::CodeBlock { language, code } => {
                assert_eq!(language.as_deref(), Some("rust"));
                assert!(code.contains("fn main()"));
            }
            other => panic!("expected code block, got {other:?}"),
        }

        match &doc.blocks[7] {
            MdBlock::Table { headers, rows } => {
                assert_eq!(headers.len(), 2);
                assert_eq!(flatten_spans(&headers[0]).text, "模块");
                assert_eq!(flatten_spans(&headers[1]).text, "状态");
                assert_eq!(rows.len(), 2);
                assert!(rows[0][1].iter().any(|s| s.text == "稳定" && s.style.bold));
                assert!(rows[1][1]
                    .iter()
                    .any(|s| s.text == "Direct2D" && s.style.code));
            }
            other => panic!("expected table, got {other:?}"),
        }
    }

    #[test]
    fn handles_truncated_unclosed_code_fence_gracefully() {
        let truncated = "# Title\n\n```toml\nname = \"seedline\"";
        let doc = parse_markdown(truncated);
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(
            &doc.blocks[1],
            MdBlock::CodeBlock { language: Some(lang), code }
            if lang == "toml" && code == "name = \"seedline\""
        ));
    }
}
