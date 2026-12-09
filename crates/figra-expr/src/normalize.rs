/// Normalizes LLM-friendly and Kaoyan LaTeX/Unicode math syntax into canonical
/// ASCII expressions understood by the `figra-expr` lexer and parser.
///
/// Examples:
/// - `2π` -> `2pi`
/// - `x² − 3·x + 1` -> `x^2 - 3*x + 1`
/// - `\frac{1}{x-1}` -> `((1)/(x-1))`
/// - `\sqrt{1-x^2}` -> `sqrt(1-x^2)`
/// - `\sqrt[3]{x}` -> `((x)^(1/(3)))`
/// - `e^{-x}\sin x` -> `e^(-x)sin x`
/// - `30^{\circ}` / `30°` -> `30*(pi/180)`
pub fn normalize_expr(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 16);
    let bytes = src.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = src[i..].chars().next().unwrap();

        // 1. Unicode math operators & symbols
        match ch {
            'π' => {
                if ends_with_ident_char(&out) {
                    out.push(' ');
                }
                out.push_str("pi");
                i += ch.len_utf8();
                if starts_with_ident_char(&src[i..]) {
                    out.push(' ');
                }
                continue;
            }
            '−' | '–' | '—' => {
                out.push('-');
                i += ch.len_utf8();
                continue;
            }
            '×' | '·' | '⋅' => {
                out.push('*');
                i += ch.len_utf8();
                continue;
            }
            '÷' => {
                out.push('/');
                i += ch.len_utf8();
                continue;
            }
            '°' => {
                out.push_str("*(pi/180)");
                i += ch.len_utf8();
                continue;
            }
            '{' => {
                out.push('(');
                i += 1;
                continue;
            }
            '}' => {
                out.push(')');
                i += 1;
                continue;
            }
            '^' => {
                if let Some(after_deg) = try_consume_degree_power(&src[i + 1..]) {
                    out.push_str("*(pi/180)");
                    i = src.len() - after_deg.len();
                    continue;
                }
                out.push('^');
                i += 1;
                continue;
            }
            _ => {}
        }

        // 2. Unicode superscript runs: x² -> x^2, x¹² -> x^(12), x⁻² -> x^(-2)
        if let Some(sup_char) = map_superscript_char(ch) {
            let mut sup = String::new();
            sup.push(sup_char);
            i += ch.len_utf8();
            while i < bytes.len() {
                let next_ch = src[i..].chars().next().unwrap();
                if let Some(mapped) = map_superscript_char(next_ch) {
                    sup.push(mapped);
                    i += next_ch.len_utf8();
                } else {
                    break;
                }
            }
            out.push('^');
            if sup.len() == 1 && !matches!(sup.as_bytes()[0], b'+' | b'-') {
                out.push_str(&sup);
            } else {
                out.push('(');
                out.push_str(&sup);
                out.push(')');
            }
            continue;
        }

        // 3. LaTeX backslash commands
        if ch == '\\' {
            let rest = &src[i + 1..];
            if let Some(next_ch) = rest.chars().next() {
                // Single-char spacing commands: \, \; \: \! \<space>
                if matches!(next_ch, ',' | ';' | ':' | '!' | ' ') {
                    i += 1 + next_ch.len_utf8();
                    continue;
                }
                if next_ch.is_ascii_alphabetic() {
                    let cmd_len = rest.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
                    let cmd = &rest[..cmd_len];
                    let after_cmd = &rest[cmd_len..];

                    match cmd {
                        "left" | "right" | "quad" | "qquad" | "displaystyle" | "textstyle" => {
                            i += 1 + cmd_len;
                            continue;
                        }
                        "cdot" | "times" => {
                            out.push('*');
                            i += 1 + cmd_len;
                            continue;
                        }
                        "div" => {
                            out.push('/');
                            i += 1 + cmd_len;
                            continue;
                        }
                        "frac" | "dfrac" | "tfrac" => {
                            if let Some((num, after_num)) = take_latex_group_or_atom(after_cmd)
                                && let Some((den, after_den)) = take_latex_group_or_atom(after_num)
                            {
                                out.push_str("((");
                                out.push_str(&normalize_expr(num));
                                out.push_str(")/(");
                                out.push_str(&normalize_expr(den));
                                out.push_str("))");
                                i = src.len() - after_den.len();
                                continue;
                            }
                        }
                        "sqrt" => {
                            let mut rem = after_cmd.trim_start();
                            let mut root_n: Option<&str> = None;
                            if let Some(after_br) = rem.strip_prefix('[')
                                && let Some((n_str, rest_after_br)) =
                                    take_until_closing_bracket(after_br)
                            {
                                root_n = Some(n_str);
                                rem = rest_after_br;
                            }
                            if let Some((arg, after_arg)) = take_latex_group_or_atom(rem) {
                                let norm_arg = normalize_expr(arg);
                                if let Some(n_str) = root_n {
                                    let n_trim = n_str.trim();
                                    if let Ok(k) = n_trim.parse::<u64>() {
                                        if k == 2 {
                                            out.push_str("sqrt(");
                                            out.push_str(&norm_arg);
                                            out.push(')');
                                        } else if k == 3 {
                                            out.push_str("cbrt(");
                                            out.push_str(&norm_arg);
                                            out.push(')');
                                        } else if k >= 5 && k % 2 == 1 {
                                            out.push_str("(sgn(");
                                            out.push_str(&norm_arg);
                                            out.push_str(")*(abs(");
                                            out.push_str(&norm_arg);
                                            out.push_str(&format!(")^(1/{k})))"));
                                        } else {
                                            out.push_str("((");
                                            out.push_str(&norm_arg);
                                            out.push_str(&format!(")^(1/{k}))"));
                                        }
                                    } else {
                                        out.push_str("((");
                                        out.push_str(&norm_arg);
                                        out.push_str(")^(1/(");
                                        out.push_str(&normalize_expr(n_str));
                                        out.push_str(")))");
                                    }
                                } else {
                                    out.push_str("sqrt(");
                                    out.push_str(&norm_arg);
                                    out.push(')');
                                }
                                i = src.len() - after_arg.len();
                                continue;
                            }
                        }
                        "operatorname" => {
                            if let Some((inner, after_inner)) = take_latex_group_or_atom(after_cmd)
                            {
                                if ends_with_ident_char(&out) {
                                    out.push(' ');
                                }
                                out.push_str(&normalize_expr(inner));
                                i = src.len() - after_inner.len();
                                if starts_with_ident_char(&src[i..]) {
                                    out.push(' ');
                                }
                                continue;
                            }
                        }
                        _ if is_known_math_command(cmd) => {
                            if ends_with_ident_char(&out) {
                                out.push(' ');
                            }
                            out.push_str(cmd);
                            i += 1 + cmd_len;
                            let keep_log_suffix = cmd == "log"
                                && (starts_with_exact_digits(after_cmd, "10")
                                    || starts_with_exact_digits(after_cmd, "2"));
                            if !keep_log_suffix && starts_with_ident_char(after_cmd) {
                                out.push(' ');
                            }
                            continue;
                        }
                        _ => {}
                    }
                }
            }
        }

        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn map_superscript_char(ch: char) -> Option<char> {
    match ch {
        '⁰' => Some('0'),
        '¹' => Some('1'),
        '²' => Some('2'),
        '³' => Some('3'),
        '⁴' => Some('4'),
        '⁵' => Some('5'),
        '⁶' => Some('6'),
        '⁷' => Some('7'),
        '⁸' => Some('8'),
        '⁹' => Some('9'),
        '⁺' => Some('+'),
        '⁻' => Some('-'),
        _ => None,
    }
}

