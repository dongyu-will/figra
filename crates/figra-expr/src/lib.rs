#![forbid(unsafe_code)]

pub mod ast;
pub mod calculus;
pub mod eval;
pub mod implicit;
pub mod lexer;
pub mod normalize;
pub mod parser;
pub mod region;
pub mod sampler;

pub use ast::{BinaryOp, BuiltinFunc, Expr, UnaryOp};
pub use calculus::{derivative_1, derivative_2, find_extremum, find_roots, integrate_simpson};
pub use eval::{EvalEnv, eval_expr, eval_with_map, eval_with_var, eval_with_xy};
pub use implicit::sample_implicit;
pub use lexer::ExprError;
pub use normalize::normalize_expr;
pub use region::{
    LinearCoeffs, clip_polygon_half_plane, inspect_linear_xy, sample_inequality_regions,
};
pub use sampler::{SamplePoint, SamplerConfig, sample_function, sample_parametric, sample_polar};

use std::collections::{HashMap, HashSet};

/// Compiled mathematical expression wrapper.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledExpr {
    ast: Expr,
}

impl CompiledExpr {
    pub fn parse(src: &str) -> Result<Self, ExprError> {
        Ok(Self {
            ast: parser::parse_expr(src)?,
        })
    }

    pub fn eval(&self, env: &EvalEnv<'_>) -> f64 {
        eval_expr(&self.ast, env)
    }

    pub fn eval_with_map(&self, vars: &HashMap<String, f64>) -> f64 {
        eval_with_map(&self.ast, vars)
    }

    pub fn eval_with_var(&self, base_vars: &HashMap<String, f64>, var: &str, value: f64) -> f64 {
        eval_with_var(&self.ast, base_vars, var, value)
    }

    pub fn eval_with_xy(&self, base_vars: &HashMap<String, f64>, x: f64, y: f64) -> f64 {
        eval_with_xy(&self.ast, base_vars, x, y)
    }

    pub fn variables(&self) -> HashSet<String> {
        self.ast.variables()
    }

