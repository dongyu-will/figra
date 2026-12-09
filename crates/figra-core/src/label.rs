use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LabelMetrics {
    pub width: f64,
    pub ascent: f64,
    pub descent: f64,
}

impl LabelMetrics {
    pub fn total_height(self) -> f64 {
        self.ascent + self.descent
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelRequest {
    pub latex: String,
    pub font_size: f64,
}

#[derive(Debug, Error)]
pub enum LabelError {
    #[error("failed to measure label `{latex}`: {reason}")]
    MeasureFailed { latex: String, reason: String },
}

pub trait LabelMeasurer: Send + Sync {
    fn measure(&self, latex: &str, font_size: f64) -> Result<LabelMetrics, LabelError>;
}

/// Zero-dependency heuristic LaTeX metric estimator used as fallback and in core unit tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct HeuristicLabelMeasurer;

impl LabelMeasurer for HeuristicLabelMeasurer {
    fn measure(&self, latex: &str, font_size: f64) -> Result<LabelMetrics, LabelError> {
        let trimmed = strip_outer_math(latex);
        let mut units = 0.0_f64;
        let mut has_frac = false;
        let mut has_int = false;
        let mut has_sub = false;
        let mut has_sup = false;

        let chars: Vec<char> = trimmed.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            match c {
                '\\' => {
                    i += 1;
                    let start = i;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let cmd: String = chars[start..i].iter().collect();
                    match cmd.as_str() {
                        "frac" | "tfrac" | "dfrac" => {
                            has_frac = true;
                            units += 0.4;
                        }
                        "int" | "sum" | "prod" => {
                            has_int = true;
                            units += 1.0;
                        }
                        "sqrt" => units += 0.7,
                        "mathrm" | "text" | "textbf" | "left" | "right" | "," | ";" | " " => {}
                        "alpha" | "beta" | "gamma" | "delta" | "theta" | "mu" | "sigma" | "pi"
                        | "phi" | "omega" | "lambda" | "le" | "ge" | "approx" | "pm" | "cdot" => {
                            units += 0.65;
                        }
                        "" => {
                            if i < chars.len() {
                                i += 1;
                                units += 0.4;
                            }
                        }
                        _ => units += 0.6 * (cmd.len() as f64).min(4.0),
                    }
                }
                '{' | '}' | '$' => i += 1,
                '^' => {
                    has_sup = true;
                    i += 1;
                }
                '_' => {
                    has_sub = true;
                    i += 1;
                }
                ' ' => {
                    units += 0.25;
                    i += 1;
                }
                c if !c.is_ascii() => {
                    units += 1.0;
                    i += 1;
                }
                _ => {
                    units += 0.56;
                    i += 1;
                }
            }
        }

        if has_frac {
            // Numerator and denominator stack vertically rather than strictly horizontally
            units = (units * 0.68).max(1.2);
        }

        let width = (units.max(0.7) * font_size).max(font_size * 0.65);
        let mut ascent = font_size * 0.85;
        let mut descent = font_size * 0.25;
        if has_sup {
            ascent += font_size * 0.22;
        }
        if has_sub {
            descent += font_size * 0.18;
        }
        if has_frac || has_int {
            ascent = ascent.max(font_size * 1.25);
            descent = descent.max(font_size * 0.65);
        }

        Ok(LabelMetrics {
            width,
            ascent,
            descent,
        })
    }
}

/// Map-backed `LabelMeasurer` populated by browser KaTeX (or native engine) measurements,
/// falling back to `HeuristicLabelMeasurer` for any missing entries.
#[derive(Debug, Default, Clone)]
pub struct MapLabelMeasurer {
    entries: HashMap<(String, u32), LabelMetrics>,
    fallback: HeuristicLabelMeasurer,
}

impl MapLabelMeasurer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, latex: String, font_size: f64, metrics: LabelMetrics) {
        self.entries
            .insert((latex, quantize_size(font_size)), metrics);
    }
}

impl LabelMeasurer for MapLabelMeasurer {
    fn measure(&self, latex: &str, font_size: f64) -> Result<LabelMetrics, LabelError> {
        if let Some(m) = self
            .entries
            .get(&(latex.to_owned(), quantize_size(font_size)))
        {
            return Ok(*m);
        }
        self.fallback.measure(latex, font_size)
    }
}

fn quantize_size(font_size: f64) -> u32 {
    (font_size * 10.0).round().max(1.0) as u32
}

fn strip_outer_math(s: &str) -> &str {
    let t = s.trim();
    if let Some(inner) = t.strip_prefix('$').and_then(|r| r.strip_suffix('$')) {
        inner.trim()
    } else {
        t
    }
}
