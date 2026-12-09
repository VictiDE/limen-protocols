// SPDX-FileCopyrightText: © 2026 The VictiDE authors
// SPDX-License-Identifier: MIT

//! The checks limen runs on WGSL it is given (material shaders, window
//! shaders, effect shaders), with the naga it compiles them with, so that
//! a tool checking a shader before it is installed (`victi-look verify`)
//! and limen loading it run the same code.
//!
//! The shader's code comes first and the compositor's declarations after it
//! (WGSL lets module-scope declarations come in any order), so a message's
//! line and column are the shader's own. On top of naga's validation, two
//! static limits on naga's IR, because such a shader runs for every pixel
//! of every frame that shows it:
//!
//! - **loops** must be `for` loops that can be counted: a counter set to a
//!   constant, compared with a constant, stepped by a constant in the
//!   loop's update and not written in its body; at most
//!   [`MAX_LOOP_STEPS`] steps each and [`MAX_NESTED_STEPS`] nested (calls
//!   included). `loop`, `while` and other `for` loops are refused.
//!   Recursion never gets this far: WGSL has none, and naga's front end
//!   refuses a function that calls itself;
//! - **reads**: the functions that read a picture or the backdrop, called
//!   a bounded number of times per invocation, counted statically (a call
//!   in a loop as many times as the loop runs, through helpers).
//!
//! [`check_effect`] is the whole check of an effect shader
//! ([`crate::effects`]).

use std::collections::HashMap;

use crate::effects::{self, Hook};

pub use crate::effects::{MAX_LOOP_STEPS, MAX_NESTED_STEPS};

/// What a function that passed costs at most, as counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cost {
    /// Reads per invocation.
    pub reads: u64,
    /// Loop steps nested, the most on any path.
    pub steps: u64,
}

/// `line:column: ` of `span` in `text` when it lies in the shader's part
/// (its first `user_len` bytes), else nothing.
pub fn place(text: &str, user_len: usize, span: naga::Span) -> String {
    let l = span.location(text);
    if (l.offset as usize) < user_len && l.line_number > 0 {
        format!("{}:{}: ", l.line_number, l.line_position)
    } else {
        String::new()
    }
}

/// Parses the shader's `source` followed by the compositor's
/// `declarations` (the interface and stand-ins of what it supplies): the
/// module and the text it was read from, or the parse error with its line
/// and column.
pub fn parse_user(source: &str, declarations: &str) -> Result<(naga::Module, String), String> {
    let checked = format!("{source}\n{declarations}");
    let module = naga::front::wgsl::parse_str(&checked).map_err(|e| {
        let at = e
            .location(&checked)
            .filter(|l| (l.offset as usize) < source.len())
            .map(|l| format!("{}:{}: ", l.line_number, l.line_position))
            .unwrap_or_default();
        format!("{at}{}", e.message())
    })?;
    Ok((module, checked))
}

/// What the shader's code may not have: entry points, resources, overrides
/// and names starting with `limen_`. (A name of the interface it is given
/// does not parse twice.) `reads` says how it reads what it needs instead.
pub fn refuse_foreign(module: &naga::Module, text: &str, user_len: usize, reads: &str) -> Result<(), String> {
    let at = |span: naga::Span| place(text, user_len, span);
    if let Some(entry) = module.entry_points.first() {
        return Err(format!(
            "the shader declares an entry point ({:?} `{}`); limen makes its own",
            entry.stage, entry.name
        ));
    }
    for (handle, global) in module.global_variables.iter() {
        let allowed = matches!(global.space, naga::AddressSpace::Private);
        if !allowed || global.binding.is_some() {
            return Err(format!(
                "{}the shader declares `{}` ({:?}); a shader has no resources of its own: {reads}",
                at(module.global_variables.get_span(handle)),
                global.name.as_deref().unwrap_or("a variable"),
                global.space
            ));
        }
    }
    if let Some((handle, o)) = module.overrides.iter().next() {
        return Err(format!(
            "{}the shader declares the override `{}`; use a `const`",
            at(module.overrides.get_span(handle)),
            o.name.as_deref().unwrap_or("?")
        ));
    }
    let limens = |n: &str| n.starts_with("limen_");
    let refused = |n: Option<&str>, span: naga::Span| match n {
        Some(n) if limens(n) => Err(format!("{}names starting with `limen_` are limen's", at(span))),
        _ => Ok(()),
    };
    for (handle, f) in module.functions.iter() {
        refused(f.name.as_deref(), module.functions.get_span(handle))?;
    }
    for (handle, ty) in module.types.iter() {
        refused(ty.name.as_deref(), module.types.get_span(handle))?;
    }
    for (handle, c) in module.constants.iter() {
        refused(c.name.as_deref(), module.constants.get_span(handle))?;
    }
    for (handle, g) in module.global_variables.iter() {
        refused(g.name.as_deref(), module.global_variables.get_span(handle))?;
    }
    Ok(())
}

