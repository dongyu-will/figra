#![forbid(unsafe_code)]

pub mod ast;
pub mod calculus;
pub mod dual;
pub mod eval;
pub mod implicit;
pub mod lexer;
mod marching;
pub mod normalize;
pub mod ode;
pub mod parser;
pub mod region;
mod rpn;
pub mod sampler;
pub mod spline;

pub use ast::{BinaryOp, BuiltinFunc, Expr, UnaryOp};
pub use calculus::{
    derivative_1, derivative_2, find_extremum, find_extremum_jet, find_roots, integrate_simpson,
    minimize_1d,
};
pub use dual::Jet2;
pub use eval::{
    BoundExpr1, BoundExpr2, BoundExpr3, EvalEnv, eval_expr, eval_with_map, eval_with_var,
    eval_with_xy,
};
pub use implicit::{sample_contours_with_grad, sample_implicit, sample_implicit_with_grad};
pub use lexer::ExprError;
pub use normalize::normalize_expr;
pub use ode::integrate_ode_2d;
pub use region::{
    LinearCoeffs, clip_polygon_half_plane, inspect_linear_xy, sample_inequality_regions,
};
pub use sampler::{
    SampleOutput, SamplePoint, SamplerConfig, sample_function, sample_function_counted,
    sample_parametric, sample_parametric_counted, sample_polar, sample_polar_counted,
};
pub use spline::{sample_catmull_rom_spline, sample_monotone_cubic_spline, sample_smooth_curve};

use eval::{eval_program_env, eval_program_map};
use rpn::RpnProgram;
use std::collections::{HashMap, HashSet};

pub const MAX_EXPR_BYTES: usize = 2_048;
pub const MAX_NORMALIZED_EXPR_BYTES: usize = 8_192;
pub const MAX_NORMALIZE_DEPTH: usize = 32;
pub const MAX_EXPR_TOKENS: usize = 512;
pub const MAX_EXPR_DEPTH: usize = 128;
pub const MAX_AST_NODES: usize = 1_024;

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledExpr {
    ast: Expr,
    rpn: RpnProgram,
}

impl CompiledExpr {
    pub fn parse(src: &str) -> Result<Self, ExprError> {
        let ast = parser::parse_expr(src)?;
        let rpn = RpnProgram::compile(&ast);
        Ok(Self { ast, rpn })
    }