fn ends_with_ident_char(s: &str) -> bool {
    s.as_bytes()
        .last()
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn starts_with_ident_char(s: &str) -> bool {
    s.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

fn starts_with_exact_digits(s: &str, digits: &str) -> bool {
    s.strip_prefix(digits)
        .is_some_and(|rem| !rem.as_bytes().first().is_some_and(|b| b.is_ascii_digit()))
}

fn try_consume_degree_power(after_caret: &str) -> Option<&str> {
    let trimmed = after_caret.trim_start();
    if let Some(after_circ) = trimmed.strip_prefix(r"\circ") {
        if !after_circ
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphabetic())
        {
            return Some(after_circ);
        }
        return None;
    }
    if let Some(inner) = trimmed.strip_prefix('{')
        && let Some((body, rest)) = take_balanced_braces(inner)
        && body.trim() == r"\circ"
    {
        return Some(rest);
    }
    None
}

fn take_latex_group_or_atom(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim_start();
    if let Some(inner) = trimmed.strip_prefix('{') {
        return take_balanced_braces(inner);
    }
    let ch = trimmed.chars().next()?;
    let len = ch.len_utf8();
    Some((&trimmed[..len], &trimmed[len..]))
}

fn take_balanced_braces(after_open: &str) -> Option<(&str, &str)> {
    let mut depth = 1usize;
    for (idx, ch) in after_open.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&after_open[..idx], &after_open[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn take_until_closing_bracket(after_open: &str) -> Option<(&str, &str)> {
    let mut depth = 1usize;
    for (idx, ch) in after_open.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&after_open[..idx], &after_open[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn is_known_math_command(cmd: &str) -> bool {
    matches!(
        cmd,
        "pi" | "theta"
            | "alpha"
            | "beta"
            | "gamma"
            | "delta"
            | "epsilon"
            | "varepsilon"
            | "mu"
            | "sigma"
            | "lambda"
            | "omega"
            | "phi"
            | "varphi"
            | "rho"
            | "tau"
            | "sin"
            | "cos"
            | "tan"
            | "cot"
            | "sec"
            | "csc"
            | "asin"
            | "acos"
            | "atan"
            | "arcsin"
            | "arccos"
            | "arctan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "ln"
            | "log"
            | "exp"
            | "abs"
            | "min"
            | "max"
            | "tg"
            | "ctg"
            | "sh"
            | "ch"
            | "th"
            | "lg"
            | "sgn"
    )
}