/// Validates the whole module (`whole`, whose first `user_len` bytes are
/// the shader's) with every check naga has, as wgpu will.
pub fn validate(whole: &str, user_len: usize) -> Result<naga::Module, String> {
    let module = naga::front::wgsl::parse_str(whole).map_err(|e| {
        format!(
            "{} (in limen's declarations: a name of the shader clashes with them?)",
            e.message()
        )
    })?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    );
    validator.validate(&module).map_err(|e| {
        let at = e
            .location(whole)
            .filter(|l| (l.offset as usize) < user_len)
            .map(|l| format!("{}:{}: ", l.line_number, l.line_position))
            .unwrap_or_default();
        let mut message = e.as_inner().to_string();
        let mut inner: Option<&dyn std::error::Error> = std::error::Error::source(e.as_inner());
        while let Some(cause) = inner {
            message.push_str(": ");
            message.push_str(&cause.to_string());
            inner = cause.source();
        }
        format!("{at}{message}")
    })?;
    Ok(module)
}

/// The static limits: what one call of `function` costs, `reads` being
/// the compositor's functions that each count as one read.
pub fn limits(
    module: &naga::Module,
    text: &str,
    user_len: usize,
    function: naga::Handle<naga::Function>,
    reads: &[&str],
) -> Result<Cost, String> {
    let mut analysis = Analysis {
        module,
        text,
        user_len,
        done: HashMap::new(),
        reads,
    };
    analysis.function(function)
}

/// How many expressions and statements the shader's own functions (those
/// declared in its first `user_len` bytes) hold.
pub fn instructions(module: &naga::Module, text: &str, user_len: usize) -> usize {
    fn statements(block: &naga::Block) -> usize {
        block
            .iter()
            .map(|s| {
                1 + match s {
                    naga::Statement::Block(b) => statements(b),
                    naga::Statement::If { accept, reject, .. } => statements(accept) + statements(reject),
                    naga::Statement::Switch { cases, .. } => cases.iter().map(|c| statements(&c.body)).sum(),
                    naga::Statement::Loop { body, continuing, .. } => statements(body) + statements(continuing),
                    _ => 0,
                }
            })
            .sum()
    }
    module
        .functions
        .iter()
        .filter(|(h, _)| !place(text, user_len, module.functions.get_span(*h)).is_empty())
        .map(|(_, f)| f.expressions.len() + statements(&f.body))
        .sum()
}

/// What an effect shader that passed [`check_effect`] has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EffectCost {
    /// Its colour function's cost.
    pub color: Cost,
    /// It declares a deformation for the hook.
    pub deform: bool,
    /// Expressions and statements of its own.
    pub instructions: usize,
}

