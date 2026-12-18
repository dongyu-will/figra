fn replace_braced_cmd<F>(input: &str, cmd: &str, arg_count: usize, mut format_fn: F) -> String
where
    F: FnMut(&[&str]) -> String,
{
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(cmd) {
        let after_cmd_pos = idx + cmd.len();
        let after_byte = rest.as_bytes().get(after_cmd_pos).copied();
        if let Some(b) = after_byte
            && b.is_ascii_alphabetic()
        {
            out.push_str(&rest[..after_cmd_pos]);
            rest = &rest[after_cmd_pos..];
            continue;
        }
        out.push_str(&rest[..idx]);
        let mut cursor = &rest[after_cmd_pos..];
        let mut args: Vec<&str> = Vec::with_capacity(arg_count);
        let mut ok = true;
        for _ in 0..arg_count {
            cursor = cursor.trim_start();
            if !cursor.starts_with('{') {
                ok = false;
                break;
            }
            let mut depth = 0usize;
            let mut end_idx = None;
            for (i, ch) in cursor.char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end_idx = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(end) = end_idx {
                args.push(&cursor[1..end]);
                cursor = &cursor[end + 1..];
            } else {
                ok = false;
                break;
            }
        }
        if ok && args.len() == arg_count {
            out.push_str(&format_fn(&args));
            rest = cursor;
        } else {
            out.push_str(cmd);
            rest = &rest[after_cmd_pos..];
        }
    }
    out.push_str(rest);
    out
}

fn replace_script_groups(input: &str, marker: char) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let needle = [marker as u8, b'{'];
    while let Some(idx) = rest.as_bytes().windows(2).position(|w| w == needle) {
        out.push_str(&rest[..idx]);
        let braced = &rest[idx + 1..];
        let mut depth = 0usize;
        let mut end_idx = None;
        for (i, ch) in braced.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(end) = end_idx {
            let inner = braced[1..end].trim();
            if marker == '^' {
                match inner {
                    "0" => out.push('⁰'),
                    "1" => out.push('¹'),
                    "2" => out.push('²'),
                    "3" => out.push('³'),
                    "°" | "\\circ" => out.push('°'),
                    _ if inner.chars().count() == 1 => {
                        out.push('^');
                        out.push_str(inner);
                    }
                    _ => {
                        out.push_str("^(");
                        out.push_str(inner);
                        out.push(')');
                    }
                }
            } else if inner.chars().count() == 1 {
                out.push('_');
                out.push_str(inner);
            } else {
                out.push_str("_(");
                out.push_str(inner);
                out.push(')');
            }
            rest = &braced[end + 1..];
        } else {
            out.push(marker);
            rest = braced;
        }
    }
    out.push_str(rest);
    out
}

fn lookup_latex_token(cmd: &str) -> Option<&'static str> {
    match cmd {
        "alpha" => Some("α"),
        "beta" => Some("β"),
        "gamma" => Some("γ"),
        "delta" => Some("δ"),
        "epsilon" | "varepsilon" => Some("ε"),
        "theta" | "vartheta" => Some("θ"),
        "lambda" => Some("λ"),
        "mu" => Some("μ"),
        "pi" => Some("π"),
        "sigma" => Some("σ"),
        "phi" | "varphi" => Some("φ"),
        "omega" => Some("ω"),
        "Delta" => Some("Δ"),
        "Gamma" => Some("Γ"),
        "Omega" => Some("Ω"),
        "infty" => Some("∞"),
        "le" => Some("≤"),
        "ge" => Some("≥"),
        "neq" => Some("≠"),
        "approx" => Some("≈"),
        "equiv" => Some("≡"),
        "sim" => Some("∼"),
        "times" => Some("×"),
        "cdot" => Some("·"),
        "pm" => Some("±"),
        "mp" => Some("∓"),
        "to" | "rightarrow" => Some("→"),
        "circ" => Some("°"),
        "in" => Some("∈"),
        "notin" => Some("∉"),
        "subset" => Some("⊂"),
        "subseteq" => Some("⊆"),
        "cup" => Some("∪"),
        "cap" => Some("∩"),
        "forall" => Some("∀"),
        "exists" => Some("∃"),
        "partial" => Some("∂"),
        "nabla" => Some("∇"),
        "int" => Some("∫"),
        "iint" => Some("∬"),
        "iiint" => Some("∭"),
        "sum" => Some("∑"),
        "prod" => Some("∏"),
        "angle" => Some("∠"),
        "triangle" => Some("△"),
        "perp" => Some("⊥"),
        "parallel" => Some("∥"),
        "prop" => Some("∝"),
        "left" | "right" => Some(""),
        "sin" => Some("sin"),
        "cos" => Some("cos"),
        "tan" => Some("tan"),
        "arcsin" => Some("arcsin"),
        "arccos" => Some("arccos"),
        "arctan" => Some("arctan"),
        "ln" => Some("ln"),
        "log" => Some("log"),
        "exp" => Some("exp"),
        "lim" => Some("lim"),
        "max" => Some("max"),
        "min" => Some("min"),
        "sup" => Some("sup"),
        "inf" => Some("inf"),
        "det" => Some("det"),
        "dim" => Some("dim"),
        "ker" => Some("ker"),
        "arg" => Some("arg"),
        "gcd" => Some("gcd"),
        _ => None,
    }
}

