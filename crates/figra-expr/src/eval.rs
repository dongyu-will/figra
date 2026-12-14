use crate::ast::Expr;
use crate::dual::{Dual2, Jet2};
use crate::rpn::RpnProgram;
use std::collections::HashMap;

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

const INLINE_SLOT_CAP: usize = 16;

fn build_slots_from_map(program: &RpnProgram, vars: &HashMap<String, f64>) -> Vec<f64> {
    program
        .var_names
        .iter()
        .map(|name| vars.get(name).copied().unwrap_or(f64::NAN))
        .collect()
}

pub(crate) fn eval_program_env(program: &RpnProgram, env: &EvalEnv<'_>) -> f64 {
    let n = program.var_names.len();
    if n <= INLINE_SLOT_CAP {
        let mut slots = [0.0_f64; INLINE_SLOT_CAP];
        for (i, name) in program.var_names.iter().enumerate() {
            slots[i] = env.lookup(name);
        }
        program.eval(&slots[..n])
    } else {
        let slots: Vec<f64> = program
            .var_names
            .iter()
            .map(|name| env.lookup(name))
            .collect();
        program.eval(&slots)
    }
}

pub(crate) fn eval_program_map(program: &RpnProgram, vars: &HashMap<String, f64>) -> f64 {
    let n = program.var_names.len();
    if n <= INLINE_SLOT_CAP {
        let mut slots = [0.0_f64; INLINE_SLOT_CAP];
        for (i, name) in program.var_names.iter().enumerate() {
            slots[i] = vars.get(name).copied().unwrap_or(f64::NAN);
        }
        program.eval(&slots[..n])
    } else {
        let slots = build_slots_from_map(program, vars);
        program.eval(&slots)
    }
}

pub fn eval_expr(expr: &Expr, env: &EvalEnv<'_>) -> f64 {
    let program = RpnProgram::compile(expr);
    eval_program_env(&program, env)
}

pub fn eval_with_map(expr: &Expr, base_vars: &HashMap<String, f64>) -> f64 {
    let program = RpnProgram::compile(expr);
    eval_program_map(&program, base_vars)
}

pub fn eval_with_var(expr: &Expr, base_vars: &HashMap<String, f64>, var: &str, value: f64) -> f64 {
    let program = RpnProgram::compile(expr);
    BoundExpr1::new(&program, base_vars, var).eval(value)
}

pub fn eval_with_xy(expr: &Expr, base_vars: &HashMap<String, f64>, x: f64, y: f64) -> f64 {
    let program = RpnProgram::compile(expr);
    BoundExpr2::new(&program, base_vars, "x", "y").eval(x, y)
}

/// Pre-bound 1-variable expression evaluator with zero per-call map lookups.
#[derive(Debug, Clone)]
pub struct BoundExpr1<'a> {
    program: &'a RpnProgram,
    slots: Vec<f64>,
    var_slot: Option<usize>,
}

impl<'a> BoundExpr1<'a> {
    pub(crate) fn new(
        program: &'a RpnProgram,
        base_vars: &HashMap<String, f64>,
        var: &str,
    ) -> Self {
        Self {
            program,
            slots: build_slots_from_map(program, base_vars),
            var_slot: program.var_slot(var),
        }
    }

    #[inline]
    pub fn eval(&self, x: f64) -> f64 {
        let Some(idx) = self.var_slot else {
            return self.program.eval(&self.slots);
        };
        let n = self.slots.len();
        if n <= INLINE_SLOT_CAP {
            let mut buf = [0.0_f64; INLINE_SLOT_CAP];
            buf[..n].copy_from_slice(&self.slots);
            buf[idx] = x;
            self.program.eval(&buf[..n])
        } else {
            let mut buf = self.slots.clone();
            buf[idx] = x;
            self.program.eval(&buf)
        }
    }

    /// Evaluates `(f(x), f'(x), f''(x))` in a single RPN pass.
    #[inline]
    pub fn eval_jet(&self, x: f64) -> Jet2 {
        let n = self.slots.len();
        if n <= INLINE_SLOT_CAP {
            let mut buf = [Dual2::constant(0.0); INLINE_SLOT_CAP];
            for (dst, &src) in buf[..n].iter_mut().zip(self.slots.iter()) {
                *dst = Dual2::constant(src);
            }
            if let Some(idx) = self.var_slot {
                buf[idx] = Dual2::variable(x);
            }
            self.program.eval(&buf[..n]).into_jet()
        } else {
            let mut buf: Vec<Dual2> = self.slots.iter().map(|&v| Dual2::constant(v)).collect();
            if let Some(idx) = self.var_slot {
                buf[idx] = Dual2::variable(x);
            }
            self.program.eval(&buf).into_jet()
        }
    }
}

/// Pre-bound 2-variable expression evaluator with zero per-call map lookups.
#[derive(Debug, Clone)]
pub struct BoundExpr2<'a> {
    program: &'a RpnProgram,
    slots: Vec<f64>,
    slot_a: Option<usize>,
    slot_b: Option<usize>,
}