/// Checks an effect shader for `hook` ([`crate::effects`]): its size, the
/// subset (no entry points, resources, overrides or `limen_` names), the
/// colour function's signature and, if it declares one, the deformation's,
/// the loops, at most [`effects::MAX_READS`] picture reads per pixel (none
/// in a deformation), at most [`effects::MAX_INSTRUCTIONS`] of its own, and
/// naga's validation of the whole. Returns what it costs, or one message
/// saying what is wrong (with the line and column where there is one).
pub fn check_effect(hook: Hook, source: &str) -> Result<EffectCost, String> {
    if source.len() > effects::MAX_SOURCE {
        return Err(format!(
            "the shader is {} bytes; at most {}",
            source.len(),
            effects::MAX_SOURCE
        ));
    }
    let declarations = format!("{}{}", effects::INTERFACE, effects::CHECK_STUBS);
    let (module, checked) = parse_user(source, &declarations)?;
    refuse_foreign(
        &module,
        &checked,
        source.len(),
        "it reads the window through `window_picture` and `window_prev_picture`",
    )?;
    let user = source.len();
    let find = |name: &str| module.functions.iter().find(|(_, f)| f.name.as_deref() == Some(name));
    let vector = |ty: naga::Handle<naga::Type>, n: naga::VectorSize| matches!(module.types[ty].inner, naga::TypeInner::Vector { size, scalar } if size == n && scalar == naga::Scalar::F32);
    let anim = |ty: naga::Handle<naga::Type>| module.types[ty].name.as_deref() == Some("WindowAnim");
    let wanted = effects::signature(hook);
    let Some((color, function)) = find(hook.function()) else {
        return Err(format!("the shader has no `{wanted}`"));
    };
    let fits = function.arguments.len() == 2
        && vector(function.arguments[0].ty, naga::VectorSize::Bi)
        && anim(function.arguments[1].ty)
        && function
            .result
            .as_ref()
            .is_some_and(|r| vector(r.ty, naga::VectorSize::Quad));
    if !fits {
        return Err(format!(
            "{}`{}` must be `{wanted}`",
            place(&checked, user, module.functions.get_span(color)),
            hook.function()
        ));
    }
    let cost = limits(&module, &checked, user, color, &effects::READS)?;
    if cost.reads > effects::MAX_READS {
        return Err(format!(
            "`{}` reads the pictures {} times per pixel (a call in a loop counts once per step); at most {}",
            hook.function(),
            cost.reads,
            effects::MAX_READS
        ));
    }
    let mut deform = false;
    if let (Some(name), Some(wanted)) = (hook.deform(), effects::deform_signature(hook))
        && let Some((handle, function)) = find(name)
    {
        let fits = function.arguments.len() == 3
            && vector(function.arguments[0].ty, naga::VectorSize::Bi)
            && vector(function.arguments[1].ty, naga::VectorSize::Bi)
            && anim(function.arguments[2].ty)
            && function
                .result
                .as_ref()
                .is_some_and(|r| vector(r.ty, naga::VectorSize::Bi));
        if !fits {
            return Err(format!(
                "{}`{name}` must be `{wanted}`",
                place(&checked, user, module.functions.get_span(handle))
            ));
        }
        let c = limits(&module, &checked, user, handle, &effects::READS)?;
        if c.reads > 0 {
            return Err(format!(
                "{}`{name}` reads a picture; a deformation moves the grid only",
                place(&checked, user, module.functions.get_span(handle))
            ));
        }
        deform = true;
    }
    let instructions = instructions(&module, &checked, user);
    if instructions > effects::MAX_INSTRUCTIONS {
        return Err(format!(
            "the shader has {instructions} expressions and statements of its own; at most {}",
            effects::MAX_INSTRUCTIONS
        ));
    }
    validate(&checked, user)?;
    Ok(EffectCost {
        color: cost,
        deform,
        instructions,
    })
}

/// A number a constant expression of the shader evaluates to.
pub fn literal(l: &naga::Literal) -> Option<f64> {
    Some(match *l {
        naga::Literal::F32(v) => f64::from(v),
        naga::Literal::F64(v) => v,
        naga::Literal::U32(v) => f64::from(v),
        naga::Literal::I32(v) => f64::from(v),
        naga::Literal::U64(v) => v as f64,
        naga::Literal::I64(v) => v as f64,
        naga::Literal::AbstractInt(v) => v as f64,
        naga::Literal::AbstractFloat(v) => v,
        _ => return None,
    })
}

