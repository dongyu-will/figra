use crate::ast::BuiltinFunc;

/// Second-order forward-mode Taylor jet `(f(x), f'(x), f''(x))`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Jet2 {
    pub value: f64,
    pub d1: f64,
    pub d2: f64,
}

impl Jet2 {
    #[inline]
    pub const fn constant(value: f64) -> Self {
        if value.is_nan() {
            Self::nan()
        } else {
            Self {
                value,
                d1: 0.0,
                d2: 0.0,
            }
        }
    }

    #[inline]
    pub const fn variable(value: f64) -> Self {
        if value.is_nan() {
            Self::nan()
        } else {
            Self {
                value,
                d1: 1.0,
                d2: 0.0,
            }
        }
    }

    #[inline]
    pub const fn nan() -> Self {
        Self {
            value: f64::NAN,
            d1: f64::NAN,
            d2: f64::NAN,
        }
    }
}

/// Internal second-order dual number that tracks whether a value depends on the active
/// differentiation variable, preventing singular composite expressions like `cbrt(x^3)` at `0`
/// from being mistaken for constants when `d1 == 0 && d2 == 0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dual2 {
    pub(crate) value: f64,
    pub(crate) d1: f64,
    pub(crate) d2: f64,
    pub(crate) active: bool,
}

impl Dual2 {
    #[inline]
    pub(crate) const fn constant(value: f64) -> Self {
        if value.is_nan() {
            Self::nan(false)
        } else {
            Self {
                value,
                d1: 0.0,
                d2: 0.0,
                active: false,
            }
        }
    }

    #[inline]
    pub(crate) const fn variable(value: f64) -> Self {
        if value.is_nan() {
            Self::nan(true)
        } else {
            Self {
                value,
                d1: 1.0,
                d2: 0.0,
                active: true,
            }
        }
    }

    #[inline]
    pub(crate) const fn nan(active: bool) -> Self {
        Self {
            value: f64::NAN,
            d1: f64::NAN,
            d2: f64::NAN,
            active,
        }
    }

    #[inline]
    pub(crate) const fn into_jet(self) -> Jet2 {
        Jet2 {
            value: self.value,
            d1: self.d1,
            d2: self.d2,
        }
    }
}

#[inline]
fn chain(a: Dual2, v: f64, g1: f64, g2: f64) -> Dual2 {
    if v.is_nan() {
        return Dual2::nan(a.active);
    }
    if !a.active {
        return Dual2::constant(v);
    }
    Dual2 {
        value: v,
        d1: g1 * a.d1,
        d2: g2 * a.d1 * a.d1 + g1 * a.d2,
        active: true,
    }
}

#[inline]
fn join_equal_minmax(a: Dual2, b: Dual2) -> Dual2 {
    let active = a.active || b.active;
    let d1 = if a.d1 == b.d1 { a.d1 } else { f64::NAN };
    let d2 = if a.d1 == b.d1 && a.d2 == b.d2 {
        a.d2
    } else {
        f64::NAN
    };
    Dual2 {
        value: a.value,
        d1,
        d2,
        active,
    }
}

pub(crate) trait ScalarOps: Copy {
    fn from_f64(v: f64) -> Self;
    fn neg(self) -> Self;
    fn add(self, rhs: Self) -> Self;
    fn sub(self, rhs: Self) -> Self;
    fn mul(self, rhs: Self) -> Self;
    fn div(self, rhs: Self) -> Self;
    fn pow(self, rhs: Self) -> Self;
    fn call_unary(func: BuiltinFunc, a: Self) -> Self;
    fn call_binary(func: BuiltinFunc, a: Self, b: Self) -> Self;
}

impl ScalarOps for f64 {
    #[inline]
    fn from_f64(v: f64) -> Self {
        v
    }

    #[inline]
    fn neg(self) -> Self {
        -self
    }

    #[inline]
    fn add(self, rhs: Self) -> Self {
        self + rhs
    }

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        self - rhs
    }

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        self * rhs
    }

    #[inline]
    fn div(self, rhs: Self) -> Self {
        self / rhs
    }

    #[inline]
    fn pow(self, rhs: Self) -> Self {
        self.powf(rhs)
    }

    #[inline]
    fn call_unary(func: BuiltinFunc, a: Self) -> Self {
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
            BuiltinFunc::Atan2 | BuiltinFunc::Min | BuiltinFunc::Max | BuiltinFunc::Pow => f64::NAN,
        }
    }

    #[inline]
    fn call_binary(func: BuiltinFunc, a: Self, b: Self) -> Self {
        match func {
            BuiltinFunc::Atan2 => a.atan2(b),
            BuiltinFunc::Min => a.min(b),
            BuiltinFunc::Max => a.max(b),
            BuiltinFunc::Pow => a.powf(b),
            _ => f64::NAN,
        }
    }
}

