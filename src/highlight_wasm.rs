/// Pure-Rust WASM-friendly syntax highlighter for Netlify CSR deployments
/// (no C dependencies or large embedded syntax dumps).
pub fn highlight_code_wasm(code: &str, language: &str, dark_mode: bool) -> String {
    let (bg, fg, kw_c, str_c, cmt_c, num_c, tag_c) = if dark_mode {
        (
            "#1f1e1c",
            "#ecebe6",
            "#e08261",
            "#98c379",
            "#7b776f",
            "#d19a66",
            "#61afef",
        )
    } else {
        (
            "#faf9f5",
            "#1f1e1c",
            "#b94d2c",
            "#2e7d32",
            "#8c887e",
            "#9a5b13",
            "#1565c0",
        )
    };

    let lang = language.trim().to_lowercase();
    let is_markup = matches!(lang.as_str(), "html" | "htm" | "xml" | "svg");

    let mut out = format!(
        "<pre style=\"background:{bg};color:{fg};\"><code>"
    );

    for line in code.split_inclusive('\n') {
        if !is_markup && (line.trim_start().starts_with("//") || line.trim_start().starts_with('#'))
        {
            out.push_str(&format!(
                "<span style=\"color:{cmt_c};font-style:italic;\">{}</span>",
                escape_html(line)
            ));
            continue;
        }

        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];

            if ch == '"' || ch == '\'' {
                let quote = ch;
                let start = i;
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 2;
                        continue;
                    }
                    if chars[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                let slice: String = chars[start..i].iter().collect();
                out.push_str(&format!(
                    "<span style=\"color:{str_c};\">{}</span>",
                    escape_html(&slice)
                ));
                continue;
            }

            if is_markup && ch == '<' {
                let start = i;
                i += 1;
                while i < chars.len() && chars[i] != '>' {
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                let slice: String = chars[start..i].iter().collect();
                out.push_str(&format!(
                    "<span style=\"color:{tag_c};\">{}</span>",
                    escape_html(&slice)
                ));
                continue;
            }

            if ch.is_ascii_digit() {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_alphanumeric() || chars[i] == '.' || chars[i] == '_')
                {
                    i += 1;
                }
                let slice: String = chars[start..i].iter().collect();
                out.push_str(&format!(
                    "<span style=\"color:{num_c};\">{}</span>",
                    escape_html(&slice)
                ));
                continue;
            }

            if ch.is_ascii_alphabetic() || ch == '_' {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                if is_keyword(&word) {
                    out.push_str(&format!(
                        "<span style=\"color:{kw_c};font-weight:600;\">{}</span>",
                        escape_html(&word)
                    ));
                } else {
                    out.push_str(&escape_html(&word));
                }
                continue;
            }

            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            out.push_str(&escape_html(s));
            i += 1;
        }
    }

    out.push_str("</code></pre>");
    out
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "fn" | "let"
            | "mut"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "trait"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "match"
            | "if"
            | "else"
            | "return"
            | "async"
            | "await"
            | "use"
            | "mod"
            | "crate"
            | "where"
            | "type"
            | "const"
            | "static"
            | "def"
            | "class"
            | "import"
            | "from"
            | "function"
            | "var"
            | "export"
            | "default"
            | "SELECT"
            | "FROM"
            | "WHERE"
            | "INSERT"
            | "UPDATE"
            | "CREATE"
            | "TABLE"
            | "true"
            | "false"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "Self"
            | "self"
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
