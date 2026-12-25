//! Keep the edges of triangles true on Metal without a sample mask.
//!
//! Metal can merge neighbouring triangles, and a pixel on their shared edge then takes its slopes
//! from the neighbour. An opaque entry therefore writes a sample mask with every bit set. That also
//! switches off hidden-surface removal, so an Apple chip shades every layer of an opaque scene and
//! not only the nearest. An entry that reads its barycentric coordinates keeps its edges too and
//! costs nothing. WGSL has no way to say that without giving every opaque entry another input, so
//! the parsed shader is changed here, where every shader of a device is made.

use wgpu::naga::{
    BinaryOperator, Binding, BuiltIn, EntryPoint, Expression, Function, FunctionArgument,
    FunctionResult, Handle, Literal, Module, Scalar, ShaderStage, Span, Statement, StructMember,
    Type, TypeInner, VectorSize, front::wgsl,
};

/// How an opaque entry says that it keeps its edges, in WGSL.
const MASK: &str = "@builtin(sample_mask)";
const NOWHERE: Span = Span::UNDEFINED;

/// `source` with every mask that a fragment entry writes replaced by a read of its barycentric
/// coordinates. `None` when it writes none, or doesn't parse and has to be refused in its own words.
pub(super) fn without_masks(source: &str) -> Option<Module> {
    if !source.contains(MASK) {
        return None;
    }
    let mut module = wgsl::parse_str(source).ok()?;
    let mut entries = std::mem::take(&mut module.entry_points);
    let mut changed = false;
    for entry in &mut entries {
        if entry.stage == ShaderStage::Fragment {
            changed |= read_barycentrics(&mut module, entry);
        }
    }
    module.entry_points = entries;
    changed.then_some(module)
}

fn is_mask(member: &StructMember) -> bool {
    matches!(member.binding, Some(Binding::BuiltIn(BuiltIn::SampleMask)))
}

fn is_colour(module: &Module, member: &StructMember) -> bool {
    matches!(member.binding, Some(Binding::Location { location: 0, .. }))
        && matches!(
            module.types[member.ty].inner,
            TypeInner::Vector { size: VectorSize::Quad, scalar } if scalar == Scalar::F32
        )
}

/// Make the entry an ordinary function, and call it from an entry that leaves its mask out.
fn read_barycentrics(module: &mut Module, entry: &mut EntryPoint) -> bool {
    let Some(result) = &entry.function.result else {
        return false;
    };
    let TypeInner::Struct { members, span } = module.types[result.ty].inner.clone() else {
        return false;
    };
    let Some(colour) = members.iter().position(|member| is_colour(module, member)) else {
        return false;
    };
    if !members.iter().any(is_mask) {
        return false;
    }
    let kept: Vec<_> = (0_u32..)
        .zip(members)
        .filter(|(_, member)| !is_mask(member))
        .collect();
    let mut add = |name: Option<&str>, inner| {
        let name = name.map(Into::into);
        module.types.insert(Type { name, inner }, NOWHERE)
    };
    let barycentrics = add(
        None,
        TypeInner::Vector {
            size: VectorSize::Tri,
            scalar: Scalar::F32,
        },
    );
    let output = add(
        Some("CoveredOutput"),
        TypeInner::Struct {
            members: kept.iter().map(|(_, member)| member.clone()).collect(),
            span,
        },
    );

    let mut body = std::mem::take(&mut entry.function);
    let mut arguments = body.arguments.clone();
    for argument in &mut body.arguments {
        argument.binding = None;
    }
    if let Some(result) = &mut body.result {
        result.binding = None;
    }
    body.name = Some(format!("{}_covered", entry.name));
    let body = module.functions.append(body, NOWHERE);
    arguments.push(FunctionArgument {
        name: Some("barycentrics".into()),
        ty: barycentrics,
        binding: Some(Binding::BuiltIn(BuiltIn::Barycentric { perspective: true })),
    });
    entry.function = call(&entry.name, body, arguments, output, &kept, colour);
    true
}

fn call(
    name: &str,
    body: Handle<Function>,
    arguments: Vec<FunctionArgument>,
    output: Handle<Type>,
    kept: &[(u32, StructMember)],
    colour: usize,
) -> Function {
    let mut function = Function {
        name: Some(name.into()),
        result: Some(FunctionResult {
            ty: output,
            binding: None,
        }),
        ..Function::default()
    };
    let own = u32::try_from(arguments.len() - 1).unwrap_or(u32::MAX);
    let expressions = &mut function.expressions;
    let mut put = |expression| expressions.append(expression, NOWHERE);
    let given = (0..own)
        .map(|index| put(Expression::FunctionArgument(index)))
        .collect();
    let barycentrics = put(Expression::FunctionArgument(own));
    let shaded = put(Expression::CallResult(body));
    // No coordinate is ever this small, so nothing is added. The compiler can't know that, and so
    // the coordinates reach the output, which is what keeps a triangle its own.
    let never = put(Expression::Literal(Literal::F32(-1e30)));
    let some = put(Expression::Literal(Literal::F32(0.1)));
    let none = put(Expression::Literal(Literal::F32(0.0)));
    let first = function.expressions.len();
    let mut put = |expression| function.expressions.append(expression, NOWHERE);
    let mut parts: Vec<_> = kept
        .iter()
        .map(|&(index, _)| {
            put(Expression::AccessIndex {
                base: shaded,
                index,
            })
        })
        .collect();
    let coordinate = put(Expression::AccessIndex {
        base: barycentrics,
        index: 0,
    });
    let condition = put(Expression::Binary {
        op: BinaryOperator::Less,
        left: coordinate,
        right: never,
    });
    let value = put(Expression::Select {
        condition,
        accept: some,
        reject: none,
    });
    let value = put(Expression::Splat {
        size: VectorSize::Quad,
        value,
    });
    let place = kept.iter().position(|&(index, _)| index as usize == colour);
    if let Some(place) = place {
        parts[place] = put(Expression::Binary {
            op: BinaryOperator::Add,
            left: parts[place],
            right: value,
        });
    }
    let value = put(Expression::Compose {
        ty: output,
        components: parts,
    });
    let made = function.expressions.range_from(first);
    for statement in [
        Statement::Call {
            function: body,
            arguments: given,
            result: Some(shaded),
        },
        Statement::Emit(made),
        Statement::Return { value: Some(value) },
    ] {
        function.body.push(statement, NOWHERE);
    }
    function.arguments = arguments;
    function
}

#[cfg(test)]
mod tests;
