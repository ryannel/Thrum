//! Which shaders have no loop that could run for ever.
//!
//! A loop without an end is undefined in Metal, which may then drop the code round it, so every loop
//! gets a count of its own that ends it after 2^64 turns. That count costs a street a sixteenth of
//! its picture. A loop that counts to a bound ends by itself, and needs none. What counts here is a
//! `for` that steps a whole number of its own towards a bound, and a search of a ray query.

use wgpu::naga::{
    BinaryOperator, Block, Expression, Function, Handle, Literal, LocalVariable, Module, Range,
    RayQueryFunction, Statement,
};

/// Whether every loop of the shader ends by itself.
pub(crate) fn all_end(module: &Module) -> bool {
    module
        .functions
        .iter()
        .map(|(_, function)| function)
        .chain(module.entry_points.iter().map(|entry| &entry.function))
        .all(|function| {
            let mut ends = true;
            each(&function.body, &mut |statement| {
                if let Statement::Loop {
                    body, continuing, ..
                } = statement
                {
                    ends &= counts(module, function, body, continuing) || searches(body);
                }
            });
            ends
        })
}

/// Call `see` for each statement of a block and of the blocks inside it.
fn each<'a>(block: &'a Block, see: &mut impl FnMut(&'a Statement)) {
    for statement in block {
        see(statement);
        match statement {
            Statement::Block(inner) => each(inner, see),
            Statement::If { accept, reject, .. } => {
                each(accept, see);
                each(reject, see);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    each(&case.body, see);
                }
            }
            Statement::Loop {
                body, continuing, ..
            } => {
                each(body, see);
                each(continuing, see);
            }
            _ => {}
        }
    }
}

/// The condition that a loop asks first, each time, and goes on by. With it what was worked out for it.
fn condition(body: &Block) -> Option<(Handle<Expression>, Vec<Range<Expression>>)> {
    let mut fresh = Vec::new();
    for statement in body {
        match statement {
            Statement::Emit(range) => fresh.push(range.clone()),
            Statement::RayQuery { .. } => {}
            Statement::If {
                condition,
                accept,
                reject,
            } if accept.is_empty() && matches!(reject.first(), Some(Statement::Break)) => {
                return Some((*condition, fresh));
            }
            _ => return None,
        }
    }
    None
}

/// Whether the loop asks a ray query for its next candidate each time. A search ends with the scene.
fn searches(body: &Block) -> bool {
    let mut proceeds = None;
    for statement in body {
        if let Statement::RayQuery {
            fun: RayQueryFunction::Proceed { result },
            ..
        } = statement
        {
            proceeds = Some(*result);
            break;
        }
    }
    let mut starts = false;
    each(body, &mut |statement| {
        starts |= matches!(
            statement,
            Statement::RayQuery {
                fun: RayQueryFunction::Initialize { .. },
                ..
            } | Statement::Call { .. }
        );
    });
    !starts && proceeds.is_some() && condition(body).map(|(asked, _)| asked) == proceeds
}

/// Whether the loop steps a local whole number by a fixed amount towards a bound, and nothing else writes it.
fn counts(module: &Module, function: &Function, body: &Block, continuing: &Block) -> bool {
    let Some((asked, fresh)) = condition(body) else {
        return false;
    };
    let is_fresh = |handle: Handle<Expression>| {
        fresh
            .iter()
            .any(|range| range.clone().any(|emitted| emitted == handle))
    };
    let Expression::Binary { op, left, right } = function.expressions[asked] else {
        return false;
    };
    let counter = |handle| match function.expressions[handle] {
        Expression::Load { pointer } if is_fresh(handle) => local(function, pointer),
        _ => None,
    };
    // Which way the count has to go, whether it may stand on the bound, and what the bound is.
    let (count, up, reaches, bound) = match (op, counter(left), counter(right)) {
        (BinaryOperator::Less, Some(count), _) => (count, true, false, right),
        (BinaryOperator::LessEqual, Some(count), _) => (count, true, true, right),
        (BinaryOperator::Greater, Some(count), _) => (count, false, false, right),
        (BinaryOperator::Greater, _, Some(count)) => (count, true, false, left),
        (BinaryOperator::GreaterEqual, _, Some(count)) => (count, true, true, left),
        (BinaryOperator::Less, _, Some(count)) => (count, false, false, left),
        _ => return false,
    };
    if !is_fresh(asked) {
        return false;
    }
    let mut writes = 0;
    let mut writes_it = |statement: &Statement| match statement {
        Statement::Store { pointer, .. } => {
            writes += u32::from(root(function, *pointer) == Some(count));
        }
        Statement::Call { arguments, .. } => {
            let given = arguments
                .iter()
                .filter(|argument| root(function, **argument) == Some(count));
            writes += u32::try_from(given.count()).unwrap_or(u32::MAX);
        }
        _ => {}
    };
    each(body, &mut writes_it);
    each(continuing, &mut writes_it);
    if writes != 1 {
        return false;
    }
    let step = continuing.iter().find_map(|statement| match statement {
        Statement::Store { pointer, value } if local(function, *pointer) == Some(count) => {
            step(module, function, count, *value)
        }
        _ => None,
    });
    let Some((forward, by)) = step else {
        return false;
    };
    // A bound that is only known when the shader runs could be the last number there is, which a
    // count that has to pass it, or that skips some, would step over and begin again.
    let known = whole(module, function, bound).is_some_and(|bound| bound.unsigned_abs() < 1 << 30);
    forward == up && by > 0 && (known || (by == 1 && !reaches))
}

/// The local variable that a pointer is.
fn local(function: &Function, pointer: Handle<Expression>) -> Option<Handle<LocalVariable>> {
    match function.expressions[pointer] {
        Expression::LocalVariable(variable) => Some(variable),
        _ => None,
    }
}

/// The local variable that a pointer leads into.
fn root(function: &Function, pointer: Handle<Expression>) -> Option<Handle<LocalVariable>> {
    match function.expressions[pointer] {
        Expression::Access { base, .. } | Expression::AccessIndex { base, .. } => {
            root(function, base)
        }
        _ => local(function, pointer),
    }
}

/// Whether `value` is the count and a fixed amount more, or less, and that amount.
fn step(
    module: &Module,
    function: &Function,
    count: Handle<LocalVariable>,
    value: Handle<Expression>,
) -> Option<(bool, i64)> {
    let Expression::Binary { op, left, right } = function.expressions[value] else {
        return None;
    };
    let Expression::Load { pointer } = function.expressions[left] else {
        return None;
    };
    if local(function, pointer) != Some(count) {
        return None;
    }
    let by = whole(module, function, right)?;
    match op {
        BinaryOperator::Add => Some((true, by)),
        BinaryOperator::Subtract => Some((false, by)),
        _ => None,
    }
}

/// A whole number that is written in the shader.
fn whole(module: &Module, function: &Function, handle: Handle<Expression>) -> Option<i64> {
    let literal = match function.expressions[handle] {
        Expression::Literal(literal) => literal,
        Expression::Constant(constant) => {
            match module.global_expressions[module.constants[constant].init] {
                Expression::Literal(literal) => literal,
                _ => return None,
            }
        }
        _ => return None,
    };
    match literal {
        Literal::I32(value) => Some(value.into()),
        Literal::U32(value) => Some(value.into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