/// The static limits, function by function (each once; WGSL has no
/// recursion, so the calls form no cycle).
struct Analysis<'m, 'r> {
    module: &'m naga::Module,
    text: &'m str,
    user_len: usize,
    done: HashMap<naga::Handle<naga::Function>, Cost>,
    /// The compositor's functions that count as one read each.
    reads: &'r [&'r str],
}

/// How a loop's counter is compared with its bound: it goes on while
/// `counter OP bound`.
#[derive(Debug, Clone, Copy)]
enum Compare {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    NotEqual,
}

impl Compare {
    fn of(op: naga::BinaryOperator) -> Option<Self> {
        Some(match op {
            naga::BinaryOperator::Less => Compare::Less,
            naga::BinaryOperator::LessEqual => Compare::LessEqual,
            naga::BinaryOperator::Greater => Compare::Greater,
            naga::BinaryOperator::GreaterEqual => Compare::GreaterEqual,
            naga::BinaryOperator::NotEqual => Compare::NotEqual,
            _ => return None,
        })
    }

    /// The same with its sides swapped (`bound OP counter`).
    fn swapped(self) -> Self {
        match self {
            Compare::Less => Compare::Greater,
            Compare::LessEqual => Compare::GreaterEqual,
            Compare::Greater => Compare::Less,
            Compare::GreaterEqual => Compare::LessEqual,
            Compare::NotEqual => Compare::NotEqual,
        }
    }

    /// The opposite (`!(a OP b)`).
    fn negated(self) -> Option<Self> {
        Some(match self {
            Compare::Less => Compare::GreaterEqual,
            Compare::LessEqual => Compare::Greater,
            Compare::Greater => Compare::LessEqual,
            Compare::GreaterEqual => Compare::Less,
            Compare::NotEqual => return None,
        })
    }

    fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Compare::Less => a < b,
            Compare::LessEqual => a <= b,
            Compare::Greater => a > b,
            Compare::GreaterEqual => a >= b,
            Compare::NotEqual => a != b,
        }
    }
}

/// The scalar kind a counter steps in, for its overflow.
#[derive(Debug, Clone, Copy)]
enum Counter {
    U32,
    I32,
    F32,
}

impl Counter {
    fn of(module: &naga::Module, ty: naga::Handle<naga::Type>) -> Option<Self> {
        match module.types[ty].inner {
            naga::TypeInner::Scalar(naga::Scalar::U32) => Some(Counter::U32),
            naga::TypeInner::Scalar(naga::Scalar::I32) => Some(Counter::I32),
            naga::TypeInner::Scalar(naga::Scalar::F32) => Some(Counter::F32),
            _ => None,
        }
    }

    /// `v + by`, as the GPU computes it (integers wrap).
    fn add(self, v: f64, by: f64) -> f64 {
        match self {
            Counter::U32 => f64::from((v as i64 + by as i64).rem_euclid(1 << 32) as u32),
            Counter::I32 => f64::from((v as i64 + by as i64) as i32),
            Counter::F32 => f64::from((v as f32) + (by as f32)),
        }
    }
}

impl Analysis<'_, '_> {
    fn at(&self, span: naga::Span) -> String {
        place(self.text, self.user_len, span)
    }

    /// What one call of `f` costs.
    fn function(&mut self, f: naga::Handle<naga::Function>) -> Result<Cost, String> {
        if let Some(cost) = self.done.get(&f) {
            return Ok(*cost);
        }
        let function = &self.module.functions[f];
        let name = function.name.as_deref().unwrap_or("");
        // The compositor's stand-ins: each is one read.
        if self.reads.contains(&name) && self.at(self.module.functions.get_span(f)).is_empty() {
            return Ok(Cost { reads: 1, steps: 1 });
        }
        let cost = self.block(function, &function.body, 1)?;
        self.done.insert(f, cost);
        Ok(cost)
    }