impl ScalarOps for Dual2 {
    #[inline]
    fn from_f64(v: f64) -> Self {
        Self::constant(v)
    }

    #[inline]
    fn neg(self) -> Self {
        if self.value.is_nan() {
            return Self::nan(self.active);
        }
        Self {
            value: -self.value,
            d1: -self.d1,
            d2: -self.d2,
            active: self.active,
        }
    }

    #[inline]
    fn add(self, rhs: Self) -> Self {
        let active = self.active || rhs.active;
        let v = self.value + rhs.value;
        if v.is_nan() {
            return Self::nan(active);
        }
        Self {
            value: v,
            d1: self.d1 + rhs.d1,
            d2: self.d2 + rhs.d2,
            active,
        }
    }

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        let active = self.active || rhs.active;
        let v = self.value - rhs.value;
        if v.is_nan() {
            return Self::nan(active);
        }
        Self {
            value: v,
            d1: self.d1 - rhs.d1,
            d2: self.d2 - rhs.d2,
            active,
        }
    }

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        let active = self.active || rhs.active;
        let v = self.value * rhs.value;
        if v.is_nan() {
            return Self::nan(active);
        }
        if !self.active && !rhs.active {
            return Self::constant(v);
        }
        if !self.active {
            return Self {
                value: v,
                d1: self.value * rhs.d1,
                d2: self.value * rhs.d2,
                active: true,
            };
        }
        if !rhs.active {
            return Self {
                value: v,
                d1: self.d1 * rhs.value,
                d2: self.d2 * rhs.value,
                active: true,
            };
        }
        Self {
            value: v,
            d1: self.d1 * rhs.value + self.value * rhs.d1,
            d2: self.d2 * rhs.value + 2.0 * self.d1 * rhs.d1 + self.value * rhs.d2,
            active: true,
        }
    }

    #[inline]
    fn div(self, rhs: Self) -> Self {
        let active = self.active || rhs.active;
        let v = self.value / rhs.value;
        if v.is_nan() {
            return Self::nan(active);
        }
        if !rhs.active {
            if !self.active {
                return Self::constant(v);
            }
            return Self {
                value: v,
                d1: self.d1 / rhs.value,
                d2: self.d2 / rhs.value,
                active: true,
            };
        }
        let inv = 1.0 / rhs.value;
        let d1 = (self.d1 - v * rhs.d1) * inv;
        let d2 = (self.d2 - 2.0 * d1 * rhs.d1 - v * rhs.d2) * inv;
        Self {
            value: v,
            d1,
            d2,
            active: true,
        }
    }

    fn pow(self, rhs: Self) -> Self {
        let active = self.active || rhs.active;
        if self.value.is_nan() || rhs.value.is_nan() {
            return Self::nan(active);
        }
        if !rhs.active {
            let p = rhs.value;
            if p == 0.0 {
                return Self::constant(1.0);
            }
            if p == 1.0 {
                return self;
            }
            if p == 2.0 {
                return Self {
                    value: self.value * self.value,
                    d1: 2.0 * self.value * self.d1,
                    d2: 2.0 * (self.d1 * self.d1 + self.value * self.d2),
                    active: self.active,
                };
            }
            let v = self.value.powf(p);
            if v.is_nan() {
                return Self::nan(self.active);
            }
            if !self.active {
                return Self::constant(v);
            }
            if self.value == 0.0 {
                return if p > 2.0 {
                    Self {
                        value: 0.0,
                        d1: 0.0,
                        d2: 0.0,
                        active: true,
                    }
                } else if p > 1.0 {
                    Self {
                        value: 0.0,
                        d1: 0.0,
                        d2: f64::NAN,
                        active: true,
                    }
                } else if p > 0.0 && self.d1 != 0.0 {
                    Self {
                        value: 0.0,
                        d1: (p * self.d1) / 0.0,
                        d2: f64::NAN,
                        active: true,
                    }
                } else {
                    Self {
                        value: v,
                        d1: f64::NAN,
                        d2: f64::NAN,
                        active: true,
                    }
                };
            }
            let g1 = p * self.value.powf(p - 1.0);
            let g2 = p * (p - 1.0) * self.value.powf(p - 2.0);
            return chain(self, v, g1, g2);
        }

        if !self.active {
            let v = self.value.powf(rhs.value);
            if v.is_nan() {
                return Self::nan(active);
            }
            if self.value > 0.0 {
                let ln_a = self.value.ln();
                let g1 = v * ln_a;
                let g2 = g1 * ln_a;
                return chain(rhs, v, g1, g2);
            }
            return Self {
                value: v,
                d1: f64::NAN,
                d2: f64::NAN,
                active,
            };
        }

        if self.value > 0.0 {
            let ln_a = Self::call_unary(BuiltinFunc::Ln, self);
            return Self::call_unary(BuiltinFunc::Exp, rhs.mul(ln_a));
        }

        Self {
            value: self.value.powf(rhs.value),
            d1: f64::NAN,
            d2: f64::NAN,
            active: true,
        }
    }

    fn call_unary(func: BuiltinFunc, a: Self) -> Self {
        match func {
            BuiltinFunc::Sin => {
                let (s, c) = a.value.sin_cos();
                chain(a, s, c, -s)
            }
            BuiltinFunc::Cos => {
                let (s, c) = a.value.sin_cos();
                chain(a, c, -s, -c)
            }
            BuiltinFunc::Tan => {
                let (s, c) = a.value.sin_cos();
                let t = s / c;
                let sec2 = 1.0 / (c * c);
                chain(a, t, sec2, 2.0 * sec2 * t)
            }
            BuiltinFunc::Cot => {
                let (s, c) = a.value.sin_cos();
                let cot = c / s;
                let csc2 = 1.0 / (s * s);
                chain(a, cot, -csc2, 2.0 * csc2 * cot)
            }
            BuiltinFunc::Sec => {
                let (s, c) = a.value.sin_cos();
                let sec = 1.0 / c;
                let tan = s / c;
                chain(a, sec, sec * tan, sec * (2.0 * tan * tan + 1.0))
            }
            BuiltinFunc::Csc => {
                let (s, c) = a.value.sin_cos();
                let csc = 1.0 / s;
                let cot = c / s;
                chain(a, csc, -csc * cot, csc * (2.0 * cot * cot + 1.0))
            }
            BuiltinFunc::Asin => {
                let v = a.value.asin();
                let rem = 1.0 - a.value * a.value;
                let denom = rem.sqrt();
                let g1 = 1.0 / denom;
                let g2 = a.value / (rem * denom);
                chain(a, v, g1, g2)
            }
            BuiltinFunc::Acos => {
                let v = a.value.acos();
                let rem = 1.0 - a.value * a.value;
                let denom = rem.sqrt();
                let g1 = -1.0 / denom;
                let g2 = -a.value / (rem * denom);
                chain(a, v, g1, g2)
            }
            BuiltinFunc::Atan => {
                let v = a.value.atan();
                let d = 1.0 + a.value * a.value;
                let g1 = 1.0 / d;
                let g2 = -2.0 * a.value / (d * d);
                chain(a, v, g1, g2)
            }
            BuiltinFunc::Sinh => {
                let sh = a.value.sinh();
                let ch = a.value.cosh();
                chain(a, sh, ch, sh)
            }
            BuiltinFunc::Cosh => {
                let ch = a.value.cosh();
                let sh = a.value.sinh();
                chain(a, ch, sh, ch)
            }
            BuiltinFunc::Tanh => {
                let th = a.value.tanh();
                let ch = a.value.cosh();
                let sech2 = 1.0 / (ch * ch);
                chain(a, th, sech2, -2.0 * sech2 * th)
            }
            BuiltinFunc::Ln => {
                let v = a.value.ln();
                let inv = 1.0 / a.value;
                chain(a, v, inv, -inv * inv)
            }
            BuiltinFunc::Log | BuiltinFunc::Log10 => {
                let v = a.value.log10();
                let k = std::f64::consts::LOG10_E;
                let inv = 1.0 / a.value;
                chain(a, v, k * inv, -k * inv * inv)
            }
            BuiltinFunc::Log2 => {
                let v = a.value.log2();
                let k = std::f64::consts::LOG2_E;
                let inv = 1.0 / a.value;
                chain(a, v, k * inv, -k * inv * inv)
            }
            BuiltinFunc::Exp => {
                let e = a.value.exp();
                chain(a, e, e, e)
            }
            BuiltinFunc::Sqrt => {
                if a.value.is_nan() || a.value < 0.0 {
                    return Self::nan(a.active);
                }
                if a.value == 0.0 {
                    if !a.active {
                        return Self::constant(0.0);
                    }
                    let d1 = if a.d1 != 0.0 {
                        (0.5 * a.d1) / 0.0
                    } else {
                        f64::NAN
                    };
                    return Self {
                        value: 0.0,
                        d1,
                        d2: f64::NAN,
                        active: true,
                    };
                }
                let r = a.value.sqrt();
                let g1 = 0.5 / r;
                let g2 = -0.25 / (r * a.value);
                chain(a, r, g1, g2)
            }
            BuiltinFunc::Cbrt => {
                if a.value.is_nan() {
                    return Self::nan(a.active);
                }
                if a.value == 0.0 {
                    if !a.active {
                        return Self::constant(0.0);
                    }
                    let d1 = if a.d1 != 0.0 { a.d1 / 0.0 } else { f64::NAN };
                    return Self {
                        value: 0.0,
                        d1,
                        d2: f64::NAN,
                        active: true,
                    };
                }
                let r = a.value.cbrt();
                let r2 = r * r;
                let g1 = 1.0 / (3.0 * r2);
                let g2 = -2.0 / (9.0 * r2 * r2 * r);
                chain(a, r, g1, g2)
            }
            BuiltinFunc::Abs => {
                if a.value.is_nan() {
                    Self::nan(a.active)
                } else if a.value > 0.0 {
                    a
                } else if a.value < 0.0 {
                    a.neg()
                } else if !a.active {
                    Self::constant(0.0)
                } else {
                    Self {
                        value: 0.0,
                        d1: f64::NAN,
                        d2: f64::NAN,
                        active: true,
                    }
                }
            }
            BuiltinFunc::Floor => {
                if a.value.is_nan() {
                    return Self::nan(a.active);
                }
                let v = a.value.floor();
                if a.value.fract() == 0.0 && a.active {
                    Self {
                        value: v,
                        d1: f64::NAN,
                        d2: f64::NAN,
                        active: true,
                    }
                } else {
                    Self {
                        value: v,
                        d1: 0.0,
                        d2: 0.0,
                        active: a.active,
                    }
                }
            }
            BuiltinFunc::Ceil => {
                if a.value.is_nan() {
                    return Self::nan(a.active);
                }
                let v = a.value.ceil();
                if a.value.fract() == 0.0 && a.active {
                    Self {
                        value: v,
                        d1: f64::NAN,
                        d2: f64::NAN,
                        active: true,
                    }
                } else {
                    Self {
                        value: v,
                        d1: 0.0,
                        d2: 0.0,
                        active: a.active,
                    }
                }
            }
            BuiltinFunc::Sign => {
                if a.value.is_nan() {
                    return Self::nan(a.active);
                }
                let v = f64::call_unary(BuiltinFunc::Sign, a.value);
                if a.value == 0.0 && a.active {
                    Self {
                        value: v,
                        d1: f64::NAN,
                        d2: f64::NAN,
                        active: true,
                    }
                } else {
                    Self {
                        value: v,
                        d1: 0.0,
                        d2: 0.0,
                        active: a.active,
                    }
                }
            }
            BuiltinFunc::Atan2 | BuiltinFunc::Min | BuiltinFunc::Max | BuiltinFunc::Pow => {
                Self::nan(a.active)
            }
        }
    }

    fn call_binary(func: BuiltinFunc, a: Self, b: Self) -> Self {
        let active = a.active || b.active;
        match func {
            BuiltinFunc::Atan2 => {
                let v = a.value.atan2(b.value);
                if v.is_nan() {
                    return Self::nan(active);
                }
                if !active {
                    return Self::constant(v);
                }
                let r2 = a.value * a.value + b.value * b.value;
                if r2 == 0.0 {
                    return Self::nan(true);
                }
                let num = b.value * a.d1 - a.value * b.d1;
                let d1 = num / r2;
                let num_d1 = b.value * a.d2 - a.value * b.d2;
                let r2_d1 = 2.0 * (b.value * b.d1 + a.value * a.d1);
                let d2 = (num_d1 - d1 * r2_d1) / r2;
                Self {
                    value: v,
                    d1,
                    d2,
                    active: true,
                }
            }
            BuiltinFunc::Min => match (a.value.is_nan(), b.value.is_nan()) {
                (true, true) => Self::nan(active),
                (true, false) => b,
                (false, true) => a,
                (false, false) => {
                    if a.value < b.value {
                        a
                    } else if b.value < a.value {
                        b
                    } else {
                        join_equal_minmax(a, b)
                    }
                }
            },
            BuiltinFunc::Max => match (a.value.is_nan(), b.value.is_nan()) {
                (true, true) => Self::nan(active),
                (true, false) => b,
                (false, true) => a,
                (false, false) => {
                    if a.value > b.value {
                        a
                    } else if b.value > a.value {
                        b
                    } else {
                        join_equal_minmax(a, b)
                    }
                }
            },
            BuiltinFunc::Pow => a.pow(b),
            _ => Self::nan(active),
        }
    }
}

