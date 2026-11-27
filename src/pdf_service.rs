use crate::models::PdfRequest;
use anyhow::Result;
use printpdf::*;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::io::BufWriter;

const PAGE_WIDTH_MM: f32 = 210.0;
const PAGE_HEIGHT_MM: f32 = 297.0;
const MARGIN_LEFT_MM: f32 = 20.0;
const MARGIN_RIGHT_MM: f32 = 20.0;
const MARGIN_TOP_MM: f32 = 24.0;
const MARGIN_BOTTOM_MM: f32 = 22.0;

#[derive(Debug, Clone)]
enum DocBlock {
    Heading { level: u8, text: String },
    Paragraph { text: String },
    Bullet { text: String, ordered_index: Option<usize> },
    Quote { text: String },
    CodeBlock { lang: String, code: String },
    Rule,
}

/// Converts Markdown text into a clean, multi-page pure-Rust PDF (`Vec<u8>`)
/// using `pulldown-cmark` and `printpdf` built-in Type-1 fonts (no external .ttf files needed).
pub fn generate_pdf(req: &PdfRequest) -> Result<Vec<u8>> {
    let title = req
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("AI Assistant Document");

    let blocks = parse_markdown_blocks(&req.markdown);

    let (doc, page1, layer1) = PdfDocument::new(
        title,
        Mm(PAGE_WIDTH_MM),
        Mm(PAGE_HEIGHT_MM),
        "Layer 1",
    );

    let font_regular = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let font_italic = doc.add_builtin_font(BuiltinFont::HelveticaOblique)?;
    let font_mono = doc.add_builtin_font(BuiltinFont::Courier)?;

    let mut current_layer = doc.get_page(page1).get_layer(layer1);
    let mut page_num: usize = 1;
    let mut y_mm: f32 = PAGE_HEIGHT_MM - MARGIN_TOP_MM;

    // Header banner on page 1
    draw_title_header(
        &current_layer,
        title,
        &font_bold,
        &font_regular,
        &mut y_mm,
    );

    let usable_width_mm = PAGE_WIDTH_MM - MARGIN_LEFT_MM - MARGIN_RIGHT_MM;

    let mut add_new_page = |doc_ref: &PdfDocumentReference, cur_layer: &mut PdfLayerReference, y: &mut f32, p_num: &mut usize| {
        draw_footer(cur_layer, *p_num, &font_regular);
        *p_num += 1;
        let (new_page, new_layer) = doc_ref.add_page(
            Mm(PAGE_WIDTH_MM),
            Mm(PAGE_HEIGHT_MM),
            "Layer 1",
        );
        *cur_layer = doc_ref.get_page(new_page).get_layer(new_layer);
        *y = PAGE_HEIGHT_MM - MARGIN_TOP_MM;
    };

    for block in blocks {
        match block {
            DocBlock::Heading { level, text } => {
                let (font_size, space_before, space_after) = match level {
                    1 => (16.5_f32, 4.5_f32, 3.0_f32),
                    2 => (13.5_f32, 3.8_f32, 2.5_f32),
                    _ => (11.5_f32, 3.0_f32, 2.0_f32),
                };
                y_mm -= space_before;
                let line_height_mm = font_size * 0.48;
                let max_chars = estimate_chars_per_line(usable_width_mm, font_size, false);
                let lines = wrap_text(&text, max_chars);

                for line in lines {
                    if y_mm - line_height_mm < MARGIN_BOTTOM_MM {
                        add_new_page(&doc, &mut current_layer, &mut y_mm, &mut page_num);
                    }
                    current_layer.set_fill_color(Color::Rgb(Rgb::new(0.12, 0.12, 0.11, None)));
                    current_layer.use_text(line, font_size, Mm(MARGIN_LEFT_MM), Mm(y_mm), &font_bold);
                    y_mm -= line_height_mm;
                }
                y_mm -= space_after;
            }
            DocBlock::Paragraph { text } => {
                let font_size = 10.5_f32;
                let line_height_mm = 5.0_f32;
                let max_chars = estimate_chars_per_line(usable_width_mm, font_size, false);
                let lines = wrap_text(&text, max_chars);

                for line in lines {
                    if y_mm - line_height_mm < MARGIN_BOTTOM_MM {
                        add_new_page(&doc, &mut current_layer, &mut y_mm, &mut page_num);
                    }
                    current_layer.set_fill_color(Color::Rgb(Rgb::new(0.16, 0.15, 0.14, None)));
                    current_layer.use_text(line, font_size, Mm(MARGIN_LEFT_MM), Mm(y_mm), &font_regular);
                    y_mm -= line_height_mm;
                }
                y_mm -= 3.2;
            }
            DocBlock::Bullet { text, ordered_index } => {
                let font_size = 10.5_f32;
                let line_height_mm = 5.0_f32;
                let indent_mm = 6.0_f32;
                let max_chars = estimate_chars_per_line(usable_width_mm - indent_mm, font_size, false);
                let lines = wrap_text(&text, max_chars);
                let marker = match ordered_index {
                    Some(idx) => format!("{}.", idx),
                    None => "•".to_string(),
                };

                for (i, line) in lines.into_iter().enumerate() {
                    if y_mm - line_height_mm < MARGIN_BOTTOM_MM {
                        add_new_page(&doc, &mut current_layer, &mut y_mm, &mut page_num);
                    }
                    current_layer.set_fill_color(Color::Rgb(Rgb::new(0.16, 0.15, 0.14, None)));
                    if i == 0 {
                        current_layer.use_text(
                            marker.clone(),
                            font_size,
                            Mm(MARGIN_LEFT_MM + 1.0),
                            Mm(y_mm),
                            &font_bold,
                        );
                    }
                    current_layer.use_text(
                        line,
                        font_size,
                        Mm(MARGIN_LEFT_MM + indent_mm),
                        Mm(y_mm),
                        &font_regular,
                    );
                    y_mm -= line_height_mm;
                }
                y_mm -= 1.8;
            }
            DocBlock::Quote { text } => {
                let font_size = 10.0_f32;
                let line_height_mm = 4.8_f32;
                let indent_mm = 6.0_f32;
                let max_chars = estimate_chars_per_line(usable_width_mm - indent_mm, font_size, false);
                let lines = wrap_text(&text, max_chars);

                for line in lines {
                    if y_mm - line_height_mm < MARGIN_BOTTOM_MM {
                        add_new_page(&doc, &mut current_layer, &mut y_mm, &mut page_num);
                    }
                    // Accent bar on left
                    draw_rect(
                        &current_layer,
                        MARGIN_LEFT_MM + 1.0,
                        y_mm - 1.0,
                        1.0,
                        line_height_mm,
                        Rgb::new(0.85, 0.47, 0.34, None),
                    );
                    current_layer.set_fill_color(Color::Rgb(Rgb::new(0.32, 0.30, 0.28, None)));
                    current_layer.use_text(
                        line,
                        font_size,
                        Mm(MARGIN_LEFT_MM + indent_mm),
                        Mm(y_mm),
                        &font_italic,
                    );
                    y_mm -= line_height_mm;
                }
                y_mm -= 3.0;
            }
            DocBlock::CodeBlock { lang, code } => {
                let font_size = 8.5_f32;
                let line_height_mm = 4.0_f32;
                let padding_x = 3.5_f32;
                let max_chars = estimate_chars_per_line(usable_width_mm - padding_x * 2.0, font_size, true);

                let mut wrapped_lines: Vec<String> = Vec::new();
                if !lang.is_empty() {
                    wrapped_lines.push(format!("[{}]", lang));
                }
                for raw_line in code.lines() {
                    if raw_line.is_empty() {
                        wrapped_lines.push(String::new());
                    } else {
                        wrapped_lines.extend(wrap_text_preserve_whitespace(raw_line, max_chars));
                    }
                }
                if wrapped_lines.is_empty() {
                    wrapped_lines.push(String::new());
                }

                for line in wrapped_lines {
                    if y_mm - line_height_mm < MARGIN_BOTTOM_MM {
                        add_new_page(&doc, &mut current_layer, &mut y_mm, &mut page_num);
                    }
                    draw_rect(
                        &current_layer,
                        MARGIN_LEFT_MM,
                        y_mm - 1.1,
                        usable_width_mm,
                        line_height_mm + 0.3,
                        Rgb::new(0.95, 0.94, 0.91, None),
                    );
                    current_layer.set_fill_color(Color::Rgb(Rgb::new(0.15, 0.15, 0.15, None)));
                    current_layer.use_text(
                        line,
                        font_size,
                        Mm(MARGIN_LEFT_MM + padding_x),
                        Mm(y_mm),
                        &font_mono,
                    );
                    y_mm -= line_height_mm;
                }
                y_mm -= 3.8;
            }
            DocBlock::Rule => {
                if y_mm - 4.0 < MARGIN_BOTTOM_MM {
                    add_new_page(&doc, &mut current_layer, &mut y_mm, &mut page_num);
                }
                draw_rect(
                    &current_layer,
                    MARGIN_LEFT_MM,
                    y_mm,
                    usable_width_mm,
                    0.35,
                    Rgb::new(0.82, 0.80, 0.76, None),
                );
                y_mm -= 5.0;
            }
        }
    }

    draw_footer(&current_layer, page_num, &font_regular);

    let mut buffer = BufWriter::new(Vec::new());
    doc.save(&mut buffer)?;
    let bytes = buffer.into_inner()?;
    Ok(bytes)
}

