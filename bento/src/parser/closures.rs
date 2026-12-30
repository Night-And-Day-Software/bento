//! Lift closures to ordinary records and receiver methods.
use super::*;
use std::collections::HashSet;

pub(super) fn expand(module: &mut Module, include_tests: bool) -> Result<(), Error> {
    let mut generated = Program {
        traits: vec![],
        records: vec![],
        functions: vec![],
        io: false,
    };
    for f in &mut module.program.functions {
        let locals = f.params.iter().map(|(n, _)| n.0.clone()).collect();
        block(&mut f.body, locals, &mut generated)?;
    }
    if include_tests {
        for test in &mut module.tests {
            block(&mut test.body, HashSet::new(), &mut generated)?;
        }
    }
    module.program.records.extend(generated.records);
    module.program.functions.extend(generated.functions);
    Ok(())
}

fn block(
    body: &mut [Statement],
    mut locals: HashSet<String>,
    out: &mut Program,
) -> Result<(), Error> {
    use Statement::*;
    for stmt in body {
        match stmt {
            Closure(mutable, name, signature, borrows, params, result, body) => {
                let span = name.1;
                let owner = format!("$closure{}", span.start);
                let mut visible = locals.clone();
                for (n, _) in params.iter() {
                    if n.0 == "self" {
                        return Err((n.1, "reserved closure parameter".into()));
                    }
                    visible.remove(&n.0);
                }
                // Lift inside out so inner initializers expose transitive captures.
                let mut inner = locals.clone();
                inner.extend(params.iter().map(|(n, _)| n.0.clone()));
                block(body, inner, out)?;
                let mut captures = vec![];
                capture_block(body, visible, &mut captures)?;
                let mut modes = std::collections::HashMap::new();
                for (mode, n) in borrows.iter() {
                    if *mode == Mode::Exclusive && !*mutable {
                        return Err((n.1, "mutable capture requires a var closure".into()));
                    }
                    if !captures.iter().any(|c| c.0 == n.0) {
                        return Err((n.1, "expected a captured local".into()));
                    }
                    if modes.insert(n.0.clone(), *mode).is_some() {
                        return Err((n.1, "duplicate closure capture".into()));
                    }
                }
                let mut lifetimes = vec![];
                let mut fields = vec![];
                let mut generics = vec![];
                let mut init = vec![];
                for (i, n) in captures.into_iter().enumerate() {
                    let ty = (format!("$Capture{i}"), span);
                    generics.push((ty.clone(), None));
                    let mode = modes.get(&n.0).copied().unwrap_or(Mode::Owned);
                    let mut field = annotation(ty, mode);
                    let value = if mode == Mode::Owned {
                        Expr::Local(n.clone())
                    } else {
                        let lifetime = (format!("$capture{i}"), n.1);
                        field.lifetime = Some(lifetime.clone());
                        lifetimes.push(lifetime);
                        Expr::Borrow(n.clone(), mode)
                    };
                    fields.push(Field {
                        name: n.clone(),
                        annotation: field,
                        public: true,
                        default: None,
                    });
                    init.push((n, value));
                }
                let receiver = if fields.is_empty() {
                    owner.clone()
                } else {
                    "Self".into()
                };
                if fields.is_empty() {
                    let unit = ("$unit".into(), span);
                    fields.push(Field {
                        name: unit.clone(),
                        annotation: annotation(("boolean".into(), span), Mode::Owned),
                        public: true,
                        default: None,
                    });
                    init.push((unit, Expr::Boolean(false)));
                }
                out.records.push(Record {
                    name: (owner.clone(), span),
                    fields,
                    generics,
                    trait_blocks: vec![],
                    implements: vec![],
                    variants: vec![],
                    class: false,
                    lifetimes,
                    move_only: false,
                    destructor: None,
                });
                params.insert(
                    0,
                    (
                        ("self".into(), span),
                        annotation(
                            (receiver, span),
                            if *mutable {
                                Mode::Exclusive
                            } else {
                                Mode::Shared
                            },
                        ),
                    ),
                );
                let (result, never) = function_result(Some(result.clone()));
                out.functions.push(Function {
                    name: (format!("{owner}.call"), span),
                    owner: Some(owner.clone()),
                    public: true,
                    params: std::mem::take(params),
                    result,
                    body: std::mem::take(body),
                    foreign: None,
                    hybrid_conditions: vec![],
                    test: None,
                    generics: vec![],
                    never,
                    lifetimes: vec![],
                    bounds: vec![],
                });
                locals.insert(name.0.clone());
                *stmt = Bind(
                    *mutable,
                    name.clone(),
                    signature.take(),
                    Some(Expr::Record((owner, span), init)),
                );
            }
            Bind(_, n, ..) => {
                locals.insert(n.0.clone());
            }
            If(_, a, b) => {
                block(a, locals.clone(), out)?;
                block(b, locals.clone(), out)?;
            }
            For(n, _, _, _, b) => {
                let mut inner = locals.clone();
                inner.insert(n.0.clone());
                block(b, inner, out)?;
            }
            Match(_, _, arms) => {
                for arm in arms {
                    let mut inner = locals.clone();
                    inner.extend(arm.bindings.iter().map(|n| n.0.clone()));
                    block(&mut arm.body, inner, out)?;
                }
            }
            While(_, b) | Block(b) | Unsafe(b) | Proof(_, _, b) => block(b, locals.clone(), out)?,
            _ => {}
        }
    }
    Ok(())
}