/// Single-pass word-boundary LaTeX command replacer (avoids order-dependent
/// substring collisions such as `\in` matching inside `\infty`, `\int`, or `\inf`).
fn replace_latex_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
                end += 1;
            }
            if end > start {
                let cmd = &input[start..end];
                if let Some(rep) = lookup_latex_token(cmd) {
                    out.push_str(rep);
                    i = end;
                    continue;
                }
                out.push_str(&input[i..end]);
                i = end;
                continue;
            }
        }
        let ch = input[i..].chars().next().expect("valid UTF-8 char");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn normalize_latex_commands(latex: &str) -> String {
    let mut s = latex.trim().to_owned();

    for _ in 0..3 {
        let next = replace_braced_cmd(&s, "\\frac", 2, |a| format!("({})/({})", a[0], a[1]));
        if next == s {
            break;
        }
        s = next;
    }
    for _ in 0..3 {
        let next = replace_braced_cmd(&s, "\\sqrt", 1, |a| format!("√({})", a[0]));
        if next == s {
            break;
        }
        s = next;
    }
    s = replace_braced_cmd(&s, "\\vec", 1, |a| format!("{}\u{20d7}", a[0]));
    s = replace_braced_cmd(&s, "\\overline", 1, |a| format!("{}\u{0304}", a[0]));
    s = replace_braced_cmd(&s, "\\bar", 1, |a| format!("{}\u{0304}", a[0]));
    s = replace_braced_cmd(&s, "\\hat", 1, |a| format!("{}\u{0302}", a[0]));
    for wrapper in [
        "\\mathrm",
        "\\text",
        "\\mathbf",
        "\\boldsymbol",
        "\\mathit",
        "\\operatorname",
    ] {
        s = replace_braced_cmd(&s, wrapper, 1, |a| a[0].to_owned());
    }

    replace_latex_tokens(&s)
}

fn clean_latex_escapes(s: &str) -> String {
    let mut cleaned = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '}' => {}
            '\\' => {
                if let Some(&next) = chars.peek() {
                    if matches!(next, ',' | ';' | ':' | '!') {
                        chars.next();
                    } else if next == '\\' {
                        chars.next();
                        cleaned.push(' ');
                    } else {
                        cleaned.push('\\');
                    }
                }
            }
            _ => cleaned.push(ch),
        }
    }
    cleaned
}

fn collapse_spaces_preserving_edges(s: &str) -> String {
    let has_leading = s.chars().next().is_some_and(char::is_whitespace);
    let has_trailing = s.chars().next_back().is_some_and(char::is_whitespace);
    let inner = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if inner.is_empty() {
        return if has_leading || has_trailing {
            " ".to_owned()
        } else {
            String::new()
        };
    }
    let mut out = String::with_capacity(inner.len() + 2);
    if has_leading {
        out.push(' ');
    }
    out.push_str(&inner);
    if has_trailing {
        out.push(' ');
    }
    out
}

fn take_script_arg(rest: &str) -> Option<(String, &str)> {
    let trimmed = rest.trim_start();
    if trimmed.starts_with('{') {
        let mut depth = 0usize;
        for (i, ch) in trimmed.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        let inner = trimmed[1..i].trim();
                        return Some((latex_to_unicode(inner), &trimmed[i + 1..]));
                    }
                }
                _ => {}
            }
        }
        None
    } else {
        let ch = trimmed.chars().next()?;
        let len = ch.len_utf8();
        Some((ch.to_string(), &trimmed[len..]))
    }
}