    pub fn as_linear_xy(&self, base_vars: &HashMap<String, f64>) -> Option<LinearCoeffs> {
        inspect_linear_xy(&self.ast, base_vars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn precedence_unary_neg_and_power() {
        let e1 = CompiledExpr::parse("-x^2").unwrap();
        let mut env = EvalEnv::new();
        env.set("x", 2.0);
        assert!((e1.eval(&env) - (-4.0)).abs() < 1e-12);

        let e2 = CompiledExpr::parse("e^-x^2").unwrap();
        assert!((e2.eval(&env) - (-4.0_f64).exp()).abs() < 1e-12);

        let e3 = CompiledExpr::parse("2^3^2").unwrap();
        assert!((e3.eval(&EvalEnv::new()) - 512.0).abs() < 1e-12);
    }

    #[test]
    fn implicit_multiplication_and_builtins() {
        let e = CompiledExpr::parse("2sin(pi/6) + 3(1 + 2)").unwrap();
        assert!((e.eval(&EvalEnv::new()) - 10.0).abs() < 1e-12);
    }

    #[test]
    fn derivative_and_integral_accuracy() {
        let f = |x: f64| x.powi(3) / 3.0 - x + 2.0 / 3.0;
        let d1 = derivative_1(&f, 1.5);
        assert!((d1 - 1.25).abs() < 1e-9);
        let d2 = derivative_2(&f, 1.5);
        assert!((d2 - 3.0).abs() < 1e-7);

        let area = integrate_simpson(&|x| (x + 2.0) - x * x, -1.0, 2.0, 1e-10).unwrap();
        assert!((area - 4.5).abs() < 1e-9);

        let normal_cdf_1sigma = integrate_simpson(
            &|x| (-0.5 * x * x).exp() / (2.0 * PI).sqrt(),
            -1.0,
            1.0,
            1e-9,
        )
        .unwrap();
        assert!((normal_cdf_1sigma - 0.682689492).abs() < 1e-6);
    }

    #[test]
    fn asymptote_splits_cleanly_without_bridges() {
        let cfg = SamplerConfig {
            x_range: [-3.0, 5.0],
            y_visible: [-6.0, 6.0],
            scale_x: 70.0,
            scale_y: 30.0,
            ..Default::default()
        };
        let branches = sample_function(&|x| x / (x - 1.0), &cfg);
        assert_eq!(branches.len(), 2, "x/(x-1) must split into 2 branches");
        assert!(branches[0].last().unwrap().x < 1.0);
        assert!(branches[1].first().unwrap().x > 1.0);

        let tan_cfg = SamplerConfig {
            x_range: [-PI, PI],
            y_visible: [-5.0, 5.0],
            scale_x: 80.0,
            scale_y: 40.0,
            ..Default::default()
        };
        let tan_branches = sample_function(&|x| x.tan(), &tan_cfg);
        assert_eq!(
            tan_branches.len(),
            3,
            "tan(x) on [-pi, pi] must split into 3 branches"
        );
        for b in &tan_branches {
            for w in b.windows(2) {
                assert!(
                    (w[1].y - w[0].y).abs() < 20.0,
                    "no huge vertical jump inside a branch"
                );
            }
        }
    }

    #[test]
    fn implicit_marching_squares_circle_hyperbola_and_folium() {
        let circ = sample_implicit(
            &|x, y| x * x + y * y - 1.0,
            [-1.5, 1.5],
            [-1.5, 1.5],
            48,
            48,
        );
        assert_eq!(circ.len(), 1, "unit circle should chain into 1 closed loop");
        assert!(circ[0].len() > 40);
        for p in &circ[0] {
            assert!((p.x * p.x + p.y * p.y - 1.0).abs() < 1e-2);
        }

        let hyp = sample_implicit(
            &|x, y| x * x - y * y - 1.0,
            [-3.0, 3.0],
            [-3.0, 3.0],
            64,
            64,
        );
        assert_eq!(hyp.len(), 2, "hyperbola should produce 2 branches");

        let fol = sample_implicit(
            &|x, y| x.powi(3) + y.powi(3) - 3.0 * 1.2 * x * y,
            [-3.0, 3.0],
            [-3.0, 3.0],
            72,
            72,
        );
        assert!(!fol.is_empty());
        assert!(fol.iter().all(|b| b.len() >= 2));
    }

    #[test]
    fn linear_inspection_and_half_plane_clipping() {
        let vars = HashMap::from([("k".to_owned(), 2.0)]);
        let lin = CompiledExpr::parse("k*x - 3*y + 4").unwrap();
        let coeffs = lin.as_linear_xy(&vars).expect("must be linear");
        assert!((coeffs.a - 2.0).abs() < 1e-12);
        assert!((coeffs.b - (-3.0)).abs() < 1e-12);
        assert!((coeffs.c - 4.0).abs() < 1e-12);

        let nonlin = CompiledExpr::parse("x*y - 1").unwrap();
        assert!(nonlin.as_linear_xy(&vars).is_none());

        // Triangle: x >= 0 (-x <= 0), y >= 0 (-y <= 0), x + y <= 2 (x + y - 2 <= 0)
        let mut poly = vec![[-1.0, -1.0], [4.0, -1.0], [4.0, 4.0], [-1.0, 4.0]];
        poly = clip_polygon_half_plane(&poly, -1.0, 0.0, 0.0);
        poly = clip_polygon_half_plane(&poly, 0.0, -1.0, 0.0);
        poly = clip_polygon_half_plane(&poly, 1.0, 1.0, -2.0);
        assert_eq!(poly.len(), 3);
        let area: f64 = (0..poly.len())
            .map(|i| {
                let p = poly[i];
                let q = poly[(i + 1) % poly.len()];
                0.5 * (p[0] * q[1] - q[0] * p[1])
            })
            .sum();
        assert!((area.abs() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn nonlinear_inequality_regions_close_cleanly() {
        // Unit disk: x^2 + y^2 - 1 <= 0
        let loops = sample_inequality_regions(
            &|x, y| x * x + y * y - 1.0,
            [-2.0, 2.0],
            [-2.0, 2.0],
            64,
            64,
        );
        assert_eq!(loops.len(), 1);
        assert!(loops[0].len() > 40);

        // Lens intersection of two disks clipped against viewport edge
        let lens = sample_inequality_regions(
            &|x, y| {
                let c1 = (x - 0.5).powi(2) + y * y - 1.0;
                let c2 = (x + 0.5).powi(2) + y * y - 1.0;
                c1.max(c2)
            },
            [-2.0, 2.0],
            [-2.0, 2.0],
            64,
            64,
        );
        assert_eq!(lens.len(), 1);

        // Parabola + line: y >= x^2 and y <= x + 2
        let para = sample_inequality_regions(
            &|x, y| (x * x - y).max(y - x - 2.0),
            [-2.0, 3.0],
            [-1.0, 5.0],
            72,
            72,
        );
        assert_eq!(para.len(), 1);
    }

    #[test]
    fn tangential_touch_root_is_detected() {
        let roots = find_roots(&|x| (x - 0.1).powi(2), -1.0, 1.0, 128);
        assert_eq!(roots.len(), 1, "expected tangential root near 0.1");
        assert!((roots[0] - 0.1).abs() < 1e-5);
    }

    #[test]
    fn llm_friendly_latex_and_unicode_expressions() {
        let mut env = EvalEnv::new();
        env.set("x", 2.0);

        let e_pow = CompiledExpr::parse("x**2 + 1").unwrap();
        assert!((e_pow.eval(&env) - 5.0).abs() < 1e-12);

        let e_abs = CompiledExpr::parse("|x - 5| + 2|x|").unwrap();
        assert!((e_abs.eval(&env) - 7.0).abs() < 1e-12);

        let e_nested_abs = CompiledExpr::parse("||x - 5| - 1|").unwrap();
        assert!((e_nested_abs.eval(&env) - 2.0).abs() < 1e-12);

        let e_latex = CompiledExpr::parse(r"e^{-x}\sin x + \frac{1}{x-1}").unwrap();
        let expected = (-2.0_f64).exp() * 2.0_f64.sin() + 1.0;
        assert!((e_latex.eval(&env) - expected).abs() < 1e-12);

        let e_sqrt = CompiledExpr::parse(r"\sqrt{x + 2} + \sqrt[3]{8}").unwrap();
        assert!((e_sqrt.eval(&env) - 4.0).abs() < 1e-12);

        let e_cbrt_neg = CompiledExpr::parse(r"\sqrt[3]{x}").unwrap();
        let mut neg8 = EvalEnv::new();
        neg8.set("x", -8.0);
        assert!((e_cbrt_neg.eval(&neg8) - (-2.0)).abs() < 1e-12);
        neg8.set("x", 0.0);
        assert!((e_cbrt_neg.eval(&neg8) - 0.0).abs() < 1e-12);

        let e_fifth_neg = CompiledExpr::parse(r"\sqrt[5]{x}").unwrap();
        let mut neg32 = EvalEnv::new();
        neg32.set("x", -32.0);
        assert!((e_fifth_neg.eval(&neg32) - (-2.0)).abs() < 1e-12);

        let e_uni = CompiledExpr::parse("x² − 3·x + 2π").unwrap();
        assert!((e_uni.eval(&env) - (4.0 - 6.0 + 2.0 * PI)).abs() < 1e-12);

        let e_trig_pow = CompiledExpr::parse(r"\sin^2 x + \cos^2(x)").unwrap();
        assert!((e_trig_pow.eval(&env) - 1.0).abs() < 1e-12);

        let e_aliases = CompiledExpr::parse(r"\arctan(1) + \lg(100) + tg(0) + sgn(-3)").unwrap();
        assert!((e_aliases.eval(&EvalEnv::new()) - (PI / 4.0 + 2.0 - 1.0)).abs() < 1e-12);

        let e_deg = CompiledExpr::parse(r"\sin(30^{\circ}) + \cos(60°)").unwrap();
        assert!((e_deg.eval(&EvalEnv::new()) - 1.0).abs() < 1e-12);
    }
}