fn draw_title_header(
    layer: &PdfLayerReference,
    title: &str,
    font_bold: &IndirectFontRef,
    font_regular: &IndirectFontRef,
    y_mm: &mut f32,
) {
    let usable_width_mm = PAGE_WIDTH_MM - MARGIN_LEFT_MM - MARGIN_RIGHT_MM;
    let lines = wrap_text(title, estimate_chars_per_line(usable_width_mm, 18.0, false));
    for line in lines {
        layer.set_fill_color(Color::Rgb(Rgb::new(0.10, 0.10, 0.09, None)));
        layer.use_text(line, 18.0, Mm(MARGIN_LEFT_MM), Mm(*y_mm), font_bold);
        *y_mm -= 7.5;
    }

    let date_label = format!(
        "Generated by Rust AI Assistant • {}",
        chrono::Utc::now().format("%Y-%m-%d %H:%M UTC")
    );
    layer.set_fill_color(Color::Rgb(Rgb::new(0.45, 0.43, 0.40, None)));
    layer.use_text(date_label, 8.5, Mm(MARGIN_LEFT_MM), Mm(*y_mm), font_regular);
    *y_mm -= 3.5;

    draw_rect(
        layer,
        MARGIN_LEFT_MM,
        *y_mm,
        usable_width_mm,
        0.5,
        Rgb::new(0.85, 0.47, 0.34, None),
    );
    *y_mm -= 7.0;
}