fn fmt_dy(v: f64) -> String {
    let rounded = (v * 100.0).round() / 100.0;
    let normalized = if rounded == 0.0 { 0.0 } else { rounded };
    let mut s = format!("{normalized:.2}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

pub fn latex_to_unicode(latex: &str) -> String {
    let mut s = normalize_latex_commands(latex);
    s = replace_script_groups(&s, '^');
    s = replace_script_groups(&s, '_');
    s = s
        .replace("^2", "²")
        .replace("^3", "³")
        .replace("^\\circ", "°");

    let cleaned = clean_latex_escapes(&s);
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn latex_to_svg_markup<F>(latex: &str, font_size: f64, escape_xml: F) -> String
where
    F: Fn(&str) -> String,
{
    let s = normalize_latex_commands(latex)
        .replace("^{°}", "°")
        .replace("^°", "°");

    let sub_dy = (font_size * 0.26).clamp(2.2, 4.5);
    let sup_dy = (font_size * 0.34).clamp(3.0, 5.8);

    let mut out = String::with_capacity(s.len() + 32);
    let mut plain = String::new();
    let mut cur_shift = 0.0_f64;
    let mut rest = s.as_str();
    let mut first_plain = true;

    let flush_plain =
        |plain: &mut String, out: &mut String, cur_shift: &mut f64, first_plain: &mut bool| {
            if plain.is_empty() {
                return;
            }
            let cleaned = clean_latex_escapes(plain);
            plain.clear();
            let normalized = if *first_plain {
                let collapsed = collapse_spaces_preserving_edges(&cleaned);
                collapsed.trim_start().to_owned()
            } else {
                collapse_spaces_preserving_edges(&cleaned)
            };
            *first_plain = false;
            if normalized.is_empty() {
                return;
            }
            let esc = escape_xml(&normalized);
            if cur_shift.abs() > 1e-6 {
                out.push_str("<tspan dy=\"");
                out.push_str(&fmt_dy(-*cur_shift));
                out.push_str("\">");
                out.push_str(&esc);
                out.push_str("</tspan>");
                *cur_shift = 0.0;
            } else {
                out.push_str(&esc);
            }
        };

    while !rest.is_empty() {
        let Some(idx) = rest.find(['^', '_']) else {
            plain.push_str(rest);
            break;
        };
        plain.push_str(&rest[..idx]);
        let marker = rest.as_bytes()[idx] as char;
        let after = &rest[idx + 1..];
        if let Some((arg, next_rest)) = take_script_arg(after)
            && !arg.is_empty()
        {
            flush_plain(&mut plain, &mut out, &mut cur_shift, &mut first_plain);
            first_plain = false;
            let target_shift = if marker == '_' { sub_dy } else { -sup_dy };
            let dy = target_shift - cur_shift;
            out.push_str("<tspan dy=\"");
            out.push_str(&fmt_dy(dy));
            out.push_str("\" font-size=\"72%\">");
            out.push_str(&escape_xml(&arg));
            out.push_str("</tspan>");
            cur_shift = target_shift;
            rest = next_rest;
        } else {
            plain.push(marker);
            rest = after;
        }
    }

    if !plain.is_empty() {
        let cleaned = clean_latex_escapes(&plain);
        let trimmed_end = collapse_spaces_preserving_edges(&cleaned)
            .trim_end()
            .to_owned();
        let final_str = if first_plain {
            trimmed_end.trim_start().to_owned()
        } else {
            trimmed_end
        };
        if !final_str.is_empty() {
            let esc = escape_xml(&final_str);
            if cur_shift.abs() > 1e-6 {
                out.push_str("<tspan dy=\"");
                out.push_str(&fmt_dy(-cur_shift));
                out.push_str("\">");
                out.push_str(&esc);
                out.push_str("</tspan>");
            } else {
                out.push_str(&esc);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::{latex_to_svg_markup, latex_to_unicode};

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    #[test]
    fn preserves_subscripts_superscript_groups_and_integrals() {
        assert_eq!(latex_to_unicode("\\int_{-1}^{2} x^2 dx"), "∫_(-1)² x² dx");
        assert_eq!(latex_to_unicode("x^{a+b}"), "x^(a+b)");
        assert_eq!(latex_to_unicode("\\unknowncmd{x}"), "\\unknowncmdx");
        // Word-boundary check: prefix commands like \in and \to must never clobber longer commands
        assert_eq!(
            latex_to_unicode("\\in \\infty \\int \\inf \\index \\to \\top"),
            "∈ ∞ ∫ inf \\index → \\top"
        );
        assert_eq!(latex_to_unicode("\\frac{\\frac{a}{b}}{c}"), "((a)/(b))/(c)");
    }

    #[test]
    fn renders_subscripts_and_superscripts_as_svg_tspans() {
        assert_eq!(
            latex_to_svg_markup("\\frac{\\pi}{2} + \\sin(x) < 3", 14.0, esc),
            "(π)/(2) + sin(x) &lt; 3"
        );
        let sub = latex_to_svg_markup("D_{xy}", 14.0, esc);
        assert!(sub.starts_with("D<tspan dy=\""));
        assert!(sub.contains("font-size=\"72%\">xy</tspan>"));

        let exp_sin = latex_to_svg_markup("y=e^{-x}\\sin x", 14.0, esc);
        assert!(exp_sin.contains("y=e<tspan dy=\"-"));
        assert!(exp_sin.contains(">-x</tspan><tspan dy=\""));
        assert!(exp_sin.ends_with(">sin x</tspan>"));

        let deg = latex_to_svg_markup("45^\\circ", 14.0, esc);
        assert_eq!(deg, "45°");

        let nested = latex_to_svg_markup("x^{a^2}", 14.0, esc);
        assert!(
            nested.contains(">a²</tspan>"),
            "unexpected nested markup: {nested}"
        );
        assert!(
            !nested.contains("^2"),
            "nested script leaked raw ^2: {nested}"
        );
    }
}
