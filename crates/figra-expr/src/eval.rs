use crate::ast::{BinaryOp, BuiltinFunc, Expr, UnaryOp};
use std::collections::HashMap;
use std::f64::consts::{E, PI};

#[derive(Debug, Clone, Default)]
pub struct EvalEnv<'a> {
    vars: HashMap<String, f64>,
    override_var: Option<(&'a str, f64)>,
}

impl<'a> EvalEnv<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_map(vars: HashMap<String, f64>) -> Self {
        Self {
            vars,
            override_var: None,
        }
    }

    pub fn set(&mut self, name: impl Into<String>, value: f64) {
        self.vars.insert(name.into(), value);
    }

    pub fn with_override<'b>(&'b self, name: &'b str, value: f64) -> EvalEnv<'b> {
        EvalEnv {
            vars: self.vars.clone(),
            override_var: Some((name, value)),
        }
    }

    pub fn lookup(&self, name: &str) -> f64 {
        if let Some((ov_name, ov_val)) = self.override_var
            && ov_name == name
        {
            return ov_val;
        }
        self.vars.get(name).copied().unwrap_or(f64::NAN)
    }
}

pub fn eval_expr(expr: &Expr, env: &EvalEnv<'_>) -> f64 {
    eval_inner(expr, env, None)
}

pub fn eval_with_map(expr: &Expr, base_vars: &HashMap<String, f64>) -> f64 {
    let env = EvalEnvBorrowed {
        vars: base_vars,
        override_a: None,
        override_b: None,
    };
    eval_inner_borrowed(expr, &env)
}

pub fn eval_with_var(expr: &Expr, base_vars: &HashMap<String, f64>, var: &str, value: f64) -> f64 {
    let env = EvalEnvBorrowed {
        vars: base_vars,
        override_a: Some((var, value)),
        override_b: None,
    };
    eval_inner_borrowed(expr, &env)
}

pub fn eval_with_xy(expr: &Expr, base_vars: &HashMap<String, f64>, x: f64, y: f64) -> f64 {
    let env = EvalEnvBorrowed {
        vars: base_vars,
        override_a: Some(("x", x)),
        override_b: Some(("y", y)),
    };
    eval_inner_borrowed(expr, &env)
}

struct EvalEnvBorrowed<'a> {
    vars: &'a HashMap<String, f64>,
    override_a: Option<(&'a str, f64)>,
    override_b: Option<(&'a str, f64)>,
}

impl<'a> EvalEnvBorrowed<'a> {
    #[inline]
    fn lookup(&self, name: &str) -> f64 {
        if let Some((ov_name, ov_val)) = self.override_a
            && ov_name == name
        {
            return ov_val;
        }
        if let Some((ov_name, ov_val)) = self.override_b
            && ov_name == name
        {
            return ov_val;
        }
        self.vars.get(name).copied().unwrap_or(f64::NAN)
    }
}

fn eval_inner(expr: &Expr, env: &EvalEnv<'_>, extra: Option<(&str, f64)>) -> f64 {
    let _ = extra;
    let borrowed = EvalEnvBorrowed {
        vars: &env.vars,
        override_a: env.override_var,
        override_b: None,
    };
    eval_inner_borrowed(expr, &borrowed)
}

fn eval_inner_borrowed(expr: &Expr, env: &EvalEnvBorrowed<'_>) -> f64 {
    match expr {
        Expr::Number(n) => *n,
        Expr::ConstPi => PI,
        Expr::ConstE => E,
        Expr::Var(name) => env.lookup(name),
        Expr::Unary(UnaryOp::Neg, inner) => -eval_inner_borrowed(inner, env),
        Expr::Binary(op, lhs, rhs) => {
            let a = eval_inner_borrowed(lhs, env);
            let b = eval_inner_borrowed(rhs, env);
            match op {
                BinaryOp::Add => a + b,
                BinaryOp::Sub => a - b,
                BinaryOp::Mul => a * b,
                BinaryOp::Div => a / b,
                BinaryOp::Pow => a.powf(b),
            }
        }
        Expr::Call(func, args) => {
            let a = eval_inner_borrowed(&args[0], env);
            match func {
                BuiltinFunc::Sin => a.sin(),
                BuiltinFunc::Cos => a.cos(),
                BuiltinFunc::Tan => a.tan(),
                BuiltinFunc::Cot => 1.0 / a.tan(),
                BuiltinFunc::Sec => 1.0 / a.cos(),
                BuiltinFunc::Csc => 1.0 / a.sin(),
                BuiltinFunc::Asin => a.asin(),
                BuiltinFunc::Acos => a.acos(),
                BuiltinFunc::Atan => a.atan(),
                BuiltinFunc::Atan2 => {
                    let b = eval_inner_borrowed(&args[1], env);
                    a.atan2(b)
                }
                BuiltinFunc::Sinh => a.sinh(),
                BuiltinFunc::Cosh => a.cosh(),
                BuiltinFunc::Tanh => a.tanh(),
                BuiltinFunc::Ln => a.ln(),
                BuiltinFunc::Log | BuiltinFunc::Log10 => a.log10(),
                BuiltinFunc::Log2 => a.log2(),
                BuiltinFunc::Exp => a.exp(),
                BuiltinFunc::Sqrt => a.sqrt(),
                BuiltinFunc::Cbrt => a.cbrt(),
                BuiltinFunc::Abs => a.abs(),
                BuiltinFunc::Floor => a.floor(),
                BuiltinFunc::Ceil => a.ceil(),
                BuiltinFunc::Sign => {
                    if a.is_nan() {
                        f64::NAN
                    } else if a > 0.0 {
                        1.0
                    } else if a < 0.0 {
                        -1.0
                    } else {
                        0.0
                    }
                }
                BuiltinFunc::Min => a.min(eval_inner_borrowed(&args[1], env)),
                BuiltinFunc::Max => a.max(eval_inner_borrowed(&args[1], env)),
                BuiltinFunc::Pow => a.powf(eval_inner_borrowed(&args[1], env)),
            }
        }
    }
}