fn draw_footer(layer: &PdfLayerReference, page_num: usize, font_regular: &IndirectFontRef) {
    layer.set_fill_color(Color::Rgb(Rgb::new(0.50, 0.48, 0.45, None)));
    layer.use_text(
        format!("Page {}", page_num),
        8.5,
        Mm(PAGE_WIDTH_MM - MARGIN_RIGHT_MM - 14.0),
        Mm(12.0),
        font_regular,
    );
}

fn draw_rect(layer: &PdfLayerReference, x_mm: f32, y_mm: f32, w_mm: f32, h_mm: f32, rgb: Rgb) {
    let rect = Rect::new(Mm(x_mm), Mm(y_mm), Mm(x_mm + w_mm), Mm(y_mm + h_mm));
    layer.set_fill_color(Color::Rgb(rgb));
    layer.add_rect(rect);
}

fn parse_markdown_blocks(markdown: &str) -> Vec<DocBlock> {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
    let parser = Parser::new_ext(markdown, options);

    let mut blocks = Vec::new();
    let mut in_heading: Option<u8> = None;
    let mut in_paragraph = false;
    let mut in_quote = false;
    let mut in_code_block = false;
    let mut code_lang = String::new();
    let mut list_stack: Vec<Option<usize>> = Vec::new();
    let mut in_item = false;
    let mut current_text = String::new();

    for event in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let lvl = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                };
                in_heading = Some(lvl);
                current_text.clear();
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(level) = in_heading.take() {
                    let t = sanitize_pdf_text(&current_text);
                    if !t.is_empty() {
                        blocks.push(DocBlock::Heading { level, text: t });
                    }
                }
                current_text.clear();
            }
            Event::Start(Tag::Paragraph) => {
                in_paragraph = true;
                if !in_item && !in_quote {
                    current_text.clear();
                }
            }
            Event::End(TagEnd::Paragraph) => {
                in_paragraph = false;
                if !in_item && !in_quote && in_heading.is_none() {
                    let t = sanitize_pdf_text(&current_text);
                    if !t.is_empty() {
                        blocks.push(DocBlock::Paragraph { text: t });
                    }
                    current_text.clear();
                } else if (in_item || in_quote) && !current_text.ends_with(' ') {
                    current_text.push(' ');
                }
            }
            Event::Start(Tag::BlockQuote) => {
                in_quote = true;
                current_text.clear();
            }
            Event::End(TagEnd::BlockQuote) => {
                in_quote = false;
                let t = sanitize_pdf_text(&current_text);
                if !t.is_empty() {
                    blocks.push(DocBlock::Quote { text: t });
                }
                current_text.clear();
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code_block = true;
                code_lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(lang) => lang.trim().to_string(),
                    pulldown_cmark::CodeBlockKind::Indented => String::new(),
                };
                current_text.clear();
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                blocks.push(DocBlock::CodeBlock {
                    lang: code_lang.clone(),
                    code: sanitize_code_text(&current_text),
                });
                code_lang.clear();
                current_text.clear();
            }
            Event::Start(Tag::List(start_idx)) => {
                list_stack.push(start_idx.map(|n| n as usize));
            }
            Event::End(TagEnd::List(_)) => {
                list_stack.pop();
            }
            Event::Start(Tag::Item) => {
                in_item = true;
                current_text.clear();
            }
            Event::End(TagEnd::Item) => {
                in_item = false;
                let ordered_index = list_stack.last_mut().and_then(|opt| {
                    opt.as_mut().map(|idx| {
                        let current = *idx;
                        *idx += 1;
                        current
                    })
                });
                let t = sanitize_pdf_text(&current_text);
                if !t.is_empty() {
                    blocks.push(DocBlock::Bullet {
                        text: t,
                        ordered_index,
                    });
                }
                current_text.clear();
            }
            Event::Rule => {
                blocks.push(DocBlock::Rule);
            }
            Event::Text(text) => {
                if in_code_block || in_paragraph || in_heading.is_some() || in_item || in_quote {
                    current_text.push_str(&text);
                } else {
                    current_text.push_str(&text);
                }
            }
            Event::Code(inline_code) => {
                current_text.push('`');
                current_text.push_str(&inline_code);
                current_text.push('`');
            }
            Event::SoftBreak | Event::HardBreak => {
                if in_code_block {
                    current_text.push('\n');
                } else {
                    current_text.push(' ');
                }
            }
            _ => {}
        }
    }

    let trailing = sanitize_pdf_text(&current_text);
    if !trailing.is_empty() {
        blocks.push(DocBlock::Paragraph { text: trailing });
    }

    blocks
}