/// Internal first-order two-variable dual number `(f(a, b), ∂f/∂a, ∂f/∂b)` with independent
/// activity tracking per differentiation variable to match `Dual2` singularity and `NaN` rules
/// in a single RPN pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DualGrad2 {
    pub(crate) value: f64,
    pub(crate) da: f64,
    pub(crate) db: f64,
    pub(crate) active_a: bool,
    pub(crate) active_b: bool,
}

impl DualGrad2 {
    #[inline]
    pub(crate) const fn constant(value: f64) -> Self {
        if value.is_nan() {
            Self::nan(false, false)
        } else {
            Self {
                value,
                da: 0.0,
                db: 0.0,
                active_a: false,
                active_b: false,
            }
        }
    }

    #[inline]
    pub(crate) const fn var_a(value: f64) -> Self {
        if value.is_nan() {
            Self::nan(true, false)
        } else {
            Self {
                value,
                da: 1.0,
                db: 0.0,
                active_a: true,
                active_b: false,
            }
        }
    }

    #[inline]
    pub(crate) const fn var_b(value: f64) -> Self {
        if value.is_nan() {
            Self::nan(false, true)
        } else {
            Self {
                value,
                da: 0.0,
                db: 1.0,
                active_a: false,
                active_b: true,
            }
        }
    }