    /// The cost of `block`, inside loops whose steps multiply to `outer`.
    fn block(&mut self, function: &naga::Function, block: &naga::Block, outer: u64) -> Result<Cost, String> {
        let mut cost = Cost { reads: 0, steps: 1 };
        let statements: Vec<(&naga::Statement, &naga::Span)> = block.span_iter().collect();
        for (k, &(statement, span)) in statements.iter().enumerate() {
            let inner = match statement {
                naga::Statement::Block(b) => self.block(function, b, outer)?,
                naga::Statement::If { accept, reject, .. } => {
                    let a = self.block(function, accept, outer)?;
                    let r = self.block(function, reject, outer)?;
                    Cost {
                        reads: a.reads + r.reads,
                        steps: a.steps.max(r.steps),
                    }
                }
                naga::Statement::Switch { cases, .. } => {
                    let mut all = Cost { reads: 0, steps: 1 };
                    for case in cases {
                        let c = self.block(function, &case.body, outer)?;
                        all.reads += c.reads;
                        all.steps = all.steps.max(c.steps);
                    }
                    all
                }
                naga::Statement::Loop { body, continuing, .. } => {
                    let n = self.loop_steps(function, &statements[..k], body, continuing, *span)?;
                    let nested = outer.saturating_mul(n);
                    if nested > MAX_NESTED_STEPS {
                        return Err(format!(
                            "{}loops inside each other take {nested} steps together; at most {MAX_NESTED_STEPS}",
                            self.at(*span)
                        ));
                    }
                    let b = self.block(function, body, nested)?;
                    let c = self.block(function, continuing, nested)?;
                    Cost {
                        reads: (b.reads + c.reads).saturating_mul(n),
                        steps: n.saturating_mul(b.steps.max(c.steps)),
                    }
                }
                naga::Statement::Call { function: f, .. } => {
                    let callee = self.function(*f)?;
                    let nested = outer.saturating_mul(callee.steps);
                    if nested > MAX_NESTED_STEPS {
                        return Err(format!(
                            "{}this call runs loops of {} steps inside loops of {outer}; at most {MAX_NESTED_STEPS} together",
                            self.at(*span),
                            callee.steps
                        ));
                    }
                    callee
                }
                _ => continue,
            };
            cost.reads = cost.reads.saturating_add(inner.reads);
            cost.steps = cost.steps.max(inner.steps);
        }
        Ok(cost)
    }