fn estimate_chars_per_line(width_mm: f32, font_size_pt: f32, is_mono: bool) -> usize {
    let avg_char_mm = if is_mono {
        font_size_pt * 0.215
    } else {
        font_size_pt * 0.185
    };
    ((width_mm / avg_char_mm).floor() as usize).max(20)
}

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in text.split_whitespace() {
        if current.is_empty() {
            if word.chars().count() > max_chars {
                for chunk in chunk_word(word, max_chars) {
                    lines.push(chunk);
                }
            } else {
                current.push_str(word);
            }
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            if word.chars().count() > max_chars {
                for chunk in chunk_word(word, max_chars) {
                    lines.push(chunk);
                }
            } else {
                current.push_str(word);
            }
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn wrap_text_preserve_whitespace(line: &str, max_chars: usize) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars
        .chunks(max_chars.max(10))
        .map(|chunk| chunk.iter().collect())
        .collect()
}

fn chunk_word(word: &str, max_chars: usize) -> Vec<String> {
    word.chars()
        .collect::<Vec<char>>()
        .chunks(max_chars.max(10))
        .map(|c| c.iter().collect())
        .collect()
}

/// Builtin Type-1 PDF fonts support WinAnsi / basic ASCII reliably; normalize common
/// Unicode punctuation so characters never render as missing glyphs.
fn sanitize_pdf_text(input: &str) -> String {
    sanitize_common(input).trim().to_string()
}

fn sanitize_code_text(input: &str) -> String {
    sanitize_common(input).replace('\t', "    ")
}

fn sanitize_common(input: &str) -> String {
    input
        .replace('\u{2018}', "'")
        .replace('\u{2019}', "'")
        .replace('\u{201C}', "\"")
        .replace('\u{201D}', "\"")
        .replace('\u{2013}', "-")
        .replace('\u{2014}', "--")
        .replace('\u{2022}', "*")
        .replace('\u{2026}', "...")
        .replace('\u{00A0}', " ")
        .chars()
        .map(|c| if c.is_ascii() || c == '\n' { c } else { '?' })
        .collect()
}