    #[inline]
    pub(crate) const fn nan(active_a: bool, active_b: bool) -> Self {
        Self {
            value: f64::NAN,
            da: f64::NAN,
            db: f64::NAN,
            active_a,
            active_b,
        }
    }
}

#[inline]
fn chain_grad(a: DualGrad2, v: f64, g1: f64) -> DualGrad2 {
    if v.is_nan() {
        return DualGrad2::nan(a.active_a, a.active_b);
    }
    DualGrad2 {
        value: v,
        da: if a.active_a { g1 * a.da } else { 0.0 },
        db: if a.active_b { g1 * a.db } else { 0.0 },
        active_a: a.active_a,
        active_b: a.active_b,
    }
}

#[inline]
fn mul_grad_dir(av: f64, ad: f64, a_act: bool, bv: f64, bd: f64, b_act: bool) -> f64 {
    if !a_act && !b_act {
        0.0
    } else if !a_act {
        av * bd
    } else if !b_act {
        ad * bv
    } else {
        ad * bv + av * bd
    }
}

#[inline]
fn div_grad_dir(v: f64, ad: f64, a_act: bool, bv: f64, bd: f64, b_act: bool) -> f64 {
    if !b_act {
        if !a_act { 0.0 } else { ad / bv }
    } else {
        (ad - v * bd) * (1.0 / bv)
    }
}

