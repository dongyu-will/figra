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

pub fn latex_to_unicode(latex: &str) -> String {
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
    s = replace_braced_cmd(&s, "\\mathrm", 1, |a| a[0].to_owned());
    s = replace_braced_cmd(&s, "\\text", 1, |a| a[0].to_owned());

    const TOKEN_MAP: &[(&str, &str)] = &[
        ("\\varepsilon", "ε"),
        ("\\vartheta", "θ"),
        ("\\subseteq", "⊆"),
        ("\\rightarrow", "→"),
        ("\\triangle", "△"),
        ("\\parallel", "∥"),
        ("\\partial", "∂"),
        ("\\arcsin", "arcsin"),
        ("\\arccos", "arccos"),
        ("\\arctan", "arctan"),
        ("\\approx", "≈"),
        ("\\forall", "∀"),
        ("\\exists", "∃"),
        ("\\lambda", "λ"),
        ("\\notin", "∉"),
        ("\\subset", "⊂"),
        ("\\varphi", "φ"),
        ("\\alpha", "α"),
        ("\\gamma", "γ"),
        ("\\delta", "δ"),
        ("\\epsilon", "ε"),
        ("\\theta", "θ"),
        ("\\sigma", "σ"),
        ("\\omega", "ω"),
        ("\\infty", "∞"),
        ("\\times", "×"),
        ("\\iiint", "∭"),
        ("\\nabla", "∇"),
        ("\\angle", "∠"),
        ("\\equiv", "≡"),
        ("\\Delta", "Δ"),
        ("\\Gamma", "Γ"),
        ("\\Omega", "Ω"),
        ("\\right", ""),
        ("\\left", ""),
        ("\\iint", "∬"),
        ("\\beta", "β"),
        ("\\cdot", "·"),
        ("\\circ", "°"),
        ("\\neq", "≠"),
        ("\\perp", "⊥"),
        ("\\prop", "∝"),
        ("\\prod", "∏"),
        ("\\phi", "φ"),
        ("\\sin", "sin"),
        ("\\cos", "cos"),
        ("\\tan", "tan"),
        ("\\log", "log"),
        ("\\exp", "exp"),
        ("\\lim", "lim"),
        ("\\max", "max"),
        ("\\min", "min"),
        ("\\sup", "sup"),
        ("\\inf", "inf"),
        ("\\det", "det"),
        ("\\dim", "dim"),
        ("\\ker", "ker"),
        ("\\arg", "arg"),
        ("\\gcd", "gcd"),
        ("\\int", "∫"),
        ("\\sum", "∑"),
        ("\\cup", "∪"),
        ("\\cap", "∩"),
        ("\\sim", "∼"),
        ("\\mu", "μ"),
        ("\\pi", "π"),
        ("\\le", "≤"),
        ("\\ge", "≥"),
        ("\\pm", "±"),
        ("\\mp", "∓"),
        ("\\to", "→"),
        ("\\in", "∈"),
        ("\\ln", "ln"),
    ];
    for (pat, rep) in TOKEN_MAP {
        s = s.replace(pat, rep);
    }

    s = replace_script_groups(&s, '^');
    s = replace_script_groups(&s, '_');
    s = s
        .replace("^2", "²")
        .replace("^3", "³")
        .replace("^\\circ", "°");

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

    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::latex_to_unicode;

    #[test]
    fn preserves_subscripts_superscript_groups_and_integrals() {
        assert_eq!(latex_to_unicode("\\int_{-1}^{2} x^2 dx"), "∫_(-1)² x² dx");
        assert_eq!(latex_to_unicode("x^{a+b}"), "x^(a+b)");
        assert_eq!(latex_to_unicode("\\unknowncmd{x}"), "\\unknowncmdx");
    }
}
