use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinFunc {
    Sin,
    Cos,
    Tan,
    Cot,
    Sec,
    Csc,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sinh,
    Cosh,
    Tanh,
    Ln,
    Log,
    Log10,
    Log2,
    Exp,
    Sqrt,
    Cbrt,
    Abs,
    Floor,
    Ceil,
    Sign,
    Min,
    Max,
    Pow,
}

impl BuiltinFunc {
    pub fn from_name(name: &str) -> Option<(Self, usize)> {
        match name {
            "sin" => Some((Self::Sin, 1)),
            "cos" => Some((Self::Cos, 1)),
            "asin" | "arcsin" => Some((Self::Asin, 1)),
            "acos" | "arccos" => Some((Self::Acos, 1)),
            "atan" | "arctan" => Some((Self::Atan, 1)),
            "atan2" => Some((Self::Atan2, 2)),
            "sinh" | "sh" => Some((Self::Sinh, 1)),
            "cosh" | "ch" => Some((Self::Cosh, 1)),
            "tanh" | "th" => Some((Self::Tanh, 1)),
            "tan" | "tg" => Some((Self::Tan, 1)),
            "cot" | "ctg" => Some((Self::Cot, 1)),
            "sec" => Some((Self::Sec, 1)),
            "csc" => Some((Self::Csc, 1)),
            "ln" => Some((Self::Ln, 1)),
            "log" => Some((Self::Log, 1)),
            "log10" | "lg" => Some((Self::Log10, 1)),
            "log2" => Some((Self::Log2, 1)),
            "exp" => Some((Self::Exp, 1)),
            "sqrt" => Some((Self::Sqrt, 1)),
            "cbrt" => Some((Self::Cbrt, 1)),
            "abs" => Some((Self::Abs, 1)),
            "floor" => Some((Self::Floor, 1)),
            "ceil" => Some((Self::Ceil, 1)),
            "sign" | "sgn" => Some((Self::Sign, 1)),
            "min" => Some((Self::Min, 2)),
            "max" => Some((Self::Max, 2)),
            "pow" => Some((Self::Pow, 2)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    ConstPi,
    ConstE,
    Var(String),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Call(BuiltinFunc, Vec<Expr>),
}

impl Expr {
    pub fn collect_vars(&self, out: &mut HashSet<String>) {
        match self {
            Self::Number(_) | Self::ConstPi | Self::ConstE => {}
            Self::Var(name) => {
                out.insert(name.clone());
            }
            Self::Unary(_, inner) => inner.collect_vars(out),
            Self::Binary(_, lhs, rhs) => {
                lhs.collect_vars(out);
                rhs.collect_vars(out);
            }
            Self::Call(_, args) => {
                for arg in args {
                    arg.collect_vars(out);
                }
            }
        }
    }

    pub fn variables(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        self.collect_vars(&mut out);
        out
    }
}