    /// How many steps a loop takes, if it can be counted: a `for` loop
    /// whose counter starts at a constant (set by the statements `before`
    /// it in its block, or where it is declared), goes on while it compares
    /// with a constant, is stepped by a constant in the loop's update and
    /// is not written anywhere else.
    fn loop_steps(
        &self,
        function: &naga::Function,
        before: &[(&naga::Statement, &naga::Span)],
        body: &naga::Block,
        continuing: &naga::Block,
        span: naga::Span,
    ) -> Result<u64, String> {
        let refuse = |why: &str| {
            Err(format!(
                "{}a loop limen cannot count ({why}): a shader's loops are `for (var i = A; i < B; i += C)` with constants A, B and C, at most {MAX_LOOP_STEPS} steps",
                self.at(span)
            ))
        };
        let exprs = &function.expressions;
        // The value of a constant expression.
        let constant = |h: naga::Handle<naga::Expression>| -> Option<f64> {
            match &exprs[h] {
                naga::Expression::Literal(l) => literal(l),
                naga::Expression::Constant(c) => {
                    match &self.module.global_expressions[self.module.constants[*c].init] {
                        naga::Expression::Literal(l) => literal(l),
                        naga::Expression::ZeroValue(_) => Some(0.0),
                        _ => None,
                    }
                }
                naga::Expression::ZeroValue(_) => Some(0.0),
                _ => None,
            }
        };
        let variable = |h: naga::Handle<naga::Expression>| match exprs[h] {
            naga::Expression::LocalVariable(v) => Some(v),
            _ => None,
        };
        let loaded = |h: naga::Handle<naga::Expression>| match exprs[h] {
            naga::Expression::Load { pointer } => variable(pointer),
            _ => None,
        };

        // The condition: the first statement that is not an `Emit`, an
        // `if` that breaks.
        let first = body.iter().find(|s| !matches!(s, naga::Statement::Emit(_)));
        let Some(naga::Statement::If {
            condition,
            accept,
            reject,
        }) = first
        else {
            return refuse("it has no condition");
        };
        let breaks = |b: &naga::Block| {
            let mut left = b.iter().filter(|s| !matches!(s, naga::Statement::Emit(_)));
            matches!(left.next(), Some(naga::Statement::Break)) && left.next().is_none()
        };
        let goes_on_while_true = if accept.is_empty() && breaks(reject) {
            true
        } else if reject.is_empty() && breaks(accept) {
            false
        } else {
            return refuse("its condition is not a plain comparison");
        };
        let naga::Expression::Binary { op, left, right } = exprs[*condition] else {
            return refuse("its condition is not a comparison");
        };
        let Some(compare) = Compare::of(op) else {
            return refuse("its condition is not a comparison");
        };
        let (counter, compare, bound) = match (loaded(left), loaded(right)) {
            (Some(v), None) => (v, compare, constant(right)),
            (None, Some(v)) => (v, compare.swapped(), constant(left)),
            _ => return refuse("its condition does not compare a counter with a constant"),
        };
        let Some(bound) = bound else {
            return refuse("its bound is not a constant");
        };
        let compare = if goes_on_while_true {
            compare
        } else {
            match compare.negated() {
                Some(c) => c,
                None => return refuse("its condition is not a plain comparison"),
            }
        };
        let local = &function.local_variables[counter];
        let Some(kind) = Counter::of(self.module, local.ty) else {
            return refuse("its counter is not a u32, an i32 or an f32");
        };

        // The step: the update stores counter ± constant, and nothing else.
        let stores: Vec<&naga::Statement> = continuing
            .iter()
            .filter(|s| !matches!(s, naga::Statement::Emit(_)))
            .collect();
        let step = match stores.as_slice() {
            [naga::Statement::Store { pointer, value }] if variable(*pointer) == Some(counter) => match exprs[*value] {
                naga::Expression::Binary {
                    op: naga::BinaryOperator::Add,
                    left,
                    right,
                } => match (loaded(left), loaded(right)) {
                    (Some(v), None) if v == counter => constant(right),
                    (None, Some(v)) if v == counter => constant(left),
                    _ => None,
                },
                naga::Expression::Binary {
                    op: naga::BinaryOperator::Subtract,
                    left,
                    right,
                } if loaded(left) == Some(counter) => constant(right).map(|c| -c),
                _ => None,
            },
            _ => None,
        };
        let Some(step) = step else {
            return refuse("its update does not step its counter by a constant");
        };
        if writes(function, body, counter) {
            return refuse("its counter is written inside the loop");
        }

        // The start: the counter's last store before the loop, or its
        // initial value.
        let mut start = None;
        let mut stored = false;
        for (s, _) in before.iter().rev() {
            if let naga::Statement::Store { pointer, value } = s
                && variable(*pointer) == Some(counter)
            {
                start = constant(*value);
                stored = true;
                break;
            }
        }
        if !stored {
            start = match local.init {
                Some(init) => constant(init),
                None => Some(0.0),
            };
        }
        let Some(mut value) = start else {
            return refuse("its counter does not start at a constant");
        };

        let mut steps = 0;
        while compare.holds(value, bound) {
            steps += 1;
            if steps > MAX_LOOP_STEPS {
                return refuse(&format!("more than {MAX_LOOP_STEPS} steps"));
            }
            value = kind.add(value, step);
        }
        Ok(steps)
    }
}