fn annotation(name: Name, mode: Mode) -> Annotation {
    Annotation {
        name,
        mode,
        lifetime: None,
        args: vec![],
    }
}

fn capture_place(n: &mut Name, locals: &HashSet<String>, captures: &mut Vec<Name>) {
    let root = n.0.split('.').next().unwrap();
    if locals.contains(root) {
        if !captures.iter().any(|v| v.0 == root) {
            captures.push((root.to_owned(), n.1));
        }
        n.0.insert_str(0, "self.");
    }
}

fn capture_block(
    body: &mut [Statement],
    mut visible: HashSet<String>,
    captures: &mut Vec<Name>,
) -> Result<(), Error> {
    use Statement::*;
    for stmt in body {
        match stmt {
            Closure(..) => unreachable!("inner closures already lifted"),
            Bind(_, n, _, init) => {
                if let Some(e) = init {
                    capture(e, &visible, captures);
                }
                visible.remove(&n.0);
            }
            Assign(n, _, e) | IndexedAssign(n, _, _, e) => {
                capture_place(n, &visible, captures);
                capture(e, &visible, captures);
                if let IndexedAssign(_, indices, ..) = stmt {
                    for i in indices {
                        capture(i, &visible, captures);
                    }
                }
            }
            Call(n, args) => {
                capture_place(n, &visible, captures);
                for arg in args {
                    capture(arg, &visible, captures);
                }
            }
            Return(_, Some(e)) | Print(_, e) | IndexedCall(e) => capture(e, &visible, captures),
            If(e, a, b) => {
                capture(e, &visible, captures);
                capture_block(a, visible.clone(), captures)?;
                capture_block(b, visible.clone(), captures)?;
            }
            While(e, b) => {
                if let Some(e) = e {
                    capture(e, &visible, captures);
                }
                capture_block(b, visible.clone(), captures)?;
            }
            For(n, a, b, _, body) => {
                capture(a, &visible, captures);
                capture(b, &visible, captures);
                let mut inner = visible.clone();
                inner.remove(&n.0);
                capture_block(body, inner, captures)?;
            }
            Match(_, e, arms) => {
                capture(e, &visible, captures);
                for arm in arms {
                    let mut inner = visible.clone();
                    for n in &arm.bindings {
                        inner.remove(&n.0);
                    }
                    capture_block(&mut arm.body, inner, captures)?;
                }
            }
            Proof(_, conditions, b) => {
                for (e, _) in conditions {
                    capture(e, &visible, captures);
                }
                capture_block(b, visible.clone(), captures)?;
            }
            Block(b) | Unsafe(b) => capture_block(b, visible.clone(), captures)?,
            Return(_, None) | Jump(..) => {}
        }
    }
    Ok(())
}

fn capture(e: &mut Expr, locals: &HashSet<String>, captures: &mut Vec<Name>) {
    use Expr::*;
    match e {
        Local(n) | Clone(n) | Move(n) | Borrow(n, _) => capture_place(n, locals, captures),
        Call(n, args) => {
            capture_place(n, locals, captures);
            for a in args {
                capture(a, locals, captures);
            }
        }
        Record(_, fields) => {
            for (_, v) in fields {
                capture(v, locals, captures);
            }
        }
        Binary(_, a, b) => {
            capture(a, locals, captures);
            capture(b, locals, captures);
        }
        Unary(_, a) | Cast(a, _) | Try(a, _) => capture(a, locals, captures),
        Project(a, _, indices) | Indexed(a, indices) => {
            capture(a, locals, captures);
            for i in indices {
                capture(i, locals, captures);
            }
        }
        Boolean(_) | CString(_) | String(_) | Number(_) | Decimal(_) | Char(_) => {}
    }
}
