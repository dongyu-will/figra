use crate::ExprError;

/// Normalizes LLM-friendly LaTeX/Unicode math syntax into canonical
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
    let mut budget = crate::MAX_NORMALIZED_EXPR_BYTES;
    normalize_inner(src, 0, &mut budget).unwrap_or_else(|_| src.to_owned())
}

pub(crate) fn normalize_expr_checked(src: &str) -> Result<String, ExprError> {
    if src.len() > crate::MAX_EXPR_BYTES {
        return Err(ExprError::LimitExceeded(format!(
            "expression length {} bytes exceeds limit ({})",
            src.len(),
            crate::MAX_EXPR_BYTES
        )));
    }
    let mut budget = crate::MAX_NORMALIZED_EXPR_BYTES;
    normalize_inner(src, 0, &mut budget)
}

fn push_char_budgeted(out: &mut String, ch: char, budget: &mut usize) -> Result<(), ExprError> {
    let len = ch.len_utf8();
    if *budget < len {
        return Err(ExprError::LimitExceeded(format!(
            "normalized expression exceeds {} bytes",
            crate::MAX_NORMALIZED_EXPR_BYTES
        )));
    }
    *budget -= len;
    out.push(ch);
    Ok(())
}

fn push_str_budgeted(out: &mut String, s: &str, budget: &mut usize) -> Result<(), ExprError> {
    if *budget < s.len() {
        return Err(ExprError::LimitExceeded(format!(
            "normalized expression exceeds {} bytes",
            crate::MAX_NORMALIZED_EXPR_BYTES
        )));
    }
    *budget -= s.len();
    out.push_str(s);
    Ok(())
}