impl<'a> BoundExpr2<'a> {
    pub(crate) fn new(
        program: &'a RpnProgram,
        base_vars: &HashMap<String, f64>,
        var_a: &str,
        var_b: &str,
    ) -> Self {
        Self {
            program,
            slots: build_slots_from_map(program, base_vars),
            slot_a: program.var_slot(var_a),
            slot_b: program.var_slot(var_b),
        }
    }

    #[inline]
    pub fn eval(&self, a: f64, b: f64) -> f64 {
        if self.slot_a.is_none() && self.slot_b.is_none() {
            return self.program.eval(&self.slots);
        }
        let n = self.slots.len();
        if n <= INLINE_SLOT_CAP {
            let mut buf = [0.0_f64; INLINE_SLOT_CAP];
            buf[..n].copy_from_slice(&self.slots);
            if let Some(ia) = self.slot_a {
                buf[ia] = a;
            }
            if let Some(ib) = self.slot_b {
                buf[ib] = b;
            }
            self.program.eval(&buf[..n])
        } else {
            let mut buf = self.slots.clone();
            if let Some(ia) = self.slot_a {
                buf[ia] = a;
            }
            if let Some(ib) = self.slot_b {
                buf[ib] = b;
            }
            self.program.eval(&buf)
        }
    }

    /// Evaluates `(f(a, b), ∂f/∂a, ∂f/∂b)`.
    pub fn eval_grad(&self, a: f64, b: f64) -> (f64, f64, f64) {
        let eval_dir = |var_a_diff: bool| -> Dual2 {
            let n = self.slots.len();
            if n <= INLINE_SLOT_CAP {
                let mut buf = [Dual2::constant(0.0); INLINE_SLOT_CAP];
                for (dst, &src) in buf[..n].iter_mut().zip(self.slots.iter()) {
                    *dst = Dual2::constant(src);
                }
                if let Some(ia) = self.slot_a {
                    buf[ia] = if var_a_diff {
                        Dual2::variable(a)
                    } else {
                        Dual2::constant(a)
                    };
                }
                if let Some(ib) = self.slot_b {
                    buf[ib] = if !var_a_diff {
                        Dual2::variable(b)
                    } else {
                        Dual2::constant(b)
                    };
                }
                self.program.eval(&buf[..n])
            } else {
                let mut buf: Vec<Dual2> = self.slots.iter().map(|&v| Dual2::constant(v)).collect();
                if let Some(ia) = self.slot_a {
                    buf[ia] = if var_a_diff {
                        Dual2::variable(a)
                    } else {
                        Dual2::constant(a)
                    };
                }
                if let Some(ib) = self.slot_b {
                    buf[ib] = if !var_a_diff {
                        Dual2::variable(b)
                    } else {
                        Dual2::constant(b)
                    };
                }
                self.program.eval(&buf)
            }
        };

        let ja = eval_dir(true);
        let jb = eval_dir(false);
        (ja.value, ja.d1, jb.d1)
    }
}

/// Pre-bound 3-variable expression evaluator with zero per-call map lookups.
#[derive(Debug, Clone)]
pub struct BoundExpr3<'a> {
    program: &'a RpnProgram,
    slots: Vec<f64>,
    slot_a: Option<usize>,
    slot_b: Option<usize>,
    slot_c: Option<usize>,
}

impl<'a> BoundExpr3<'a> {
    pub(crate) fn new(
        program: &'a RpnProgram,
        base_vars: &HashMap<String, f64>,
        var_a: &str,
        var_b: &str,
        var_c: &str,
    ) -> Self {
        Self {
            program,
            slots: build_slots_from_map(program, base_vars),
            slot_a: program.var_slot(var_a),
            slot_b: program.var_slot(var_b),
            slot_c: program.var_slot(var_c),
        }
    }

    #[inline]
    pub fn eval(&self, a: f64, b: f64, c: f64) -> f64 {
        if self.slot_a.is_none() && self.slot_b.is_none() && self.slot_c.is_none() {
            return self.program.eval(&self.slots);
        }
        let n = self.slots.len();
        if n <= INLINE_SLOT_CAP {
            let mut buf = [0.0_f64; INLINE_SLOT_CAP];
            buf[..n].copy_from_slice(&self.slots);
            if let Some(ia) = self.slot_a {
                buf[ia] = a;
            }
            if let Some(ib) = self.slot_b {
                buf[ib] = b;
            }
            if let Some(ic) = self.slot_c {
                buf[ic] = c;
            }
            self.program.eval(&buf[..n])
        } else {
            let mut buf = self.slots.clone();
            if let Some(ia) = self.slot_a {
                buf[ia] = a;
            }
            if let Some(ib) = self.slot_b {
                buf[ib] = b;
            }
            if let Some(ic) = self.slot_c {
                buf[ic] = c;
            }
            self.program.eval(&buf)
        }
    }
}