#[inline]
fn pow_grad_dir(
    av: f64,
    ad: f64,
    a_act: bool,
    bv: f64,
    bd: f64,
    b_act: bool,
    v: f64,
) -> (f64, bool) {
    if !b_act {
        if bv == 0.0 {
            return (0.0, false);
        }
        if bv == 1.0 {
            return (ad, a_act);
        }
        if bv == 2.0 {
            return (2.0 * av * ad, a_act);
        }
        if !a_act {
            return (0.0, false);
        }
        if av == 0.0 {
            return if bv > 1.0 {
                (0.0, true)
            } else if bv > 0.0 && ad != 0.0 {
                ((bv * ad) / 0.0, true)
            } else {
                (f64::NAN, true)
            };
        }
        let g1 = bv * av.powf(bv - 1.0);
        return (g1 * ad, true);
    }

    if !a_act {
        return if av > 0.0 {
            (v * av.ln() * bd, true)
        } else {
            (f64::NAN, true)
        };
    }

    if av > 0.0 {
        let ln_a = av.ln();
        let prod_d1 = bd * ln_a + bv * (ad / av);
        (v * prod_d1, true)
    } else {
        (f64::NAN, true)
    }
}

#[inline]
fn join_equal_minmax_grad(a: DualGrad2, b: DualGrad2) -> DualGrad2 {
    DualGrad2 {
        value: a.value,
        da: if a.da == b.da { a.da } else { f64::NAN },
        db: if a.db == b.db { a.db } else { f64::NAN },
        active_a: a.active_a || b.active_a,
        active_b: a.active_b || b.active_b,
    }
}

