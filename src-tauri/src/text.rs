use tinyasr::Word;

/// یکسان‌سازی حروف عربی/فارسی و تمیزکردن فاصله‌های اضافی با حفظ خطوط پاراگراف
pub fn normalize_persian(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\u{064A}' | '\u{0649}' => out.push('\u{06CC}'), // ي / ى -> ی
            '\u{0643}' => out.push('\u{06A9}'),              // ك -> ک
            '\r' => {}
            _ => out.push(ch),
        }
    }
    clean_whitespace(&out)
}

pub fn clean_whitespace(input: &str) -> String {
    let mut lines = Vec::new();
    for line in input.split('\n') {
        let trimmed = line.split_whitespace().collect::<Vec<_>>().join(" ");
        lines.push(trimmed);
    }
    let joined = lines.join("\n");
    // حداکثر دو خط خالی متوالی (پاراگراف)
    let mut out = String::with_capacity(joined.len());
    let mut newlines = 0usize;
    for ch in joined.chars() {
        if ch == '\n' {
            newlines += 1;
            if newlines <= 2 {
                out.push('\n');
            }
        } else {
            newlines = 0;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

/// اعمال قوانین جایگزینی خودکار متن (هر خط: کلید=مقدار)
pub fn apply_snippets(input: &str, snippets: &str) -> String {
    let mut result = input.to_string();
    for raw_line in snippets.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((from, to)) = line.split_once('=') {
            let from = from.trim();
            if !from.is_empty() {
                result = result.replace(from, to.trim());
            }
        }
    }
    result
}

/// اتصال لیست کلمات TinyASR با رعایت `join` و جداکننده پاراگراف
pub fn format_words(words: &[Word]) -> String {
    let mut out = String::new();
    for w in words {
        let no_space = out.is_empty()
            || out.ends_with('\n')
            || w.join
            || w.text == "\n"
            || w.text == "\n\n";
        if !no_space {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    clean_whitespace(&out)
}

pub fn has_persian_script(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{FB50}'..='\u{FDFF}').contains(&c))
}
