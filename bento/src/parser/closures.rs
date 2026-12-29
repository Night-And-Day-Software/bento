//! Lift expression closures to ordinary records and shared receiver methods.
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
            Closure(name, params, result, expr) => {
                let span = name.1;
                let owner = format!("$closure{}", span.start);
                let mut visible = locals.clone();
                for (n, _) in params.iter() {
                    if n.0 == "self" {
                        return Err((n.1, "reserved closure parameter".into()));
                    }
                    visible.remove(&n.0);
                }
                let mut captures = vec![];
                capture(expr, &visible, &mut captures);
                let mut fields = vec![];
                let mut generics = vec![];
                let mut init = vec![];
                for (i, n) in captures.into_iter().enumerate() {
                    let ty = (format!("$Capture{i}"), span);
                    generics.push((ty.clone(), None));
                    fields.push(Field {
                        name: n.clone(),
                        annotation: annotation(ty, Mode::Owned),
                        public: true,
                        default: None,
                    });
                    init.push((n.clone(), Expr::Local(n)));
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
                    lifetimes: vec![],
                    destructor: None,
                });
                params.insert(
                    0,
                    (
                        ("self".into(), span),
                        annotation((receiver, span), Mode::Shared),
                    ),
                );
                out.functions.push(Function {
                    name: (format!("{owner}.call"), span),
                    owner: Some(owner.clone()),
                    public: true,
                    params: std::mem::take(params),
                    result: Some(result.clone()),
                    body: vec![Return(span, Some(expr.clone()))],
                    foreign: None,
                    hybrid_conditions: vec![],
                    test: None,
                    generics: vec![],
                    never: false,
                    lifetimes: vec![],
                    bounds: vec![],
                });
                locals.insert(name.0.clone());
                *stmt = Bind(
                    false,
                    name.clone(),
                    None,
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

fn capture(e: &mut Expr, locals: &HashSet<String>, captures: &mut Vec<Name>) {
    use Expr::*;
    let place = |n: &mut Name, captures: &mut Vec<Name>| {
        let root = n.0.split('.').next().unwrap();
        if locals.contains(root) {
            if !captures.iter().any(|v| v.0 == root) {
                captures.push((root.to_owned(), n.1));
            }
            n.0.insert_str(0, "self.");
        }
    };
    match e {
        Local(n) | Clone(n) | Move(n) | Borrow(n, _) => place(n, captures),
        Call(n, args) => {
            place(n, captures);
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