impl ScalarOps for DualGrad2 {
    #[inline]
    fn from_f64(v: f64) -> Self {
        Self::constant(v)
    }

    #[inline]
    fn neg(self) -> Self {
        if self.value.is_nan() {
            return Self::nan(self.active_a, self.active_b);
        }
        Self {
            value: -self.value,
            da: -self.da,
            db: -self.db,
            active_a: self.active_a,
            active_b: self.active_b,
        }
    }

    #[inline]
    fn add(self, rhs: Self) -> Self {
        let active_a = self.active_a || rhs.active_a;
        let active_b = self.active_b || rhs.active_b;
        let v = self.value + rhs.value;
        if v.is_nan() {
            return Self::nan(active_a, active_b);
        }
        Self {
            value: v,
            da: self.da + rhs.da,
            db: self.db + rhs.db,
            active_a,
            active_b,
        }
    }

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        let active_a = self.active_a || rhs.active_a;
        let active_b = self.active_b || rhs.active_b;
        let v = self.value - rhs.value;
        if v.is_nan() {
            return Self::nan(active_a, active_b);
        }
        Self {
            value: v,
            da: self.da - rhs.da,
            db: self.db - rhs.db,
            active_a,
            active_b,
        }
    }

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        let active_a = self.active_a || rhs.active_a;
        let active_b = self.active_b || rhs.active_b;
        let v = self.value * rhs.value;
        if v.is_nan() {
            return Self::nan(active_a, active_b);
        }
        Self {
            value: v,
            da: mul_grad_dir(
                self.value,
                self.da,
                self.active_a,
                rhs.value,
                rhs.da,
                rhs.active_a,
            ),
            db: mul_grad_dir(
                self.value,
                self.db,
                self.active_b,
                rhs.value,
                rhs.db,
                rhs.active_b,
            ),
            active_a,
            active_b,
        }
    }

    #[inline]
    fn div(self, rhs: Self) -> Self {
        let active_a = self.active_a || rhs.active_a;
        let active_b = self.active_b || rhs.active_b;
        let v = self.value / rhs.value;
        if v.is_nan() {
            return Self::nan(active_a, active_b);
        }
        Self {
            value: v,
            da: div_grad_dir(v, self.da, self.active_a, rhs.value, rhs.da, rhs.active_a),
            db: div_grad_dir(v, self.db, self.active_b, rhs.value, rhs.db, rhs.active_b),
            active_a,
            active_b,
        }
    }

    fn pow(self, rhs: Self) -> Self {
        let active_a = self.active_a || rhs.active_a;
        let active_b = self.active_b || rhs.active_b;
        if self.value.is_nan() || rhs.value.is_nan() {
            return Self::nan(active_a, active_b);
        }
        if !rhs.active_a && !rhs.active_b {
            let p = rhs.value;
            if p == 0.0 {
                return Self::constant(1.0);
            }
            if p == 1.0 {
                return self;
            }
            if p == 2.0 {
                return Self {
                    value: self.value * self.value,
                    da: 2.0 * self.value * self.da,
                    db: 2.0 * self.value * self.db,
                    active_a: self.active_a,
                    active_b: self.active_b,
                };
            }
            let v = self.value.powf(p);
            if v.is_nan() {
                return Self::nan(self.active_a, self.active_b);
            }
            if !self.active_a && !self.active_b {
                return Self::constant(v);
            }
            if self.value != 0.0 {
                let g1 = p * self.value.powf(p - 1.0);
                return chain_grad(self, v, g1);
            }
            let (da, aa) = pow_grad_dir(self.value, self.da, self.active_a, p, 0.0, false, v);
            let (db, ab) = pow_grad_dir(self.value, self.db, self.active_b, p, 0.0, false, v);
            return Self {
                value: v,
                da,
                db,
                active_a: aa,
                active_b: ab,
            };
        }

        let v = self.value.powf(rhs.value);
        if v.is_nan() {
            return Self::nan(active_a, active_b);
        }
        let (da, aa) = pow_grad_dir(
            self.value,
            self.da,
            self.active_a,
            rhs.value,
            rhs.da,
            rhs.active_a,
            v,
        );
        let (db, ab) = pow_grad_dir(
            self.value,
            self.db,
            self.active_b,
            rhs.value,
            rhs.db,
            rhs.active_b,
            v,
        );
        Self {
            value: v,
            da,
            db,
            active_a: aa,
            active_b: ab,
        }
    }

    fn call_unary(func: BuiltinFunc, a: Self) -> Self {
        match func {
            BuiltinFunc::Sin => {
                let (s, c) = a.value.sin_cos();
                chain_grad(a, s, c)
            }
            BuiltinFunc::Cos => {
                let (s, c) = a.value.sin_cos();
                chain_grad(a, c, -s)
            }
            BuiltinFunc::Tan => {
                let (s, c) = a.value.sin_cos();
                chain_grad(a, s / c, 1.0 / (c * c))
            }
            BuiltinFunc::Cot => {
                let (s, c) = a.value.sin_cos();
                chain_grad(a, c / s, -1.0 / (s * s))
            }
            BuiltinFunc::Sec => {
                let (s, c) = a.value.sin_cos();
                let sec = 1.0 / c;
                chain_grad(a, sec, sec * (s / c))
            }
            BuiltinFunc::Csc => {
                let (s, c) = a.value.sin_cos();
                let csc = 1.0 / s;
                chain_grad(a, csc, -csc * (c / s))
            }
            BuiltinFunc::Asin => {
                let v = a.value.asin();
                let g1 = 1.0 / (1.0 - a.value * a.value).sqrt();
                chain_grad(a, v, g1)
            }
            BuiltinFunc::Acos => {
                let v = a.value.acos();
                let g1 = -1.0 / (1.0 - a.value * a.value).sqrt();
                chain_grad(a, v, g1)
            }
            BuiltinFunc::Atan => {
                let v = a.value.atan();
                let g1 = 1.0 / (1.0 + a.value * a.value);
                chain_grad(a, v, g1)
            }
            BuiltinFunc::Sinh => chain_grad(a, a.value.sinh(), a.value.cosh()),
            BuiltinFunc::Cosh => chain_grad(a, a.value.cosh(), a.value.sinh()),
            BuiltinFunc::Tanh => {
                let th = a.value.tanh();
                let ch = a.value.cosh();
                chain_grad(a, th, 1.0 / (ch * ch))
            }
            BuiltinFunc::Ln => chain_grad(a, a.value.ln(), 1.0 / a.value),
            BuiltinFunc::Log | BuiltinFunc::Log10 => {
                chain_grad(a, a.value.log10(), std::f64::consts::LOG10_E / a.value)
            }
            BuiltinFunc::Log2 => chain_grad(a, a.value.log2(), std::f64::consts::LOG2_E / a.value),
            BuiltinFunc::Exp => {
                let e = a.value.exp();
                chain_grad(a, e, e)
            }
            BuiltinFunc::Sqrt => {
                if a.value.is_nan() || a.value < 0.0 {
                    return Self::nan(a.active_a, a.active_b);
                }
                if a.value == 0.0 {
                    let da = if !a.active_a {
                        0.0
                    } else if a.da != 0.0 {
                        (0.5 * a.da) / 0.0
                    } else {
                        f64::NAN
                    };
                    let db = if !a.active_b {
                        0.0
                    } else if a.db != 0.0 {
                        (0.5 * a.db) / 0.0
                    } else {
                        f64::NAN
                    };
                    return Self {
                        value: 0.0,
                        da,
                        db,
                        active_a: a.active_a,
                        active_b: a.active_b,
                    };
                }
                let r = a.value.sqrt();
                chain_grad(a, r, 0.5 / r)
            }
            BuiltinFunc::Cbrt => {
                if a.value.is_nan() {
                    return Self::nan(a.active_a, a.active_b);
                }
                if a.value == 0.0 {
                    let da = if !a.active_a {
                        0.0
                    } else if a.da != 0.0 {
                        a.da / 0.0
                    } else {
                        f64::NAN
                    };
                    let db = if !a.active_b {
                        0.0
                    } else if a.db != 0.0 {
                        a.db / 0.0
                    } else {
                        f64::NAN
                    };
                    return Self {
                        value: 0.0,
                        da,
                        db,
                        active_a: a.active_a,
                        active_b: a.active_b,
                    };
                }
                let r = a.value.cbrt();
                chain_grad(a, r, 1.0 / (3.0 * r * r))
            }
            BuiltinFunc::Abs => {
                if a.value.is_nan() {
                    Self::nan(a.active_a, a.active_b)
                } else if a.value > 0.0 {
                    a
                } else if a.value < 0.0 {
                    a.neg()
                } else {
                    Self {
                        value: 0.0,
                        da: if a.active_a { f64::NAN } else { 0.0 },
                        db: if a.active_b { f64::NAN } else { 0.0 },
                        active_a: a.active_a,
                        active_b: a.active_b,
                    }
                }
            }
            BuiltinFunc::Floor => {
                if a.value.is_nan() {
                    return Self::nan(a.active_a, a.active_b);
                }
                let v = a.value.floor();
                let is_int = a.value.fract() == 0.0;
                Self {
                    value: v,
                    da: if is_int && a.active_a { f64::NAN } else { 0.0 },
                    db: if is_int && a.active_b { f64::NAN } else { 0.0 },
                    active_a: a.active_a,
                    active_b: a.active_b,
                }
            }
            BuiltinFunc::Ceil => {
                if a.value.is_nan() {
                    return Self::nan(a.active_a, a.active_b);
                }
                let v = a.value.ceil();
                let is_int = a.value.fract() == 0.0;
                Self {
                    value: v,
                    da: if is_int && a.active_a { f64::NAN } else { 0.0 },
                    db: if is_int && a.active_b { f64::NAN } else { 0.0 },
                    active_a: a.active_a,
                    active_b: a.active_b,
                }
            }
            BuiltinFunc::Sign => {
                if a.value.is_nan() {
                    return Self::nan(a.active_a, a.active_b);
                }
                let v = f64::call_unary(BuiltinFunc::Sign, a.value);
                let is_zero = a.value == 0.0;
                Self {
                    value: v,
                    da: if is_zero && a.active_a { f64::NAN } else { 0.0 },
                    db: if is_zero && a.active_b { f64::NAN } else { 0.0 },
                    active_a: a.active_a,
                    active_b: a.active_b,
                }
            }
            BuiltinFunc::Atan2 | BuiltinFunc::Min | BuiltinFunc::Max | BuiltinFunc::Pow => {
                Self::nan(a.active_a, a.active_b)
            }
        }
    }

    fn call_binary(func: BuiltinFunc, a: Self, b: Self) -> Self {
        let active_a = a.active_a || b.active_a;
        let active_b = a.active_b || b.active_b;
        match func {
            BuiltinFunc::Atan2 => {
                let v = a.value.atan2(b.value);
                if v.is_nan() {
                    return Self::nan(active_a, active_b);
                }
                if !active_a && !active_b {
                    return Self::constant(v);
                }
                let r2 = a.value * a.value + b.value * b.value;
                if r2 == 0.0 {
                    return Self::nan(active_a, active_b);
                }
                let da = if active_a {
                    (b.value * a.da - a.value * b.da) / r2
                } else {
                    0.0
                };
                let db = if active_b {
                    (b.value * a.db - a.value * b.db) / r2
                } else {
                    0.0
                };
                Self {
                    value: v,
                    da,
                    db,
                    active_a,
                    active_b,
                }
            }
            BuiltinFunc::Min => match (a.value.is_nan(), b.value.is_nan()) {
                (true, true) => Self::nan(active_a, active_b),
                (true, false) => b,
                (false, true) => a,
                (false, false) => {
                    if a.value < b.value {
                        a
                    } else if b.value < a.value {
                        b
                    } else {
                        join_equal_minmax_grad(a, b)
                    }
                }
            },
            BuiltinFunc::Max => match (a.value.is_nan(), b.value.is_nan()) {
                (true, true) => Self::nan(active_a, active_b),
                (true, false) => b,
                (false, true) => a,
                (false, false) => {
                    if a.value > b.value {
                        a
                    } else if b.value > a.value {
                        b
                    } else {
                        join_equal_minmax_grad(a, b)
                    }
                }
            },
            BuiltinFunc::Pow => a.pow(b),
            _ => Self::nan(active_a, active_b),
        }
    }
}
