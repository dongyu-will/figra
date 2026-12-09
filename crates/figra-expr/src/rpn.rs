use crate::ast::{BinaryOp, BuiltinFunc, Expr, UnaryOp};
use crate::dual::ScalarOps;
use std::f64::consts::{E, PI};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RpnOp {
    PushConst(f64),
    LoadVar(u16),
    Unary(UnaryOp),
    Binary(BinaryOp),
    Call1(BuiltinFunc),
    Call2(BuiltinFunc),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RpnProgram {
    pub(crate) ops: Vec<RpnOp>,
    pub(crate) var_names: Vec<String>,
    pub(crate) max_stack: usize,
}

impl RpnProgram {
    pub(crate) fn compile(expr: &Expr) -> Self {
        let mut ops = Vec::new();
        let mut var_names = Vec::new();
        compile_node(expr, &mut ops, &mut var_names);

        let mut depth = 0usize;
        let mut max_stack = 1usize;
        for op in &ops {
            match op {
                RpnOp::PushConst(_) | RpnOp::LoadVar(_) => {
                    depth += 1;
                    max_stack = max_stack.max(depth);
                }
                RpnOp::Unary(_) | RpnOp::Call1(_) => {}
                RpnOp::Binary(_) | RpnOp::Call2(_) => {
                    depth = depth.saturating_sub(1);
                }
            }
        }

        Self {
            ops,
            var_names,
            max_stack,
        }
    }

    #[inline]
    pub(crate) fn var_slot(&self, name: &str) -> Option<usize> {
        self.var_names.iter().position(|n| n == name)
    }

    #[inline]
    pub(crate) fn eval<T: ScalarOps>(&self, slots: &[T]) -> T {
        const INLINE_CAP: usize = 32;
        if self.max_stack <= INLINE_CAP {
            let mut stack = [T::from_f64(0.0); INLINE_CAP];
            let mut sp = 0usize;
            for &op in &self.ops {
                match op {
                    RpnOp::PushConst(v) => {
                        stack[sp] = T::from_f64(v);
                        sp += 1;
                    }
                    RpnOp::LoadVar(idx) => {
                        stack[sp] = slots
                            .get(idx as usize)
                            .copied()
                            .unwrap_or_else(|| T::from_f64(f64::NAN));
                        sp += 1;
                    }
                    RpnOp::Unary(UnaryOp::Neg) => {
                        let top = &mut stack[sp - 1];
                        *top = top.neg();
                    }
                    RpnOp::Binary(bin) => {
                        sp -= 1;
                        let rhs = stack[sp];
                        let lhs = &mut stack[sp - 1];
                        *lhs = match bin {
                            BinaryOp::Add => lhs.add(rhs),
                            BinaryOp::Sub => lhs.sub(rhs),
                            BinaryOp::Mul => lhs.mul(rhs),
                            BinaryOp::Div => lhs.div(rhs),
                            BinaryOp::Pow => lhs.pow(rhs),
                        };
                    }
                    RpnOp::Call1(func) => {
                        let top = &mut stack[sp - 1];
                        *top = T::call_unary(func, *top);
                    }
                    RpnOp::Call2(func) => {
                        sp -= 1;
                        let rhs = stack[sp];
                        let lhs = &mut stack[sp - 1];
                        *lhs = T::call_binary(func, *lhs, rhs);
                    }
                }
            }
            if sp > 0 {
                stack[sp - 1]
            } else {
                T::from_f64(f64::NAN)
            }
        } else {
            self.eval_heap(slots)
        }
    }

    #[cold]
    fn eval_heap<T: ScalarOps>(&self, slots: &[T]) -> T {
        let mut stack = Vec::with_capacity(self.max_stack);
        for &op in &self.ops {
            match op {
                RpnOp::PushConst(v) => stack.push(T::from_f64(v)),
                RpnOp::LoadVar(idx) => stack.push(
                    slots
                        .get(idx as usize)
                        .copied()
                        .unwrap_or_else(|| T::from_f64(f64::NAN)),
                ),
                RpnOp::Unary(UnaryOp::Neg) => {
                    if let Some(top) = stack.last_mut() {
                        *top = top.neg();
                    }
                }
                RpnOp::Binary(bin) => {
                    let rhs = stack.pop().unwrap_or_else(|| T::from_f64(f64::NAN));
                    if let Some(lhs) = stack.last_mut() {
                        *lhs = match bin {
                            BinaryOp::Add => lhs.add(rhs),
                            BinaryOp::Sub => lhs.sub(rhs),
                            BinaryOp::Mul => lhs.mul(rhs),
                            BinaryOp::Div => lhs.div(rhs),
                            BinaryOp::Pow => lhs.pow(rhs),
                        };
                    }
                }
                RpnOp::Call1(func) => {
                    if let Some(top) = stack.last_mut() {
                        *top = T::call_unary(func, *top);
                    }
                }
                RpnOp::Call2(func) => {
                    let rhs = stack.pop().unwrap_or_else(|| T::from_f64(f64::NAN));
                    if let Some(lhs) = stack.last_mut() {
                        *lhs = T::call_binary(func, *lhs, rhs);
                    }
                }
            }
        }
        stack.pop().unwrap_or_else(|| T::from_f64(f64::NAN))
    }
}

fn compile_node(expr: &Expr, ops: &mut Vec<RpnOp>, var_names: &mut Vec<String>) -> Option<f64> {
    match expr {
        Expr::Number(n) => {
            ops.push(RpnOp::PushConst(*n));
            Some(*n)
        }
        Expr::ConstPi => {
            ops.push(RpnOp::PushConst(PI));
            Some(PI)
        }
        Expr::ConstE => {
            ops.push(RpnOp::PushConst(E));
            Some(E)
        }
        Expr::Var(name) => {
            let slot = if let Some(idx) = var_names.iter().position(|n| n == name) {
                idx
            } else {
                let idx = var_names.len();
                var_names.push(name.clone());
                idx
            };
            ops.push(RpnOp::LoadVar(u16::try_from(slot).unwrap_or(u16::MAX)));
            None
        }
        Expr::Unary(op, inner) => {
            let mark = ops.len();
            if let Some(v) = compile_node(inner, ops, var_names) {
                let folded = match op {
                    UnaryOp::Neg => -v,
                };
                if folded.is_finite() {
                    ops.truncate(mark);
                    ops.push(RpnOp::PushConst(folded));
                    return Some(folded);
                }
            }
            ops.push(RpnOp::Unary(*op));
            None
        }
        Expr::Binary(op, lhs, rhs) => {
            let mark = ops.len();
            let lv = compile_node(lhs, ops, var_names);
            let rv = compile_node(rhs, ops, var_names);
            if let (Some(a), Some(b)) = (lv, rv) {
                let folded = match op {
                    BinaryOp::Add => a + b,
                    BinaryOp::Sub => a - b,
                    BinaryOp::Mul => a * b,
                    BinaryOp::Div => a / b,
                    BinaryOp::Pow => a.powf(b),
                };
                if folded.is_finite() {
                    ops.truncate(mark);
                    ops.push(RpnOp::PushConst(folded));
                    return Some(folded);
                }
            }
            ops.push(RpnOp::Binary(*op));
            None
        }
        Expr::Call(func, args) => {
            let mark = ops.len();
            match args.as_slice() {
                [arg0] => {
                    if let Some(a) = compile_node(arg0, ops, var_names) {
                        let folded = f64::call_unary(*func, a);
                        if folded.is_finite() {
                            ops.truncate(mark);
                            ops.push(RpnOp::PushConst(folded));
                            return Some(folded);
                        }
                    }
                    ops.push(RpnOp::Call1(*func));
                }
                [arg0, arg1] => {
                    let av = compile_node(arg0, ops, var_names);
                    let bv = compile_node(arg1, ops, var_names);
                    if let (Some(a), Some(b)) = (av, bv) {
                        let folded = f64::call_binary(*func, a, b);
                        if folded.is_finite() {
                            ops.truncate(mark);
                            ops.push(RpnOp::PushConst(folded));
                            return Some(folded);
                        }
                    }
                    ops.push(RpnOp::Call2(*func));
                }
                _ => {
                    for arg in args {
                        compile_node(arg, ops, var_names);
                    }
                }
            }
            None
        }
    }
}
