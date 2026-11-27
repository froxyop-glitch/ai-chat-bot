use once_cell::sync::Lazy;
use syntect::highlighting::ThemeSet;
use syntect::html::{css_for_theme_with_class_style, ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

static SYNTAX_SET: Lazy<SyntaxSet> = Lazy::new(SyntaxSet::load_defaults_newlines);
static THEME_SET: Lazy<ThemeSet> = Lazy::new(ThemeSet::load_defaults);

/// Highlights a code snippet in pure Rust using `syntect` and returns HTML
/// wrapped in `<pre class="syntect-pre"><code>...</code></pre>` using inline styles
/// so it renders crisply in both light and dark modes without extra theme CSS setup.
pub fn highlight_code(code: &str, language: &str, dark_mode: bool) -> String {
    let theme_name = if dark_mode {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    };
    let theme = THEME_SET
        .themes
        .get(theme_name)
        .or_else(|| THEME_SET.themes.values().next())
        .expect("syntect default themes must exist");

    let syntax = SYNTAX_SET
        .find_syntax_by_token(language.trim())
        .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text());

    syntect::html::highlighted_html_for_string(code, &SYNTAX_SET, syntax, theme)
        .unwrap_or_else(|_| format!("<pre><code>{}</code></pre>", html_escape(code)))
}

/// Generates scoped CSS classes if class-based highlighting is desired.
#[allow(dead_code)]
pub fn highlight_code_classed(code: &str, language: &str) -> String {
    let syntax = SYNTAX_SET
        .find_syntax_by_token(language.trim())
        .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text());

    let mut html_generator =
        ClassedHTMLGenerator::new_with_class_style(syntax, &SYNTAX_SET, ClassStyle::Spaced);

    for line in LinesWithEndings::from(code) {
        if html_generator
            .parse_html_for_line_which_includes_newline(line)
            .is_err()
        {
            return format!("<pre><code>{}</code></pre>", html_escape(code));
        }
    }
    format!("<pre class=\"syntect-code\"><code>{}</code></pre>", html_generator.finalize())
}

#[allow(dead_code)]
pub fn theme_css(dark_mode: bool) -> String {
    let theme_name = if dark_mode {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    };
    let theme = &THEME_SET.themes[theme_name];
    css_for_theme_with_class_style(theme, ClassStyle::Spaced).unwrap_or_default()
}

fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