fn normalize_inner(src: &str, depth: usize, budget: &mut usize) -> Result<String, ExprError> {
    if depth > crate::MAX_NORMALIZE_DEPTH {
        return Err(ExprError::LimitExceeded(format!(
            "expression normalization nesting depth exceeds limit ({})",
            crate::MAX_NORMALIZE_DEPTH
        )));
    }
    let mut out = String::with_capacity(src.len().min(*budget) + 16);
    let bytes = src.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = src[i..].chars().next().unwrap();

        match ch {
            'π' => {
                if ends_with_ident_char(&out) {
                    push_char_budgeted(&mut out, ' ', budget)?;
                }
                push_str_budgeted(&mut out, "pi", budget)?;
                i += ch.len_utf8();
                if starts_with_ident_char(&src[i..]) {
                    push_char_budgeted(&mut out, ' ', budget)?;
                }
                continue;
            }
            '−' | '–' | '—' => {
                push_char_budgeted(&mut out, '-', budget)?;
                i += ch.len_utf8();
                continue;
            }
            '×' | '·' | '⋅' => {
                push_char_budgeted(&mut out, '*', budget)?;
                i += ch.len_utf8();
                continue;
            }
            '÷' => {
                push_char_budgeted(&mut out, '/', budget)?;
                i += ch.len_utf8();
                continue;
            }
            '°' => {
                push_str_budgeted(&mut out, "*(pi/180)", budget)?;
                i += ch.len_utf8();
                continue;
            }
            '{' => {
                push_char_budgeted(&mut out, '(', budget)?;
                i += 1;
                continue;
            }
            '}' => {
                push_char_budgeted(&mut out, ')', budget)?;
                i += 1;
                continue;
            }
            '^' => {
                if let Some(after_deg) = try_consume_degree_power(&src[i + 1..]) {
                    push_str_budgeted(&mut out, "*(pi/180)", budget)?;
                    i = src.len() - after_deg.len();
                    continue;
                }
                push_char_budgeted(&mut out, '^', budget)?;
                i += 1;
                continue;
            }
            _ => {}
        }

        // Unicode superscript runs: x² -> x^2, x¹² -> x^(12), x⁻² -> x^(-2)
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
            push_char_budgeted(&mut out, '^', budget)?;
            if sup.len() == 1 && !matches!(sup.as_bytes()[0], b'+' | b'-') {
                push_str_budgeted(&mut out, &sup, budget)?;
            } else {
                push_char_budgeted(&mut out, '(', budget)?;
                push_str_budgeted(&mut out, &sup, budget)?;
                push_char_budgeted(&mut out, ')', budget)?;
            }
            continue;
        }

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
                            push_char_budgeted(&mut out, '*', budget)?;
                            i += 1 + cmd_len;
                            continue;
                        }
                        "div" => {
                            push_char_budgeted(&mut out, '/', budget)?;
                            i += 1 + cmd_len;
                            continue;
                        }
                        "frac" | "dfrac" | "tfrac" => {
                            if let Some((num, after_num)) = take_latex_group_or_atom(after_cmd)
                                && let Some((den, after_den)) = take_latex_group_or_atom(after_num)
                            {
                                let n_norm = normalize_inner(num, depth + 1, budget)?;
                                let d_norm = normalize_inner(den, depth + 1, budget)?;
                                push_str_budgeted(&mut out, "((", budget)?;
                                out.push_str(&n_norm);
                                push_str_budgeted(&mut out, ")/(", budget)?;
                                out.push_str(&d_norm);
                                push_str_budgeted(&mut out, "))", budget)?;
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
                                let norm_arg = normalize_inner(arg, depth + 1, budget)?;
                                if let Some(n_str) = root_n {
                                    let n_trim = n_str.trim();
                                    if let Ok(k) = n_trim.parse::<u64>() {
                                        if k == 2 {
                                            push_str_budgeted(&mut out, "sqrt(", budget)?;
                                            out.push_str(&norm_arg);
                                            push_char_budgeted(&mut out, ')', budget)?;
                                        } else if k == 3 {
                                            push_str_budgeted(&mut out, "cbrt(", budget)?;
                                            out.push_str(&norm_arg);
                                            push_char_budgeted(&mut out, ')', budget)?;
                                        } else if k >= 5 && k % 2 == 1 {
                                            push_str_budgeted(&mut out, "(sgn(", budget)?;
                                            out.push_str(&norm_arg);
                                            push_str_budgeted(&mut out, ")*(abs(", budget)?;
                                            push_str_budgeted(&mut out, &norm_arg, budget)?;
                                            push_str_budgeted(
                                                &mut out,
                                                &format!(")^(1/{k})))"),
                                                budget,
                                            )?;
                                        } else {
                                            push_str_budgeted(&mut out, "((", budget)?;
                                            out.push_str(&norm_arg);
                                            push_str_budgeted(
                                                &mut out,
                                                &format!(")^(1/{k}))"),
                                                budget,
                                            )?;
                                        }
                                    } else {
                                        let n_norm = normalize_inner(n_str, depth + 1, budget)?;
                                        push_str_budgeted(&mut out, "((", budget)?;
                                        out.push_str(&norm_arg);
                                        push_str_budgeted(&mut out, ")^(1/(", budget)?;
                                        out.push_str(&n_norm);
                                        push_str_budgeted(&mut out, ")))", budget)?;
                                    }
                                } else {
                                    push_str_budgeted(&mut out, "sqrt(", budget)?;
                                    out.push_str(&norm_arg);
                                    push_char_budgeted(&mut out, ')', budget)?;
                                }
                                i = src.len() - after_arg.len();
                                continue;
                            }
                        }
                        "operatorname" => {
                            if let Some((inner, after_inner)) = take_latex_group_or_atom(after_cmd)
                            {
                                if ends_with_ident_char(&out) {
                                    push_char_budgeted(&mut out, ' ', budget)?;
                                }
                                let inner_norm = normalize_inner(inner, depth + 1, budget)?;
                                out.push_str(&inner_norm);
                                i = src.len() - after_inner.len();
                                if starts_with_ident_char(&src[i..]) {
                                    push_char_budgeted(&mut out, ' ', budget)?;
                                }
                                continue;
                            }
                        }
                        _ if is_known_math_command(cmd) => {
                            if ends_with_ident_char(&out) {
                                push_char_budgeted(&mut out, ' ', budget)?;
                            }
                            push_str_budgeted(&mut out, cmd, budget)?;
                            i += 1 + cmd_len;
                            let keep_log_suffix = cmd == "log"
                                && (starts_with_exact_digits(after_cmd, "10")
                                    || starts_with_exact_digits(after_cmd, "2"));
                            if !keep_log_suffix && starts_with_ident_char(after_cmd) {
                                push_char_budgeted(&mut out, ' ', budget)?;
                            }
                            continue;
                        }
                        _ => {}
                    }
                }
            }
        }

        push_char_budgeted(&mut out, ch, budget)?;
        i += ch.len_utf8();
    }

    Ok(out)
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