/// Whether anything in `block` writes `counter`: a store to it (or a part
/// of it), or a pointer to it passed to a function.
fn writes(function: &naga::Function, block: &naga::Block, counter: naga::Handle<naga::LocalVariable>) -> bool {
    let exprs = &function.expressions;
    // Whether the pointer `h` points into the counter.
    let into = |mut h: naga::Handle<naga::Expression>| loop {
        match exprs[h] {
            naga::Expression::LocalVariable(v) => return v == counter,
            naga::Expression::Access { base, .. } | naga::Expression::AccessIndex { base, .. } => h = base,
            _ => return false,
        }
    };
    block.iter().any(|s| match s {
        naga::Statement::Store { pointer, .. } => into(*pointer),
        naga::Statement::Call { arguments, .. } => arguments.iter().any(|a| into(*a)),
        naga::Statement::Atomic { pointer, .. } => into(*pointer),
        naga::Statement::Block(b) => writes(function, b, counter),
        naga::Statement::If { accept, reject, .. } => {
            writes(function, accept, counter) || writes(function, reject, counter)
        }
        naga::Statement::Switch { cases, .. } => cases.iter().any(|c| writes(function, &c.body, counter)),
        naga::Statement::Loop { body, continuing, .. } => {
            writes(function, body, counter) || writes(function, continuing, counter)
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FADE: &str = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    return window_picture(coords) * anim.progress;\n}\n";

    fn err(hook: Hook, source: &str) -> String {
        check_effect(hook, source).unwrap_err()
    }

    #[test]
    fn a_good_shader_passes_with_its_cost() {
        let c = check_effect(Hook::Open, FADE).unwrap();
        assert_eq!(c.color.reads, 1);
        assert!(!c.deform);
        // Every field of the interface can be read.
        let all = "fn workspace_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    let a = window_prev_picture(coords + anim.direction * anim.progress);\n    let b = window_picture(coords);\n    let k = anim.params[0].x + anim.params[3].w + anim.focused + anim.seed + anim.time + anim.scale;\n    let r = anim.window.x + anim.output.w + anim.origin.y + anim.size.x + anim.size_from.y + anim.size_to.x;\n    return mix(a, b, anim.progress) + anim.palette.accent * 0.0 * (k + r);\n}\n";
        assert_eq!(check_effect(Hook::Switch, all).unwrap().color.reads, 2);
    }

    #[test]
    fn each_refusal_says_why() {
        let base = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> { return vec4<f32>(0.0); }\n";
        for (extra, what) in [
            (
                "@fragment fn main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }",
                "entry point",
            ),
            (
                "@group(0) @binding(9) var<uniform> mine: vec4<f32>;",
                "no resources of its own",
            ),
            (
                "@group(0) @binding(1) var other: texture_2d<f32>;",
                "no resources of its own",
            ),
            ("var<workgroup> shared_data: array<f32, 4>;", "no resources of its own"),
            ("override speed: f32 = 1.0;", "override"),
            ("fn limen_helper() -> f32 { return 1.0; }", "limen_"),
        ] {
            let e = err(Hook::Open, &format!("{base}{extra}"));
            assert!(e.contains(what), "{extra}: {e}");
        }
        // No function for the hook; a wrong signature.
        assert!(err(Hook::Close, FADE).contains("no `fn close_color("));
        assert!(
            err(
                Hook::Open,
                "fn open_color(coords: vec2<f32>) -> vec4<f32> { return vec4<f32>(0.0); }"
            )
            .contains("must be `fn open_color(")
        );
        // A syntax error names its line.
        let e = err(
            Hook::Open,
            "// x\nfn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    return window_picture(coords) * ;\n}\n",
        );
        assert!(e.starts_with("3:"), "{e}");
        // Too large.
        assert!(err(Hook::Open, &format!("{FADE}{}", "//\n".repeat(effects::MAX_SOURCE))).contains("at most"));
    }

    #[test]
    fn loops_that_cannot_be_counted_are_refused() {
        let endless = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    loop { c += vec4<f32>(0.001); if c.a > 2.0 { break; } }\n    return c;\n}\n";
        assert!(err(Hook::Open, endless).contains("cannot count"));
        let whiles = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var i = 0;\n    while i < 1000000 { i += 1; }\n    return vec4<f32>(f32(i));\n}\n";
        assert!(err(Hook::Open, whiles).contains("cannot count"));
        let long = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = 0.0;\n    for (var i = 0; i < 100; i++) { c += 1.0; }\n    return vec4<f32>(c);\n}\n";
        assert!(err(Hook::Open, long).contains("more than 64 steps"));
        let nested = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = 0.0;\n    for (var i = 0; i < 60; i++) { for (var j = 0; j < 60; j++) { c += 1.0; } }\n    return vec4<f32>(c);\n}\n";
        assert!(err(Hook::Open, nested).contains("together"));
        let moving_bound = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = 0.0;\n    for (var i = 0.0; i < anim.size.x; i += 1.0) { c += 1.0; }\n    return vec4<f32>(c);\n}\n";
        assert!(err(Hook::Open, moving_bound).contains("not a constant"));
        let fine = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    for (var i = 0; i < 8; i++) { c += window_picture(coords + vec2<f32>(f32(i) * 0.01, 0.0)); }\n    return c / 8.0;\n}\n";
        assert_eq!(check_effect(Hook::Open, fine).unwrap().color.reads, 8);
    }

    #[test]
    fn too_many_reads_are_refused() {
        let greedy = "fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    for (var i = 0; i < 64; i++) { c += window_picture(coords + vec2<f32>(f32(i) * 0.01, 0.0)); }\n    return c / 64.0;\n}\n";
        let e = err(Hook::Open, greedy);
        assert!(e.contains("64 times per pixel"), "{e}");
        // Through a helper too.
        let helper = "fn twice(c: vec2<f32>) -> vec4<f32> { return window_picture(c) + window_prev_picture(c); }\nfn resize_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    for (var i = 0; i < 9; i++) { c += twice(coords); }\n    return c;\n}\n";
        assert!(err(Hook::Resize, helper).contains("18 times"));
    }

    #[test]
    fn a_deformation_is_checked_too() {
        let good = format!(
            "{FADE}fn open_deform(grid: vec2<f32>, lag: vec2<f32>, anim: WindowAnim) -> vec2<f32> {{\n    return mix(anim.origin, grid, anim.progress) + lag;\n}}\n"
        );
        assert!(check_effect(Hook::Open, &good).unwrap().deform);
        let wrong =
            format!("{FADE}fn open_deform(grid: vec2<f32>, anim: WindowAnim) -> vec2<f32> {{ return grid; }}\n");
        assert!(err(Hook::Open, &wrong).contains("must be `fn open_deform("));
        let reads = format!(
            "{FADE}fn open_deform(grid: vec2<f32>, lag: vec2<f32>, anim: WindowAnim) -> vec2<f32> {{ return grid + window_picture(grid).xy; }}\n"
        );
        assert!(err(Hook::Open, &reads).contains("moves the grid only"));
        // A hook without a deformation ignores a function of that name.
        let focus =
            "fn focus_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> { return window_picture(coords); }\n";
        assert!(!check_effect(Hook::Focus, focus).unwrap().deform);
    }

    #[test]
    fn a_huge_shader_is_refused_by_its_instructions() {
        let mut body =
            String::from("fn open_color(coords: vec2<f32>, anim: WindowAnim) -> vec4<f32> {\n    var c = 0.0;\n");
        for i in 0..2000 {
            body.push_str(&format!("    c = c * 0.5 + {i}.0;\n"));
        }
        body.push_str("    return vec4<f32>(c);\n}\n");
        assert!(body.len() < effects::MAX_SOURCE);
        assert!(err(Hook::Open, &body).contains("expressions and statements"));
    }

    #[test]
    fn the_shipped_effects_pass() {
        for (name, hook, source) in effects::LIBRARY {
            let c = check_effect(hook, source).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                c.deform,
                hook.deform().is_some() && source.contains("_deform("),
                "{name}"
            );
        }
    }

    #[test]
    fn names_of_the_interface_clash() {
        let source = format!("{FADE}fn window_picture(c: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(0.0); }}");
        assert!(check_effect(Hook::Open, &source).is_err());
    }
}