    pub fn bind_1<'a>(&'a self, base_vars: &HashMap<String, f64>, var: &str) -> BoundExpr1<'a> {
        BoundExpr1::new(&self.rpn, base_vars, var)
    }

    pub fn bind_2<'a>(
        &'a self,
        base_vars: &HashMap<String, f64>,
        var_a: &str,
        var_b: &str,
    ) -> BoundExpr2<'a> {
        BoundExpr2::new(&self.rpn, base_vars, var_a, var_b)
    }

    pub fn bind_3<'a>(
        &'a self,
        base_vars: &HashMap<String, f64>,
        var_a: &str,
        var_b: &str,
        var_c: &str,
    ) -> BoundExpr3<'a> {
        BoundExpr3::new(&self.rpn, base_vars, var_a, var_b, var_c)
    }

    pub fn eval(&self, env: &EvalEnv<'_>) -> f64 {
        eval_program_env(&self.rpn, env)
    }

    pub fn eval_with_map(&self, vars: &HashMap<String, f64>) -> f64 {
        eval_program_map(&self.rpn, vars)
    }

    pub fn eval_with_var(&self, base_vars: &HashMap<String, f64>, var: &str, value: f64) -> f64 {
        self.bind_1(base_vars, var).eval(value)
    }

    pub fn eval_with_xy(&self, base_vars: &HashMap<String, f64>, x: f64, y: f64) -> f64 {
        self.bind_2(base_vars, "x", "y").eval(x, y)
    }

    pub fn eval_jet_with_var(
        &self,
        base_vars: &HashMap<String, f64>,
        var: &str,
        value: f64,
    ) -> Jet2 {
        self.bind_1(base_vars, var).eval_jet(value)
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

    #[test]
    fn dual2_all_builtins_and_arithmetic_match_finite_diff() {
        let empty = HashMap::new();
        let cases: &[(&str, f64)] = &[
            ("sin(x^2)*exp(-x)", 0.7),
            ("cos(2x + 0.3)", 0.4),
            ("tan(0.4x)", 0.6),
            ("cot(x)", 0.9),
            ("sec(x)", 0.5),
            ("csc(x)", 1.1),
            ("asin(0.5x)", 0.6),
            ("acos(0.4x)", -0.5),
            ("atan(x^2)", 0.8),
            ("atan2(sin(x), cos(x) + 0.4)", 0.5),
            ("sinh(0.5x)", 0.7),
            ("cosh(0.5x)", 0.7),
            ("tanh(x)", 0.4),
            ("ln(x + 2)", 0.6),
            ("log(x + 3)", 0.8),
            ("log10(x + 3)", 0.8),
            ("log2(x + 3)", 0.8),
            ("sqrt(x + 1)", 1.2),
            ("cbrt(x - 2)", -1.5),
            ("abs(x - 0.2)", 1.1),
            ("abs(x - 0.2)", -0.9),
            ("floor(x) + ceil(x)", 1.35),
            ("sgn(x) + min(x^2, x) + max(x^3, 0.5x)", 0.8),
            ("pow(x + 1.5, 0.5x + 1)", 0.6),
            ("(x + 1.5)^(x^2)", 0.7),
            ("2^(3x)", 0.4),
            ("(x^3 - 2x + 1) / (x^2 + 1)", 0.75),
        ];

        for &(src, x0) in cases {
            let expr = CompiledExpr::parse(src).unwrap();
            let bound = expr.bind_1(&empty, "x");
            let jet = bound.eval_jet(x0);
            let f = |t: f64| bound.eval(t);
            let fd1 = derivative_1(&f, x0);
            let fd2 = derivative_2(&f, x0);
            assert!(
                (jet.value - f(x0)).abs() < 1e-12,
                "value mismatch for `{src}` at {x0}"
            );
            assert!(
                (jet.d1 - fd1).abs() < 1e-6,
                "d1 mismatch for `{src}` at {x0}: jet={}, fd={}",
                jet.d1,
                fd1
            );
            assert!(
                (jet.d2 - fd2).abs() < 1e-4,
                "d2 mismatch for `{src}` at {x0}: jet={}, fd={}",
                jet.d2,
                fd2
            );
        }
    }

    #[test]
    fn dual2_singularities_and_rpn_bound_variants() {
        let vars = HashMap::from([("k".to_owned(), 3.0), ("m".to_owned(), 1.5)]);

        // x^2 and x^3 at x=0 must avoid 0 * (-inf) = NaN
        let sq = CompiledExpr::parse("x^2 + 4x").unwrap();
        let j_sq = sq.eval_jet_with_var(&vars, "x", 0.0);
        assert_eq!(
            j_sq,
            Jet2 {
                value: 0.0,
                d1: 4.0,
                d2: 2.0
            }
        );

        let cube = CompiledExpr::parse("x^3").unwrap();
        let j_cube = cube.eval_jet_with_var(&vars, "x", 0.0);
        assert_eq!(
            j_cube,
            Jet2 {
                value: 0.0,
                d1: 0.0,
                d2: 0.0
            }
        );

        // sqrt(x) at x=0 signals vertical tangent (+inf)
        let sqr = CompiledExpr::parse("sqrt(x)").unwrap();
        let j_sqr = sqr.eval_jet_with_var(&vars, "x", 0.0);
        assert_eq!(j_sqr.value, 0.0);
        assert!(j_sqr.d1.is_infinite() && j_sqr.d1.is_sign_positive());

        // abs(x) at x=0 is non-differentiable -> NaN
        let abs_e = CompiledExpr::parse("|x|").unwrap();
        let j_abs = abs_e.eval_jet_with_var(&vars, "x", 0.0);
        assert_eq!(j_abs.value, 0.0);
        assert!(j_abs.d1.is_nan());

        // Constant expression bound to missing variable
        let c_expr = CompiledExpr::parse("2k + 1").unwrap();
        let c_bound = c_expr.bind_1(&vars, "x");
        assert!((c_bound.eval(5.0) - 7.0).abs() < 1e-12);
        assert_eq!(c_bound.eval_jet(5.0), Jet2::constant(7.0));

        // 2-var binding + gradient
        let f2 = CompiledExpr::parse("k*x^2 + m*y").unwrap();
        let b2 = f2.bind_2(&vars, "x", "y");
        let (v, gx, gy) = b2.eval_grad(2.0, 4.0);
        assert!((v - 18.0).abs() < 1e-12);
        assert!((gx - 12.0).abs() < 1e-12);
        assert!((gy - 1.5).abs() < 1e-12);

        // Deep stack (> 32) hits heap fallback cleanly
        let mut deep_src = "x".to_owned();
        for _ in 0..40 {
            deep_src = format!("1 + ({deep_src})");
        }
        let deep = CompiledExpr::parse(&deep_src).unwrap();
        assert!((deep.bind_1(&vars, "x").eval(2.0) - 42.0).abs() < 1e-12);
        assert!((deep.bind_1(&vars, "x").eval_jet(2.0).d1 - 1.0).abs() < 1e-12);

        // Dead constant branch preserves AST variables for DAG dependency tracking
        let dead = CompiledExpr::parse("0*a + x").unwrap();
        assert!(dead.variables().contains("a"));
    }

    #[test]
    fn find_extremum_jet_smooth_and_nonsmooth() {
        let empty = HashMap::new();
        let cubic = CompiledExpr::parse("x^3 - 3x").unwrap();
        let b_cubic = cubic.bind_1(&empty, "x");
        let xmax = find_extremum_jet(&|x| b_cubic.eval_jet(x), -2.0, 2.0, true, false).unwrap();
        assert!((xmax - (-1.0)).abs() < 1e-10);
        let xmin = find_extremum_jet(&|x| b_cubic.eval_jet(x), -2.0, 2.0, false, false).unwrap();
        assert!((xmin - 1.0).abs() < 1e-10);

        // Non-smooth cusp falls back to scan + minimize_1d
        let cusp = CompiledExpr::parse("|x - 0.3| + 1").unwrap();
        let b_cusp = cusp.bind_1(&empty, "x");
        let x_cusp = find_extremum_jet(&|x| b_cusp.eval_jet(x), -1.0, 2.0, false, false).unwrap();
        assert!((x_cusp - 0.3).abs() < 1e-6);
    }

    #[test]
    fn codex_review_dual2_and_ast_eval_regressions() {
        let empty = HashMap::new();

        // 1. sqrt(x) on [-1, 1] must not emit a NaN-valued stationary point at x=-1
        let sqr = CompiledExpr::parse("sqrt(x)").unwrap();
        let b_sqr = sqr.bind_1(&empty, "x");
        assert!(find_extremum_jet(&|x| b_sqr.eval_jet(x), -1.0, 1.0, true, true).is_none());

        // 2. min/max with one NaN branch matches scalar evaluation
        let max_e = CompiledExpr::parse("max(sqrt(x), x)").unwrap();
        let j_max = max_e.eval_jet_with_var(&empty, "x", -1.0);
        assert!((j_max.value - (-1.0)).abs() < 1e-12);
        assert!((j_max.d1 - 1.0).abs() < 1e-12);
        assert!((j_max.d2 - 0.0).abs() < 1e-12);

        let min_e = CompiledExpr::parse("min(sqrt(x), x)").unwrap();
        let j_min = min_e.eval_jet_with_var(&empty, "x", -1.0);
        assert!((j_min.value - (-1.0)).abs() < 1e-12);
        assert!((j_min.d1 - 1.0).abs() < 1e-12);

        // 3. Smooth min/max join preserves shared d1=0 and finds stationary point at x=0
        let join_e = CompiledExpr::parse("min(x^2, 2*x^2)").unwrap();
        let b_join = join_e.bind_1(&empty, "x");
        let j_join = b_join.eval_jet(0.0);
        assert_eq!(j_join.value, 0.0);
        assert_eq!(j_join.d1, 0.0);
        let st = find_extremum_jet(&|x| b_join.eval_jet(x), -1.0, 1.0, true, true).unwrap();
        assert!(st.abs() < 1e-10);

        // 4. abs(sqrt(x)) at x=-1 preserves NaN instead of turning into 0
        let abs_sqr = CompiledExpr::parse("abs(sqrt(x))").unwrap();
        let j_abs_sqr = abs_sqr.eval_jet_with_var(&empty, "x", -1.0);
        assert!(j_abs_sqr.value.is_nan() && j_abs_sqr.d1.is_nan());

        // 5. cbrt(x^3) at x=0 marks derivative indeterminate (NaN) so callers fall back
        let cbrt_cube = CompiledExpr::parse("cbrt(x^3)").unwrap();
        let j_cc = cbrt_cube.eval_jet_with_var(&empty, "x", 0.0);
        assert_eq!(j_cc.value, 0.0);
        assert!(j_cc.d1.is_nan());

        // 6. Public AST-level eval helpers remain accessible and accurate
        let ast = parser::parse_expr("a*x + y").unwrap();
        let vars = HashMap::from([
            ("a".to_owned(), 2.0),
            ("x".to_owned(), 3.0),
            ("y".to_owned(), 4.0),
        ]);
        let mut env = EvalEnv::from_map(vars.clone());
        assert!((eval_expr(&ast, &env) - 10.0).abs() < 1e-12);
        env.set("x", 5.0);
        assert!((eval_expr(&ast, &env) - 14.0).abs() < 1e-12);
        assert!((eval_with_map(&ast, &vars) - 10.0).abs() < 1e-12);
        assert!((eval_with_var(&ast, &vars, "x", 5.0) - 14.0).abs() < 1e-12);
        assert!((eval_with_xy(&ast, &vars, 1.0, 2.0) - 4.0).abs() < 1e-12);
    }

    fn shoelace_area(pts: &[[f64; 2]]) -> f64 {
        let n = pts.len();
        (0..n)
            .map(|i| {
                let p = pts[i];
                let q = pts[(i + 1) % n];
                p[0] * q[1] - q[0] * p[1]
            })
            .sum::<f64>()
            * 0.5
    }

    #[test]
    fn marching_squares_degenerate_and_nonfinite_inputs() {
        let circle = |x: f64, y: f64| x * x + y * y - 1.0;
        let bad_ranges = [
            ([1.0, 1.0], [-1.0, 1.0]),
            ([2.0, -1.0], [-1.0, 1.0]),
            ([-1.0, 1.0], [0.5, 0.5]),
            ([-1.0, 1.0], [1.0, -1.0]),
            ([f64::NAN, 1.0], [-1.0, 1.0]),
            ([-1.0, f64::INFINITY], [-1.0, 1.0]),
            ([-1.0, 1.0], [f64::NEG_INFINITY, 1.0]),
        ];
        for (xr, yr) in bad_ranges {
            assert!(sample_implicit(&circle, xr, yr, 16, 16).is_empty());
            assert!(sample_inequality_regions(&circle, xr, yr, 16, 16).is_empty());
        }

        let masked_circle = |x: f64, y: f64| {
            if x < -0.2 {
                f64::NAN
            } else {
                (x - 0.5).powi(2) + y * y - 0.25
            }
        };
        let curves = sample_implicit(&masked_circle, [-1.5, 1.5], [-1.5, 1.5], 32, 32);
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].first(), curves[0].last());
        for p in &curves[0] {
            assert!(p.x.is_finite() && p.y.is_finite());
            assert!(p.x >= -0.2 - 1e-12);
            assert!(((p.x - 0.5).powi(2) + p.y * p.y - 0.25).abs() < 1e-2);
        }

        let masked_disk = |x: f64, y: f64| {
            if x < 0.0 {
                f64::INFINITY
            } else {
                (x - 0.75).powi(2) + y * y - 0.25
            }
        };
        let regions = sample_inequality_regions(&masked_disk, [-1.5, 1.5], [-1.5, 1.5], 32, 32);
        assert_eq!(regions.len(), 1);
        for p in &regions[0] {
            assert!(p[0].is_finite() && p[1].is_finite());
            assert!((-1.5..=1.5).contains(&p[0]) && (-1.5..=1.5).contains(&p[1]));
        }
        let area = shoelace_area(&regions[0]).abs();
        assert!((area - PI * 0.25).abs() < 0.05);
    }

    #[test]
    fn marching_squares_edge_sharing_and_closed_chain_invariants() {
        let circ = sample_implicit(
            &|x, y| x * x + y * y - 1.0,
            [-1.5, 1.5],
            [-1.5, 1.5],
            32,
            32,
        );
        assert_eq!(circ.len(), 1);
        let pts = &circ[0];
        assert_eq!(pts.first(), pts.last());
        for w in pts.windows(2) {
            let step = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
            assert!(step > 0.0 && step < 0.2, "unexpected step {step}");
        }
        let raw_pts: Vec<[f64; 2]> = pts[..pts.len() - 1].iter().map(|p| [p.x, p.y]).collect();
        assert!((shoelace_area(&raw_pts).abs() - PI).abs() < 0.05);

        let line = sample_implicit(&|x, _y| x, [-1.0, 1.0], [-1.0, 1.0], 8, 8);
        assert_eq!(line.len(), 1);
        assert_ne!(line[0].first(), line[0].last());
        let min_y = line[0].iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let max_y = line[0]
            .iter()
            .map(|p| p.y)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((min_y - (-1.0)).abs() < 1e-12);
        assert!((max_y - 1.0).abs() < 1e-12);
        assert!(line[0].iter().all(|p| p.x.abs() < 1e-12));

        let half = sample_inequality_regions(&|x, _y| x, [-1.0, 1.0], [-1.0, 1.0], 8, 8);
        assert_eq!(half.len(), 1);
        let first = half[0][0];
        let last = *half[0].last().unwrap();
        assert!((first[0] - last[0]).hypot(first[1] - last[1]) > 1e-12);
        assert!(half[0].iter().all(|p| p[0] <= 1e-12 && p[0] >= -1.0));
        assert!((shoelace_area(&half[0]).abs() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn marching_squares_saddle_disambiguation_mask5_and_mask10() {
        let mask5_q1_q3 = sample_implicit(&|x, y| x * y - 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(mask5_q1_q3.len(), 2);
        assert!(
            mask5_q1_q3
                .iter()
                .all(|b| b.iter().all(|p| p.x * p.y > 0.0))
        );

        let mask5_q2_q4 = sample_implicit(&|x, y| x * y + 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(mask5_q2_q4.len(), 2);
        assert!(
            mask5_q2_q4
                .iter()
                .all(|b| b.iter().all(|p| p.x * p.y < 0.0))
        );

        let mask10_q1_q3 = sample_implicit(&|x, y| -x * y + 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(mask10_q1_q3.len(), 2);
        assert!(
            mask10_q1_q3
                .iter()
                .all(|b| b.iter().all(|p| p.x * p.y > 0.0))
        );

        let mask10_q2_q4 = sample_implicit(&|x, y| -x * y - 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(mask10_q2_q4.len(), 2);
        assert!(
            mask10_q2_q4
                .iter()
                .all(|b| b.iter().all(|p| p.x * p.y < 0.0))
        );

        let merged_5 =
            sample_inequality_regions(&|x, y| x * y - 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(merged_5.len(), 1);

        let split_5 =
            sample_inequality_regions(&|x, y| x * y + 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(split_5.len(), 2);
        assert!(split_5.iter().all(|poly| {
            let same_q2 = poly.iter().all(|p| p[0] < 0.0 && p[1] > 0.0);
            let same_q4 = poly.iter().all(|p| p[0] > 0.0 && p[1] < 0.0);
            same_q2 || same_q4
        }));

        let merged_10 =
            sample_inequality_regions(&|x, y| -x * y - 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(merged_10.len(), 1);

        let split_10 =
            sample_inequality_regions(&|x, y| -x * y + 0.002, [-1.0, 1.0], [-1.0, 1.0], 9, 9);
        assert_eq!(split_10.len(), 2);
        assert!(split_10.iter().all(|poly| {
            let same_q1 = poly.iter().all(|p| p[0] > 0.0 && p[1] > 0.0);
            let same_q3 = poly.iter().all(|p| p[0] < 0.0 && p[1] < 0.0);
            same_q1 || same_q3
        }));
    }

    #[test]
    fn marching_squares_padded_viewport_boundary_clipping() {
        let tri = sample_inequality_regions(&|x, y| x + y - 0.5, [-1.0, 2.0], [-1.0, 2.0], 40, 40);
        assert_eq!(tri.len(), 1);
        for p in &tri[0] {
            assert!((-1.0..=2.0).contains(&p[0]) && (-1.0..=2.0).contains(&p[1]));
        }
        assert!((shoelace_area(&tri[0]).abs() - 3.125).abs() < 0.02);

        let full = sample_inequality_regions(
            &|x, y| x * x + y * y - 100.0,
            [-1.0, 2.0],
            [-0.5, 1.5],
            16,
            16,
        );
        assert_eq!(full.len(), 1);
        for p in &full[0] {
            assert!((-1.0..=2.0).contains(&p[0]) && (-0.5..=1.5).contains(&p[1]));
        }
        assert!((shoelace_area(&full[0]).abs() - 6.0).abs() < 1e-9);

        let empty = sample_inequality_regions(
            &|x, y| x * x + y * y + 1.0,
            [-1.0, 1.0],
            [-1.0, 1.0],
            16,
            16,
        );
        assert!(empty.is_empty());
    }

    #[test]
    fn implicit_grad_refinement_improves_residuals_on_coarse_grids() {
        let empty = HashMap::new();
        for (src, n, tol) in [
            ("x^2 + y^2 - 1", 16usize, 1e-9),
            ("x^4 + y^4 - 1", 24usize, 2e-8),
        ] {
            let expr = CompiledExpr::parse(src).unwrap();
            let bound = expr.bind_2(&empty, "x", "y");
            let unrefined =
                sample_implicit(&|x, y| bound.eval(x, y), [-1.5, 1.5], [-1.5, 1.5], n, n);
            let refined = sample_implicit_with_grad(
                &|x, y| bound.eval(x, y),
                &|x, y| bound.eval_grad(x, y),
                [-1.5, 1.5],
                [-1.5, 1.5],
                n,
                n,
            );
            assert_eq!(unrefined.len(), 1, "{src} unrefined should form 1 loop");
            assert_eq!(refined.len(), 1, "{src} refined should form 1 loop");
            assert_eq!(refined[0].first(), refined[0].last());

            let max_res = |branches: &[Vec<SamplePoint>]| -> f64 {
                branches
                    .iter()
                    .flatten()
                    .map(|p| bound.eval(p.x, p.y).abs())
                    .fold(0.0_f64, f64::max)
            };
            let u_max = max_res(&unrefined);
            let r_max = max_res(&refined);
            assert!(
                u_max > 1e-3,
                "{src} expected coarse unrefined residual > 1e-3, got {u_max:.3e}"
            );
            assert!(
                r_max < tol && r_max < u_max * 1e-5,
                "{src} expected refined residual < {tol:.0e}, got {r_max:.3e} (unrefined={u_max:.3e})"
            );
        }
    }

    #[test]
    fn implicit_grad_refinement_preserves_viewport_boundary_endpoints() {
        let empty = HashMap::new();
        let expr = CompiledExpr::parse("x^2 - y^2 - 1").unwrap();
        let bound = expr.bind_2(&empty, "x", "y");

        let yr_branches = sample_implicit_with_grad(
            &|x, y| bound.eval(x, y),
            &|x, y| bound.eval_grad(x, y),
            [-2.5, 2.5],
            [-1.5, 1.5],
            24,
            24,
        );
        assert_eq!(yr_branches.len(), 2);
        for b in &yr_branches {
            assert_ne!(b.first(), b.last());
            for end in [b.first().unwrap(), b.last().unwrap()] {
                assert!(
                    (end.y - (-1.5)).abs() < 1e-12 || (end.y - 1.5).abs() < 1e-12,
                    "endpoint y={} drifted off y_range edge",
                    end.y
                );
            }
            for p in b {
                assert!(
                    bound.eval(p.x, p.y).abs() < 1e-9,
                    "hyperbola y-edge residual too large: {}",
                    bound.eval(p.x, p.y)
                );
            }
        }

        let xr_branches = sample_implicit_with_grad(
            &|x, y| bound.eval(x, y),
            &|x, y| bound.eval_grad(x, y),
            [-2.0, 2.0],
            [-2.5, 2.5],
            24,
            24,
        );
        assert_eq!(xr_branches.len(), 2);
        for b in &xr_branches {
            assert_ne!(b.first(), b.last());
            for end in [b.first().unwrap(), b.last().unwrap()] {
                assert!(
                    (end.x - (-2.0)).abs() < 1e-12 || (end.x - 2.0).abs() < 1e-12,
                    "endpoint x={} drifted off x_range edge",
                    end.x
                );
            }
            for p in b {
                assert!(
                    bound.eval(p.x, p.y).abs() < 1e-9,
                    "hyperbola x-edge residual too large: {}",
                    bound.eval(p.x, p.y)
                );
            }
        }
    }

    #[test]
    fn implicit_grad_refinement_handles_singularities_saddles_and_nonsmooth() {
        let empty = HashMap::new();
        let cases = [
            ("x^3 + y^3 - 3.6*x*y", [-3.0, 3.0], [-3.0, 3.0], 32usize),
            (
                "(x^2 + y^2)^2 - 2*(x^2 - y^2)",
                [-2.0, 2.0],
                [-1.5, 1.5],
                32,
            ),
            ("y^2 - x^3", [-1.0, 2.0], [-2.0, 2.0], 32),
            ("|x| + |y| - 1", [-1.5, 1.5], [-1.5, 1.5], 24),
        ];

        for (src, xr, yr, n) in cases {
            let expr = CompiledExpr::parse(src).unwrap();
            let bound = expr.bind_2(&empty, "x", "y");
            let branches = sample_implicit_with_grad(
                &|x, y| bound.eval(x, y),
                &|x, y| bound.eval_grad(x, y),
                xr,
                yr,
                n,
                n,
            );
            assert!(!branches.is_empty(), "{src} produced no branches");
            let dx = (xr[1] - xr[0]) / n as f64;
            let dy = (yr[1] - yr[0]) / n as f64;
            for b in &branches {
                assert!(b.len() >= 2, "{src} produced degenerate branch");
                for p in b {
                    assert!(p.x.is_finite() && p.y.is_finite(), "{src} non-finite point");
                    assert!(
                        (xr[0]..=xr[1]).contains(&p.x) && (yr[0]..=yr[1]).contains(&p.y),
                        "{src} point out of bounds: ({}, {})",
                        p.x,
                        p.y
                    );
                }
                for w in b.windows(2) {
                    let cell_jump = ((w[1].x - w[0].x) / dx).hypot((w[1].y - w[0].y) / dy);
                    assert!(
                        cell_jump <= 3.0,
                        "{src} wild jump of {cell_jump} cells between {:?} and {:?}",
                        w[0],
                        w[1]
                    );
                }
            }
        }
    }

    #[test]
    fn implicit_grad_refinement_preserves_adjacent_edge_root_separation() {
        let empty = HashMap::new();
        let expr = CompiledExpr::parse("(x + 0.05) * (x - 0.2)").unwrap();
        let bound = expr.bind_2(&empty, "x", "y");
        let branches = sample_implicit_with_grad(
            &|x, y| bound.eval(x, y),
            &|x, y| bound.eval_grad(x, y),
            [-4.0, 4.0],
            [-4.0, 4.0],
            8,
            8,
        );
        assert_eq!(branches.len(), 2, "two roots must remain separate branches");
        let mut xs: Vec<f64> = branches
            .iter()
            .map(|b| b.iter().map(|p| p.x).sum::<f64>() / b.len() as f64)
            .collect();
        xs.sort_by(f64::total_cmp);
        assert!(
            xs[0] >= -1.0 && xs[0] <= 0.0,
            "left branch escaped [-1, 0]: {}",
            xs[0]
        );
        assert!(
            xs[1] > 0.0 && xs[1] <= 1.0,
            "right branch collapsed across x=0 into left root: {}",
            xs[1]
        );
    }

    #[test]
    fn resource_limits_reject_pathological_expressions_and_bound_sampling() {
        // 1. Exponential `\sqrt[5]{...}` expansion bomb (25 levels) must fail fast, not OOM
        let mut bomb = "x".to_owned();
        for _ in 0..25 {
            bomb = format!(r"\sqrt[5]{{{bomb}}}");
        }
        let err_bomb = CompiledExpr::parse(&bomb).unwrap_err();
        assert!(
            matches!(err_bomb, ExprError::LimitExceeded(_)),
            "expected LimitExceeded for sqrt[5] bomb, got {err_bomb:?}"
        );
        // Safe infallible wrapper also stays bounded without panicking/OOM
        let safe_str = normalize_expr(&bomb);
        assert!(safe_str.len() <= MAX_NORMALIZED_EXPR_BYTES);

        // 2. Deeply nested parentheses (> MAX_EXPR_DEPTH) fail cleanly without stack overflow
        let deep_parens = format!("{}x{}", "(".repeat(200), ")".repeat(200));
        let err_depth = CompiledExpr::parse(&deep_parens).unwrap_err();
        assert!(
            matches!(err_depth, ExprError::LimitExceeded(_)),
            "expected LimitExceeded for deep parens, got {err_depth:?}"
        );

        // 3. Oversized expression bytes and token count fail fast
        let huge_expr = "x+".repeat(MAX_EXPR_BYTES);
        let err_bytes = CompiledExpr::parse(&huge_expr).unwrap_err();
        assert!(matches!(err_bytes, ExprError::LimitExceeded(_)));

        let many_tokens = vec!["1"; MAX_EXPR_TOKENS + 10].join("+");
        assert!(many_tokens.len() <= MAX_EXPR_BYTES);
        let err_tokens = CompiledExpr::parse(&many_tokens).unwrap_err();
        assert!(matches!(err_tokens, ExprError::LimitExceeded(_)));

        // 4. High-frequency oscillation and all-NaN sampling remain bounded
        let osc_cfg = SamplerConfig {
            x_range: [-5.0, 5.0],
            y_visible: [-2.0, 2.0],
            scale_x: 100.0,
            scale_y: 100.0,
            max_points: 512,
            ..Default::default()
        };
        let osc_branches = sample_function(&|x| (1e6 * x).sin(), &osc_cfg);
        let osc_pts: usize = osc_branches.iter().map(|b| b.len()).sum();
        assert!(
            osc_pts <= 512,
            "oscillating sampler exceeded budget: {osc_pts}"
        );

        let flat_cfg = SamplerConfig {
            x_range: [-5.0, 5.0],
            y_visible: [-2.0, 2.0],
            scale_x: 60.0,
            scale_y: 60.0,
            max_points: 64,
            ..Default::default()
        };
        let flat_branches = sample_function(&|_| 0.0, &flat_cfg);
        let flat_pts: usize = flat_branches.iter().map(|b| b.len()).sum();
        assert!(
            flat_pts <= 64,
            "flat sampler exceeded max_points=64: {flat_pts}"
        );
        assert!((flat_branches[0].first().unwrap().x - (-5.0)).abs() < 1e-9);
        assert!((flat_branches[0].last().unwrap().x - 5.0).abs() < 1e-9);

        // 5. Ordinary nested `\sqrt` wrapping a ~1.5 KiB expression must NOT double-count bytes
        let long_decimal = "1.23456789+0.98765432+".repeat(64);
        let mut nested_sqrt = format!("{long_decimal}x");
        for _ in 0..8 {
            nested_sqrt = format!(r"\sqrt{{{nested_sqrt}}}");
        }
        assert!(nested_sqrt.len() < MAX_EXPR_BYTES);
        assert!(
            CompiledExpr::parse(&nested_sqrt).is_ok(),
            "8-deep sqrt should not hit 8192-byte limit via double counting"
        );

        let nan_branches = sample_function(&|x| (-1.0 - x * x).sqrt(), &osc_cfg);
        assert!(nan_branches.is_empty());

        // 6. Counted samplers enforce max_evals = 1 cleanly and report non-truncation on flat curves
        let tight_eval_fn = sample_function_counted(&|x| x.sin(), &osc_cfg, 1);
        assert_eq!(tight_eval_fn.evals, 1);
        assert!(tight_eval_fn.truncated);

        let tight_eval_param = sample_parametric_counted(
            &|t| (t.cos(), t.sin()),
            [0.0, std::f64::consts::TAU],
            &osc_cfg,
            1,
        );
        assert_eq!(tight_eval_param.evals, 1);
        assert!(tight_eval_param.truncated);

        let flat_counted = sample_function_counted(&|_| 0.0, &flat_cfg, 2_048);
        assert!(!flat_counted.truncated);
        assert_eq!(
            flat_counted
                .polylines
                .iter()
                .map(|b| b.len())
                .sum::<usize>(),
            64
        );
    }

    #[test]
    fn contours_multi_level_circles_and_hyperbolas() {
        let empty = HashMap::new();
        let circ_expr = CompiledExpr::parse("x^2 + y^2").unwrap();
        let bc = circ_expr.bind_2(&empty, "x", "y");
        let circ_levels = sample_contours_with_grad(
            &|x, y| bc.eval(x, y),
            &|x, y| bc.eval_grad(x, y),
            &[1.0, 4.0],
            [-2.5, 2.5],
            [-2.5, 2.5],
            32,
            32,
        );
        assert_eq!(circ_levels.len(), 2);
        assert_eq!(circ_levels[0].0, 1.0);
        assert_eq!(circ_levels[0].1.len(), 1);
        for p in &circ_levels[0].1[0] {
            assert!((p.x * p.x + p.y * p.y - 1.0).abs() < 1e-6);
        }
        assert_eq!(circ_levels[1].0, 4.0);
        assert_eq!(circ_levels[1].1.len(), 1);
        for p in &circ_levels[1].1[0] {
            assert!((p.x * p.x + p.y * p.y - 4.0).abs() < 1e-5);
        }

        let hyp_expr = CompiledExpr::parse("x * y").unwrap();
        let bh = hyp_expr.bind_2(&empty, "x", "y");
        let hyp_levels = sample_contours_with_grad(
            &|x, y| bh.eval(x, y),
            &|x, y| bh.eval_grad(x, y),
            &[-1.0, 1.0],
            [-3.0, 3.0],
            [-3.0, 3.0],
            32,
            32,
        );
        assert_eq!(hyp_levels.len(), 2);
        assert_eq!(hyp_levels[0].1.len(), 2);
        assert_eq!(hyp_levels[1].1.len(), 2);

        let ode_expr = CompiledExpr::parse("a*x - b*y + t").unwrap();
        let vars = HashMap::from([("a".to_owned(), 2.0), ("b".to_owned(), 3.0)]);
        let b3 = ode_expr.bind_3(&vars, "x", "y", "t");
        assert!((b3.eval(4.0, 1.0, 0.5) - 5.5).abs() < 1e-12);
    }

    fn assert_scalar_parity(actual: f64, expected: f64, tol: f64, label: &str) {
        if expected.is_nan() {
            assert!(actual.is_nan(), "{label}: expected NaN, got {actual}");
        } else if expected.is_infinite() {
            assert!(
                actual.is_infinite() && actual.is_sign_positive() == expected.is_sign_positive(),
                "{label}: expected {expected}, got {actual}"
            );
        } else {
            assert!(
                (actual - expected).abs() <= tol,
                "{label}: expected {expected}, got {actual}"
            );
        }
    }

    #[test]
    fn eval_grad_matches_dual2_across_smooth_and_singular_ops() {
        let empty = HashMap::new();
        let cases: &[(&str, f64, f64)] = &[
            // Smooth arithmetic, trig, hyperbolic, log/exp, binary pow/atan2
            ("sin(x*y) + cos(x - 2*y) + exp(-0.5*x^2 - y^2)", 0.7, -0.4),
            (
                "tan(0.3*x + 0.2*y) + cot(x + 1.1) + sec(0.4*y) + csc(y + 1.2)",
                0.5,
                0.3,
            ),
            ("asin(0.3*x) + acos(0.4*y) + atan(x*y)", 0.6, -0.5),
            ("sinh(0.5*x) * cosh(0.4*y) + tanh(x - y)", 0.8, 0.2),
            ("ln(x + 2) + log10(y + 3) + log2(x + y + 4)", 0.6, 0.9),
            ("(x^2 + y^2) / (1 + x*y)", 1.2, 0.7),
            ("pow(x + 1.5, y + 0.5)", 0.8, 1.3),
            ("(x + 1.2)^(x + y)", 0.7, 0.4),
            ("2^(x + 3*y)", 0.5, -0.2),
            ("atan2(x, y)", 1.3, -0.8),
            ("atan2(y^2 - x, x + 2)", 0.4, 0.9),
            // Singular / non-smooth ops at interior and singular points
            ("abs(x) + abs(y)", 0.0, 2.0),
            ("abs(x) + abs(y)", -1.5, 0.0),
            ("abs(x - y)", 1.0, 1.0),
            ("sqrt(x) + y^2", 0.0, 1.5),
            ("sqrt(x^2) + y", 0.0, 1.5),
            ("sqrt(x) + y", -1.0, 2.0),
            ("cbrt(x) + cbrt(y)", 0.0, 8.0),
            ("cbrt(x^3) + y", 0.0, 2.0),
            ("x^3 + y^2", 0.0, 0.0),
            ("x^1.5 + y^0.5", 0.0, 0.0),
            ("x^0 + y^1", 0.0, 3.0),
            ("min(x^2, y^2)", 2.0, 2.0),
            ("min(x^2, 2*x^2) + y", 0.0, 1.0),
            ("max(x, y)", 1.5, 1.5),
            ("max(sqrt(x), y)", -1.0, 2.0),
            ("min(sqrt(x), y)", -1.0, 2.0),
            ("floor(x) + ceil(y) + sgn(x - y)", 1.3, 2.7),
            ("floor(x) + ceil(y)", 2.0, 3.0),
            ("sgn(x) + y", 0.0, 1.0),
            ("atan2(x, y)", 0.0, 0.0),
            ("x + atan2(0, 0)", 1.0, 2.0),
        ];

        for &(src, x0, y0) in cases {
            let expr = CompiledExpr::parse(src).unwrap();
            let b2 = expr.bind_2(&empty, "x", "y");
            let (v, gx, gy) = b2.eval_grad(x0, y0);

            // Reference: two independent Dual2 passes via bind_1
            let vars_y = HashMap::from([("y".to_owned(), y0)]);
            let jx = expr.eval_jet_with_var(&vars_y, "x", x0);
            let vars_x = HashMap::from([("x".to_owned(), x0)]);
            let jy = expr.eval_jet_with_var(&vars_x, "y", y0);

            let ctx = format!("`{src}` at ({x0}, {y0})");
            assert_scalar_parity(v, jx.value, 1e-12, &format!("{ctx} value"));
            assert_scalar_parity(gx, jx.d1, 1e-12, &format!("{ctx} dx"));
            assert_scalar_parity(gy, jy.d1, 1e-12, &format!("{ctx} dy"));
        }
    }

    #[test]
    fn eval_grad_slot_edge_cases_and_heap_fallback() {
        let vars = HashMap::from([("k".to_owned(), 3.0)]);

        // Both slots None (constant expression)
        let c_expr = CompiledExpr::parse("2*k + 1").unwrap();
        let bc = c_expr.bind_2(&vars, "x", "y");
        assert_eq!(bc.eval_grad(5.0, 7.0), (7.0, 0.0, 0.0));

        // Constant expression evaluating to NaN
        let nan_expr = CompiledExpr::parse("sqrt(-k)").unwrap();
        let bnan = nan_expr.bind_2(&vars, "x", "y");
        let (nv, ngx, ngy) = bnan.eval_grad(1.0, 2.0);
        assert!(nv.is_nan() && ngx.is_nan() && ngy.is_nan());

        // Only slot_a present (slot_b is None)
        let only_a = CompiledExpr::parse("x^3 + k").unwrap();
        let ba = only_a.bind_2(&vars, "x", "y");
        let (v, gx, gy) = ba.eval_grad(2.0, 9.0);
        assert!((v - 11.0).abs() < 1e-12);
        assert!((gx - 12.0).abs() < 1e-12);
        assert_eq!(gy, 0.0);

        // Only slot_b present (slot_a is None)
        let only_b = CompiledExpr::parse("y^2 - k").unwrap();
        let bb = only_b.bind_2(&vars, "x", "y");
        let (v, gx, gy) = bb.eval_grad(9.0, 4.0);
        assert!((v - 13.0).abs() < 1e-12);
        assert_eq!(gx, 0.0);
        assert!((gy - 8.0).abs() < 1e-12);

        // Both slot_a and slot_b map to the same variable name ("x", "x")
        let same_expr = CompiledExpr::parse("x^2 + 3*x").unwrap();
        let bsame = same_expr.bind_2(&vars, "x", "x");
        let (v, ga, gb) = bsame.eval_grad(2.0, 5.0);
        assert!((v - 40.0).abs() < 1e-12);
        assert_eq!(ga, 0.0);
        assert!((gb - 13.0).abs() < 1e-12);

        // > 16 variables triggers heap-allocated DualGrad2 slot buffer
        let mut many_vars = HashMap::new();
        let mut terms = Vec::new();
        for i in 0..20 {
            let name = format!("v{i}");
            many_vars.insert(name.clone(), i as f64);
            terms.push(name);
        }
        let many_src = format!("x^2 + 2*y + {}", terms.join(" + "));
        let many_expr = CompiledExpr::parse(&many_src).unwrap();
        let bmany = many_expr.bind_2(&many_vars, "x", "y");
        let (v, gx, gy) = bmany.eval_grad(3.0, 4.0);
        // sum(0..20) = 190, x^2 = 9, 2*y = 8 => 207
        assert!((v - 207.0).abs() < 1e-12);
        assert!((gx - 6.0).abs() < 1e-12);
        assert!((gy - 2.0).abs() < 1e-12);
    }

    #[test]
    fn contours_workspace_reuse_matches_single_shot_without_stale_edges() {
        let empty = HashMap::new();
        let expr = CompiledExpr::parse("x^2 - y^2").unwrap();
        let bound = expr.bind_2(&empty, "x", "y");
        // Include empty level (50.0), non-finite level (NaN), repeated level (0.5), and saddle-adjacent levels
        let levels = [50.0, -1.0, 0.0, f64::NAN, 0.5, 1.0, 0.5, -50.0];
        let multi = sample_contours_with_grad(
            &|x, y| bound.eval(x, y),
            &|x, y| bound.eval_grad(x, y),
            &levels,
            [-2.5, 2.5],
            [-2.5, 2.5],
            32,
            32,
        );
        // NaN level is skipped, leaving 7 finite levels
        assert_eq!(multi.len(), 7);
        for (level, branches) in &multi {
            let single = sample_implicit_with_grad(
                &|x, y| bound.eval(x, y) - *level,
                &|x, y| {
                    let (v, gx, gy) = bound.eval_grad(x, y);
                    (v - *level, gx, gy)
                },
                [-2.5, 2.5],
                [-2.5, 2.5],
                32,
                32,
            );
            assert_eq!(
                branches.len(),
                single.len(),
                "branch count mismatch at level {level}"
            );
            for (b_multi, b_single) in branches.iter().zip(single.iter()) {
                assert_eq!(
                    b_multi.len(),
                    b_single.len(),
                    "point count mismatch at level {level}"
                );
                for (pm, ps) in b_multi.iter().zip(b_single.iter()) {
                    assert!(
                        (pm.x - ps.x).abs() < 1e-12 && (pm.y - ps.y).abs() < 1e-12,
                        "point mismatch at level {level}: {pm:?} vs {ps:?}"
                    );
                }
            }
        }
    }
}
