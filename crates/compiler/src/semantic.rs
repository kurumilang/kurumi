use crate::{
    Ast, Diagnostic, Field, Kind, Layout, LayoutKind, NodeId, Span, Syntax, diagnostic::Reports,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    Unit,
    Struct(usize),
    Enum(usize),
    Tuple(usize),
    List(usize),
    // Interned sequence element layout and immutable extent.
    Array(usize, usize),
    Map(usize),
    Set(usize),
    Task(usize),
    Option(usize),
    Result(usize),
    Param(usize),
    Fn(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathFn {
    Abs,
    Min,
    Max,
    Sqrt,
    Pow,
    Floor,
    Ceil,
    Round,
    Sin,
    Cos,
    Tan,
    Log,
    Log10,
    Exp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathConst {
    Pi,
    E,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdFn {
    Sha256,
    HmacSha256,
    SecureEq,
    RegexMatch,
    TimeParse,
    TimeFormat,
    FileSize,
    FileModified,
    FileSymlink,
    TempFile,

    EnvArgs,
    EnvGet,
    EnvSet,
    EnvRemove,
    EnvCurrentDir,
    EnvHomeDir,
    EnvExit,
    PathJoin,
    PathFileName,
    PathParent,
    PathFileStem,
    PathExtension,
    PathIsAbsolute,
    PathNormalize,
    PathCanonicalize,
    FsReadText,
    FsWriteText,
    FsAppendText,
    FsExists,
    FsIsFile,
    FsIsDir,
    FsListDir,
    FsCreateDirAll,
    FsRemoveDir,
    FsCreateDir,
    FsRemoveFile,
    FsRename,
    FsCopy,
    TimeSleepMs,
    TimeNowUnix,
    TimeNowMs,
    TimeMonotonicMs,
    TimeMonotonicNs,
    TimeFormatUtc,
    RandNextInt,
    RandIntRange,
    RandFloat01,
    RandSeed,
    RandSeededIntRange,
    ProcessRun,
    ProcessOutput,
    ProcessOutputFull,
    ProcessOutputTimeout,
    CryptoBytesHex,
    CryptoIntRange,
    BridgeOpen,
    BridgeClose,
    BridgeCallInt,
    BridgeCallFloat,
    BridgeCallBool,
    BridgeCallStr,
    BridgeCallBytesHex,
    JsonIsValid,
    JsonEscape,
    JsonMinify,
    JsonGetStr,
    JsonGetInt,
    JsonGetBool,
    BytesEmpty,
    BytesFromList,
    BytesToList,
    BytesFromStr,
    BytesToUtf8,
    BytesLen,
    BytesAt,
    BytesGetOpt,
    BytesSlice,
    EncBase64Encode,
    EncBase64Decode,
    EncHexEncode,
    EncHexDecode,
    EncUrlEncode,
    EncUrlDecode,
    CryptoBytes,
    FsReadBytes,
    FsWriteBytes,
    BridgeCallBytes,
    AsyncSleep,
    AsyncYield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Print,
    Write,
    Flush,
    ReadLine,
    Input,
    StrConvert,
    IntConvert,
    FloatConvert,
    ToInt,
    ToFloat,
    Format,
    Expect,
    UnwrapOr,
    MathFn(MathFn),
    MathConst(MathConst),
    StdFn(StdFn),
    SomeConstructor,
    NoneConstructor,
    OkConstructor,
    ErrConstructor,
    Declaration(NodeId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormatPart {
    Literal(String),
    Placeholder,
}

pub(crate) fn unescape_string_literal(raw: &str) -> Result<String, &'static str> {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or("invalid string literal")?;
    let mut chars = inner.chars();
    let mut out = String::with_capacity(inner.len());
    while let Some(c) = chars.next() {
        out.push(if c == '\\' {
            match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('0') => '\0',
                Some(c @ ('\\' | '"')) => c,
                _ => return Err("invalid escape"),
            }
        } else {
            c
        });
    }
    Ok(out)
}

pub(crate) fn parse_format_template(raw: &str) -> Result<Vec<FormatPart>, &'static str> {
    let text = unescape_string_literal(raw)?;
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => match chars.peek().copied() {
                Some('{') => {
                    chars.next();
                    literal.push('{');
                }
                Some('}') => {
                    chars.next();
                    if !literal.is_empty() {
                        parts.push(FormatPart::Literal(std::mem::take(&mut literal)));
                    }
                    parts.push(FormatPart::Placeholder);
                }
                None => return Err("unmatched '{' in format template"),
                Some(_) => return Err("invalid format specifier"),
            },
            '}' => match chars.peek().copied() {
                Some('}') => {
                    chars.next();
                    literal.push('}');
                }
                _ => return Err("unmatched '}' in format template"),
            },
            _ => literal.push(c),
        }
    }
    if !literal.is_empty() {
        parts.push(FormatPart::Literal(literal));
    }
    Ok(parts)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoInstance {
    pub fn_id: NodeId,
    pub type_args: Vec<Type>,
    pub result_type: Type,
    pub body_types: Vec<Option<Type>>,
    pub call_targets: BTreeMap<NodeId, usize>,
    pub mono_method_calls: BTreeMap<NodeId, NodeId>,
    pub mono_projections: BTreeMap<NodeId, usize>,
    pub mono_enum_tags: BTreeMap<NodeId, usize>,
}

/// Tables are indexed by AST node ID within one source snapshot.
/// Function nodes store their result type. Failed inference leaves a type absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstValue {
    Int(i64),
    Float(u64),
    Bool(bool),
    Str(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Semantics {
    pub layouts: Vec<Layout>,
    pub projections: BTreeMap<NodeId, usize>,
    pub initializers: BTreeMap<NodeId, Vec<usize>>,
    pub enum_tags: BTreeMap<NodeId, usize>,
    pub enum_arities: BTreeMap<usize, Vec<usize>>,
    pub impl_methods: BTreeMap<(usize, String), NodeId>,
    pub method_has_self: BTreeMap<NodeId, bool>,
    pub method_calls: BTreeMap<NodeId, NodeId>,
    pub mono_instances: Vec<MonoInstance>,
    pub mono_calls: BTreeMap<NodeId, usize>,
    pub lambdas: Vec<(NodeId, Option<usize>)>,
    pub lambda_indices: BTreeMap<(NodeId, Option<usize>), usize>,
    pub capture_cells: BTreeMap<(NodeId, Option<usize>), Type>,
    pub lambda_captures: BTreeMap<NodeId, Vec<NodeId>>,
    pub const_values: BTreeMap<NodeId, ConstValue>,
    pub types: Vec<Option<Type>>,
    pub mutated_in_arm: Vec<bool>,
    pub resolutions: Vec<Option<Symbol>>,
}

// Grouping preserves these two special contexts, other operands reset them.
#[derive(Clone, Copy)]
enum Position {
    Ordinary,
    Negated,
    Arm,
}

struct Checker<'a> {
    text: &'a str,
    ast: &'a Ast,
    reports: &'a mut Reports,
    facts: Semantics,
    visible: Vec<BTreeMap<&'a str, Symbol>>,
    module: usize,
    applications: BTreeMap<(Type, Option<Type>), Type>,
    tuples: BTreeMap<Vec<Type>, Type>,
    fn_types: BTreeMap<(Vec<Type>, Type), Type>,
    lists: BTreeMap<Type, Type>,
    maps: BTreeMap<(Type, Type), Type>,
    sets: BTreeMap<Type, Type>,
    tasks: BTreeMap<Type, Type>,
    generic_structs: BTreeMap<(NodeId, Vec<Type>), Type>,
    generic_enums: BTreeMap<(NodeId, Vec<Type>), Type>,
    layout_decl: BTreeMap<usize, NodeId>,
    layout_args: BTreeMap<usize, Vec<Type>>,
    io_error: Option<Type>,
    parse_error: Option<Type>,
    result: Type,
    in_body: bool,
    in_async: bool,
    arm_depth: usize,
    loop_depth: usize,
    loop_breaks: Vec<bool>,
    diverges: Vec<bool>,
    locals: Vec<&'a str>,
    type_param_env: Vec<(&'a str, Type)>,
    constraints: BTreeMap<NodeId, Vec<(usize, NodeId)>>,
    generic_params: BTreeMap<NodeId, Type>,
    mono_cache: BTreeMap<(NodeId, Vec<Type>), usize>,
    mono_depth: usize,
    active_mono: Option<usize>,
    lambda_scopes: Vec<(std::collections::BTreeSet<NodeId>, Vec<NodeId>)>,
}

pub(crate) fn analyze(text: &str, ast: &Ast, reports: &mut Reports) -> Semantics {
    let mut c = Checker {
        text,
        ast,
        reports,
        facts: Semantics {
            layouts: Vec::new(),
            projections: BTreeMap::new(),
            initializers: BTreeMap::new(),
            enum_tags: BTreeMap::new(),
            enum_arities: BTreeMap::new(),
            impl_methods: BTreeMap::new(),
            method_has_self: BTreeMap::new(),
            method_calls: BTreeMap::new(),
            mono_instances: Vec::new(),
            mono_calls: BTreeMap::new(),
            lambdas: Vec::new(),
            lambda_indices: BTreeMap::new(),
            capture_cells: BTreeMap::new(),
            lambda_captures: BTreeMap::new(),
            const_values: BTreeMap::new(),
            types: vec![None; ast.nodes.len()],
            mutated_in_arm: vec![false; ast.nodes.len()],
            resolutions: vec![None; ast.nodes.len()],
        },
        visible: vec![
            BTreeMap::from([
                ("print", Symbol::Print),
                ("write", Symbol::Write),
                ("flush", Symbol::Flush),
                ("read_line", Symbol::ReadLine),
                ("input", Symbol::Input),
                ("str", Symbol::StrConvert),
                ("int", Symbol::IntConvert),
                ("float", Symbol::FloatConvert),
                ("to_int", Symbol::ToInt),
                ("to_float", Symbol::ToFloat),
                ("format", Symbol::Format),
                ("expect", Symbol::Expect),
                ("unwrap_or", Symbol::UnwrapOr),
            ]);
            ast.files.len().max(1)
        ],
        module: 0,
        applications: BTreeMap::new(),
        tuples: BTreeMap::new(),
        fn_types: BTreeMap::new(),
        lists: BTreeMap::new(),
        maps: BTreeMap::new(),
        sets: BTreeMap::new(),
        tasks: BTreeMap::new(),
        generic_structs: BTreeMap::new(),
        generic_enums: BTreeMap::new(),
        layout_decl: BTreeMap::new(),
        layout_args: BTreeMap::new(),
        io_error: None,
        parse_error: None,
        result: Type::Unit,
        in_body: false,
        in_async: false,
        arm_depth: 0,
        loop_depth: 0,
        loop_breaks: Vec::new(),
        diverges: vec![false; ast.nodes.len()],
        locals: Vec::new(),
        type_param_env: Vec::new(),
        constraints: BTreeMap::new(),
        generic_params: BTreeMap::new(),
        mono_cache: BTreeMap::new(),
        mono_depth: 0,
        active_mono: None,
        lambda_scopes: Vec::new(),
    };
    for &id in &ast.roots {
        c.module = ast.module(ast.nodes[id].span.start);
        let name = match ast.nodes[id].syntax {
            Syntax::Protocol { name, .. }
            | Syntax::TypeAlias { name, .. }
            | Syntax::Function { name, .. }
            | Syntax::Const { name, .. } => name,
            Syntax::Struct { name, .. } => {
                if c.facts.layouts.len() == crate::layout::MAX_LAYOUTS {
                    c.reports
                        .push(Diagnostic::limit(name, "canonical type limit exceeded"));
                    return c.facts;
                }
                c.facts.types[id] = Some(Type::Struct(c.facts.layouts.len()));
                c.facts.layouts.push(Layout {
                    kind: LayoutKind::Struct,
                    name,
                    builtin_name: None,
                    fields: Vec::new(),
                    width: [0; 2],
                    depth: 0,
                });
                name
            }
            Syntax::Enum { name, .. } => {
                if c.facts.layouts.len() == crate::layout::MAX_LAYOUTS {
                    c.reports
                        .push(Diagnostic::limit(name, "canonical type limit exceeded"));
                    return c.facts;
                }
                c.facts.types[id] = Some(Type::Enum(c.facts.layouts.len()));
                c.facts.layouts.push(Layout {
                    kind: LayoutKind::Enum,
                    name,
                    builtin_name: None,
                    fields: Vec::new(),
                    width: [0; 2],
                    depth: 0,
                });
                name
            }
            Syntax::Impl { .. } => continue,
            _ => unreachable!("checked declaration"),
        };
        if matches!(ast.nodes[id].syntax, Syntax::TypeAlias { .. })
            && matches!(
                c.slice(name),
                "Array" | "List" | "Map" | "Set" | "Task" | "Bytes" | "float" | "f64"
            )
        {
            c.error("K1100", name, "cannot alias a built-in type name");
        } else {
            c.declare(name, id, false);
        }
        if c.reports.stopped() {
            return c.facts;
        }
    }
    c.imports();
    let mut exported = Vec::new();
    // A specialization copies its template's fields. Resolve template dependencies
    // first, including imported declarations and applications inside tuples.
    let mut order = Vec::new();
    let mut state = vec![0; ast.nodes.len()];
    for &id in &ast.roots {
        if matches!(
            ast.nodes[id].syntax,
            Syntax::Struct { .. } | Syntax::Enum { .. } | Syntax::TypeAlias { .. }
        ) && !c.order_template(id, &mut state, &mut order, 0)
        {
            return c.facts;
        }
    }
    order.extend(ast.roots.iter().filter(|&&id| state[id] == 0));
    for id in order {
        c.module = ast.module(ast.nodes[id].span.start);
        if c.reports.stopped() {
            return c.facts;
        }
        let Syntax::Function {
            is_async,
            name,
            type_params,
            bounds,
            params,
            result,
            ..
        } = &ast.nodes[id].syntax
        else {
            if let Syntax::TypeAlias { name, target } = ast.nodes[id].syntax {
                let ty = c.annotation(target);
                c.facts.types[id] = Some(ty);
                if ast.public.contains(&name.start) {
                    exported.push((ty, ast.nodes[target].span));
                }
            } else if let Syntax::Protocol { requirements, .. } = &ast.nodes[id].syntax {
                c.check_protocol(requirements);
            } else if let Syntax::Struct {
                type_params,
                fields,
                ..
            } = &ast.nodes[id].syntax
            {
                let Some(Type::Struct(index)) = c.facts.types[id] else {
                    unreachable!()
                };
                c.layout_decl.insert(index, id);
                c.type_param_env = type_params
                    .iter()
                    .enumerate()
                    .map(|(i, sp)| (c.slice(*sp), Type::Param(i)))
                    .collect();
                let mut names = std::collections::BTreeSet::new();
                for &(label, t) in fields {
                    if !names.insert(c.slice(label)) {
                        c.error("K1102", label, "duplicate field");
                    }
                    let ty = c.annotation(t);
                    if type_params.is_empty() && ast.public.contains(&label.start) {
                        exported.push((ty, ast.nodes[t].span));
                    }
                    c.facts.layouts[index].fields.push(Field {
                        name: label,
                        builtin_name: None,
                        ty,
                        offset: [0; 2],
                    });
                }
                c.type_param_env.clear();
            } else if let Syntax::Enum {
                name,
                type_params,
                variants,
            } = &ast.nodes[id].syntax
            {
                let Some(Type::Enum(index)) = c.facts.types[id] else {
                    unreachable!()
                };
                c.layout_decl.insert(index, id);
                c.type_param_env = type_params
                    .iter()
                    .enumerate()
                    .map(|(i, sp)| (c.slice(*sp), Type::Param(i)))
                    .collect();
                let public = ast.public.contains(&name.start);
                let mut names = std::collections::BTreeSet::new();
                let mut arities = Vec::with_capacity(variants.len());
                for (vname, payloads) in variants {
                    if !names.insert(c.slice(*vname)) {
                        c.error("K1102", *vname, "duplicate enum variant");
                    }
                    arities.push(payloads.len());
                    let ty = match payloads.as_slice() {
                        [] => Type::Unit,
                        [single] => {
                            let t = c.annotation(*single);
                            if public && type_params.is_empty() {
                                exported.push((t, ast.nodes[*single].span));
                            }
                            t
                        }
                        many => {
                            let mut pts = Vec::with_capacity(many.len());
                            for &p in many {
                                let t = c.annotation(p);
                                if public && type_params.is_empty() {
                                    exported.push((t, ast.nodes[p].span));
                                }
                                pts.push(t);
                            }
                            c.tuple_type(pts, *vname)
                        }
                    };
                    c.facts.layouts[index].fields.push(Field {
                        name: *vname,
                        builtin_name: None,
                        ty,
                        offset: [0; 2],
                    });
                }
                c.facts.enum_arities.insert(index, arities);
                c.type_param_env.clear();
            } else if let Syntax::Impl { target, methods } = &ast.nodes[id].syntax {
                let tname = c.slice(*target);
                let resolved = c.visible[c.module].get(tname).copied();
                let target_info = match resolved {
                    Some(Symbol::Declaration(decl)) => match c.facts.types[decl] {
                        Some(ty @ (Type::Struct(idx) | Type::Enum(idx))) => {
                            if ast.module(ast.nodes[decl].span.start) != c.module {
                                c.error(
                                    "K1107",
                                    *target,
                                    "impl block must be in the same module as the type",
                                );
                            }
                            Some((ty, idx))
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let Some((target_ty, layout_idx)) = target_info else {
                    c.error("K1003", *target, "impl target must be a struct or enum");
                    continue;
                };
                for &mid in methods {
                    let Syntax::Function {
                        is_async,
                        type_params,
                        bounds,
                        name,
                        params,
                        result,
                        ..
                    } = &ast.nodes[mid].syntax
                    else {
                        continue;
                    };
                    let mname = c.slice(*name).to_string();
                    if c.facts
                        .impl_methods
                        .contains_key(&(layout_idx, mname.clone()))
                    {
                        c.error("K1002", *name, "duplicate method name on this type");
                    } else {
                        c.facts.impl_methods.insert((layout_idx, mname), mid);
                    }
                    c.prepare_generics(mid, type_params, bounds);
                    let raw_mty = result.map_or(Type::Unit, |t| c.annotation(t));
                    let mty = if *is_async {
                        c.task_type(raw_mty, *name)
                    } else {
                        raw_mty
                    };
                    c.facts.types[mid] = Some(mty);
                    let public = type_params.is_empty() && ast.public.contains(&name.start);
                    if public && let Some(t) = result {
                        exported.push((mty, ast.nodes[*t].span));
                    }
                    let mut has_self = false;
                    for (pi, &param) in params.iter().enumerate() {
                        let Syntax::Parameter { ty, .. } = ast.nodes[param].syntax else {
                            continue;
                        };
                        let pty = if matches!(ast.nodes[ty].syntax, Syntax::SelfType) {
                            if pi != 0 {
                                c.error(
                                    "K1005",
                                    ast.nodes[param].span,
                                    "'self' must be the first parameter",
                                );
                            }
                            has_self = true;
                            target_ty
                        } else {
                            let t = c.annotation(ty);
                            if public {
                                exported.push((t, ast.nodes[ty].span));
                            }
                            t
                        };
                        c.facts.types[param] = Some(pty);
                    }
                    c.type_param_env.clear();
                    c.facts.method_has_self.insert(mid, has_self);
                }
            } else if let Syntax::Const { ty, value, .. } = &ast.nodes[id].syntax {
                let declared = c.annotation(*ty);
                if !matches!(declared, Type::Int | Type::Float | Type::Bool | Type::Str) {
                    c.error(
                        "K1001",
                        ast.nodes[*ty].span,
                        "const type must be int, f64, bool, or str",
                    );
                } else {
                    c.facts.types[id] = Some(declared);
                    let actual = c.expr(*value, Some(declared), Position::Ordinary);
                    c.require(ast.nodes[*value].span, declared, actual);
                    if let Some(cv) = c.eval_const(*value) {
                        c.facts.const_values.insert(id, cv);
                    }
                }
            }
            continue;
        };
        c.prepare_generics(id, type_params, bounds);
        let raw_ty = result.map_or(Type::Unit, |t| c.annotation(t));
        let ty = if *is_async {
            c.task_type(raw_ty, *name)
        } else {
            raw_ty
        };
        c.facts.types[id] = Some(ty);
        let public = ast.public.contains(&name.start);
        if public
            && type_params.is_empty()
            && let Some(t) = result
        {
            exported.push((ty, ast.nodes[*t].span));
        }
        for &param in params {
            let Syntax::Parameter { ty, .. } = ast.nodes[param].syntax else {
                unreachable!("parameter list")
            };
            let t = c.annotation(ty);
            if public && type_params.is_empty() {
                exported.push((t, ast.nodes[ty].span));
            }
            c.facts.types[param] = Some(t);
        }
        c.type_param_env.clear();
        if c.slice(*name) == "main" && c.module != ast.module(0) {
            c.error("K1008", *name, "main is only allowed in the entry module");
        } else if c.slice(*name) == "main"
            && (!type_params.is_empty() || !params.is_empty() || raw_ty != Type::Unit)
        {
            c.error(
                "K1008",
                *name,
                "main must take no arguments and return unit",
            );
        }
    }
    if let Err(d) = crate::layout::resolve(&mut c.facts.layouts) {
        c.reports.push(d);
        return c.facts;
    }
    let mut memo = vec![None; c.facts.layouts.len()];
    for (ty, span) in exported {
        if c.reports.stopped() {
            return c.facts;
        }
        if !c.exportable(ty, &mut memo) {
            c.error("K1109", span, "public interface exposes a private type");
        }
    }
    let end = ast.files.get(1).map_or(text.len(), |f| f.base - 1);
    let entry = ast.module(0);
    if !matches!(c.visible[entry].get("main"),Some(Symbol::Declaration(id)) if ast.module(ast.nodes[*id].span.start)==entry && matches!(ast.nodes[*id].syntax,Syntax::Function{..}))
    {
        c.error(
            "K1008",
            Span { start: end, end },
            "missing entry point 'fn main()'",
        );
    }
    for &id in &ast.roots {
        c.module = ast.module(ast.nodes[id].span.start);
        if c.reports.stopped() {
            break;
        }
        let body_fns: Vec<NodeId> = match &ast.nodes[id].syntax {
            Syntax::Function { .. } => vec![id],
            Syntax::Impl { methods, .. } => methods.clone(),
            _ => continue,
        };
        for fid in body_fns {
            if c.reports.stopped() {
                break;
            }
            let Syntax::Function {
                is_async,
                name,
                type_params,
                params,
                body,
                ..
            } = &ast.nodes[fid].syntax
            else {
                continue;
            };
            if !type_params.is_empty() {
                continue;
            }
            for &param in params {
                if c.reports.stopped() {
                    return c.facts;
                }
                let Syntax::Parameter { name, .. } = ast.nodes[param].syntax else {
                    unreachable!("parameter list")
                };
                c.declare(name, param, true);
            }
            let Some(declared_result) = c.facts.types[fid] else {
                c.leave(0);
                continue;
            };
            let body_result = if *is_async {
                match declared_result {
                    Type::Task(ti) => c.facts.layouts[ti].fields[0].ty,
                    other => other,
                }
            } else {
                declared_result
            };
            c.in_body = true;
            c.in_async = *is_async;
            c.result = body_result;
            if !c.block(*body) && body_result != Type::Unit {
                c.error(
                    "K1009",
                    *name,
                    "function may finish without returning a value",
                );
            }
            c.in_async = false;
            c.leave(0);
        }
    }
    c.facts
}

impl<'a> Checker<'a> {
    fn order_template(
        &mut self,
        id: NodeId,
        state: &mut [u8],
        order: &mut Vec<NodeId>,
        depth: usize,
    ) -> bool {
        if state[id] == 2 {
            return true;
        }
        let node = &self.ast.nodes[id];
        if state[id] == 1 {
            let message = if matches!(node.syntax, Syntax::TypeAlias { .. }) {
                "cyclic type alias dependency"
            } else {
                "recursive generic specialization"
            };
            self.error("K1101", node.span, message);
            return false;
        }
        if depth >= 32 {
            self.reports.push(Diagnostic::limit(
                node.span,
                "generic nesting exceeds 32 levels",
            ));
            return false;
        }
        state[id] = 1;
        let module = self.ast.module(node.span.start);
        let params = match &node.syntax {
            Syntax::Struct { type_params, .. } | Syntax::Enum { type_params, .. } => {
                type_params.as_slice()
            }
            _ => &[],
        };
        let mut pending: Vec<NodeId> = match &node.syntax {
            Syntax::TypeAlias { target, .. } => vec![*target],
            Syntax::Struct { fields, .. } => fields.iter().map(|x| x.1).collect(),
            Syntax::Enum { variants, .. } => {
                variants.iter().flat_map(|x| x.1.iter().copied()).collect()
            }
            _ => unreachable!(),
        };
        while let Some(ty) = pending.pop() {
            match &self.ast.nodes[ty].syntax {
                Syntax::TupleType(items) => pending.extend(items),
                Syntax::Nullable(inner) => pending.push(*inner),
                Syntax::FnType { params, result } => {
                    pending.extend(params);
                    pending.extend(result);
                }
                Syntax::Type => {
                    let name = self.slice(self.ast.nodes[ty].span);
                    if !params.iter().any(|&span| self.slice(span) == name)
                        && let Some(&Symbol::Declaration(target)) = self.visible[module].get(name)
                        && matches!(self.ast.nodes[target].syntax, Syntax::TypeAlias { .. })
                        && !self.order_template(target, state, order, depth + 1)
                    {
                        return false;
                    }
                }
                Syntax::Application { name, args } => {
                    pending.extend(args);
                    if let Some(&Symbol::Declaration(target)) =
                        self.visible[module].get(self.slice(*name))
                        && matches!(&self.ast.nodes[target].syntax, Syntax::Struct { type_params, .. } | Syntax::Enum { type_params, .. } if !type_params.is_empty())
                        && !self.order_template(target, state, order, depth + 1)
                    {
                        return false;
                    }
                }
                _ => {}
            }
        }
        state[id] = 2;
        order.push(id);
        true
    }

    fn imports(&mut self) {
        let mut bound = BTreeMap::new();
        for &id in &self.ast.imports {
            if self.reports.stopped() {
                break;
            }
            let node = &self.ast.nodes[id];
            let Syntax::Import { path, item, alias } = &node.syntax else {
                unreachable!()
            };
            let module = self.ast.module(node.span.start);
            if matches!(
                path.as_str(),
                "std/math.krm"
                    | "std/env.krm"
                    | "std/path.krm"
                    | "std/fs.krm"
                    | "std/time.krm"
                    | "std/rand.krm"
                    | "std/process.krm"
                    | "std/crypto.krm"
                    | "std/regex.krm"
                    | "std/crypto/random.krm"
                    | "std/bridge.krm"
                    | "std/json.krm"
                    | "std/bytes.krm"
                    | "std/encoding.krm"
                    | "std/task.krm"
            ) {
                let sym = match (path.as_str(), self.slice(*item)) {
                    ("std/crypto.krm", "sha256") => Some(Symbol::StdFn(StdFn::Sha256)),
                    ("std/crypto.krm", "hmac_sha256") => Some(Symbol::StdFn(StdFn::HmacSha256)),
                    ("std/crypto.krm", "secure_eq") => Some(Symbol::StdFn(StdFn::SecureEq)),
                    ("std/regex.krm", "is_match") => Some(Symbol::StdFn(StdFn::RegexMatch)),
                    ("std/time.krm", "parse_rfc3339") => Some(Symbol::StdFn(StdFn::TimeParse)),
                    ("std/time.krm", "format_rfc3339") => Some(Symbol::StdFn(StdFn::TimeFormat)),
                    ("std/fs.krm", "size") => Some(Symbol::StdFn(StdFn::FileSize)),
                    ("std/fs.krm", "modified_unix") => Some(Symbol::StdFn(StdFn::FileModified)),
                    ("std/fs.krm", "is_symlink") => Some(Symbol::StdFn(StdFn::FileSymlink)),
                    ("std/fs.krm", "temp_file") => Some(Symbol::StdFn(StdFn::TempFile)),
                    ("std/math.krm", "abs") => Some(Symbol::MathFn(MathFn::Abs)),
                    ("std/math.krm", "min") => Some(Symbol::MathFn(MathFn::Min)),
                    ("std/math.krm", "max") => Some(Symbol::MathFn(MathFn::Max)),
                    ("std/math.krm", "sqrt") => Some(Symbol::MathFn(MathFn::Sqrt)),
                    ("std/math.krm", "pow") => Some(Symbol::MathFn(MathFn::Pow)),
                    ("std/math.krm", "floor") => Some(Symbol::MathFn(MathFn::Floor)),
                    ("std/math.krm", "ceil") => Some(Symbol::MathFn(MathFn::Ceil)),
                    ("std/math.krm", "round") => Some(Symbol::MathFn(MathFn::Round)),
                    ("std/math.krm", "sin") => Some(Symbol::MathFn(MathFn::Sin)),
                    ("std/math.krm", "cos") => Some(Symbol::MathFn(MathFn::Cos)),
                    ("std/math.krm", "tan") => Some(Symbol::MathFn(MathFn::Tan)),
                    ("std/math.krm", "log") => Some(Symbol::MathFn(MathFn::Log)),
                    ("std/math.krm", "log10") => Some(Symbol::MathFn(MathFn::Log10)),
                    ("std/math.krm", "exp") => Some(Symbol::MathFn(MathFn::Exp)),
                    ("std/math.krm", "PI") => Some(Symbol::MathConst(MathConst::Pi)),
                    ("std/math.krm", "E") => Some(Symbol::MathConst(MathConst::E)),
                    ("std/env.krm", "args") => Some(Symbol::StdFn(StdFn::EnvArgs)),
                    ("std/env.krm", "get") => Some(Symbol::StdFn(StdFn::EnvGet)),
                    ("std/env.krm", "set") => Some(Symbol::StdFn(StdFn::EnvSet)),
                    ("std/env.krm", "remove") => Some(Symbol::StdFn(StdFn::EnvRemove)),
                    ("std/env.krm", "current_dir") => Some(Symbol::StdFn(StdFn::EnvCurrentDir)),
                    ("std/env.krm", "home_dir") => Some(Symbol::StdFn(StdFn::EnvHomeDir)),
                    ("std/env.krm", "exit") => Some(Symbol::StdFn(StdFn::EnvExit)),
                    ("std/path.krm", "join") => Some(Symbol::StdFn(StdFn::PathJoin)),
                    ("std/path.krm", "file_name") => Some(Symbol::StdFn(StdFn::PathFileName)),
                    ("std/path.krm", "parent") => Some(Symbol::StdFn(StdFn::PathParent)),
                    ("std/path.krm", "extension") => Some(Symbol::StdFn(StdFn::PathExtension)),
                    ("std/path.krm", "file_stem") => Some(Symbol::StdFn(StdFn::PathFileStem)),
                    ("std/path.krm", "is_absolute") => Some(Symbol::StdFn(StdFn::PathIsAbsolute)),
                    ("std/path.krm", "normalize") => Some(Symbol::StdFn(StdFn::PathNormalize)),
                    ("std/path.krm", "canonicalize") => {
                        Some(Symbol::StdFn(StdFn::PathCanonicalize))
                    }
                    ("std/fs.krm", "read_text") => Some(Symbol::StdFn(StdFn::FsReadText)),
                    ("std/fs.krm", "write_text") => Some(Symbol::StdFn(StdFn::FsWriteText)),
                    ("std/fs.krm", "append_text") => Some(Symbol::StdFn(StdFn::FsAppendText)),
                    ("std/fs.krm", "exists") => Some(Symbol::StdFn(StdFn::FsExists)),
                    ("std/fs.krm", "is_file") => Some(Symbol::StdFn(StdFn::FsIsFile)),
                    ("std/fs.krm", "is_dir") => Some(Symbol::StdFn(StdFn::FsIsDir)),
                    ("std/fs.krm", "list_dir") => Some(Symbol::StdFn(StdFn::FsListDir)),
                    ("std/fs.krm", "create_dir") => Some(Symbol::StdFn(StdFn::FsCreateDir)),
                    ("std/fs.krm", "remove_dir") => Some(Symbol::StdFn(StdFn::FsRemoveDir)),
                    ("std/fs.krm", "create_dir_all") => Some(Symbol::StdFn(StdFn::FsCreateDirAll)),
                    ("std/fs.krm", "remove_file") => Some(Symbol::StdFn(StdFn::FsRemoveFile)),
                    ("std/fs.krm", "rename") => Some(Symbol::StdFn(StdFn::FsRename)),
                    ("std/fs.krm", "copy") => Some(Symbol::StdFn(StdFn::FsCopy)),
                    ("std/time.krm", "sleep_ms") => Some(Symbol::StdFn(StdFn::TimeSleepMs)),
                    ("std/time.krm", "now_unix") => Some(Symbol::StdFn(StdFn::TimeNowUnix)),
                    ("std/time.krm", "now_ms") => Some(Symbol::StdFn(StdFn::TimeNowMs)),
                    ("std/time.krm", "monotonic_ms") => Some(Symbol::StdFn(StdFn::TimeMonotonicMs)),
                    ("std/time.krm", "monotonic_ns") => Some(Symbol::StdFn(StdFn::TimeMonotonicNs)),
                    ("std/time.krm", "format_utc") => Some(Symbol::StdFn(StdFn::TimeFormatUtc)),
                    ("std/rand.krm", "next_int") => Some(Symbol::StdFn(StdFn::RandNextInt)),
                    ("std/rand.krm", "int_range") => Some(Symbol::StdFn(StdFn::RandIntRange)),
                    ("std/rand.krm", "float01") => Some(Symbol::StdFn(StdFn::RandFloat01)),
                    ("std/rand.krm", "seed") => Some(Symbol::StdFn(StdFn::RandSeed)),
                    ("std/rand.krm", "seeded_int_range") => {
                        Some(Symbol::StdFn(StdFn::RandSeededIntRange))
                    }
                    ("std/process.krm", "run") => Some(Symbol::StdFn(StdFn::ProcessRun)),
                    ("std/process.krm", "output") => Some(Symbol::StdFn(StdFn::ProcessOutput)),
                    ("std/process.krm", "output_timeout") => {
                        Some(Symbol::StdFn(StdFn::ProcessOutputTimeout))
                    }
                    ("std/process.krm", "output_full") => {
                        Some(Symbol::StdFn(StdFn::ProcessOutputFull))
                    }
                    ("std/crypto/random.krm", "bytes_hex") => {
                        Some(Symbol::StdFn(StdFn::CryptoBytesHex))
                    }
                    ("std/crypto/random.krm", "int_range") => {
                        Some(Symbol::StdFn(StdFn::CryptoIntRange))
                    }
                    ("std/bridge.krm", "open") => Some(Symbol::StdFn(StdFn::BridgeOpen)),
                    ("std/bridge.krm", "close") => Some(Symbol::StdFn(StdFn::BridgeClose)),
                    ("std/bridge.krm", "call_int") => Some(Symbol::StdFn(StdFn::BridgeCallInt)),
                    ("std/bridge.krm", "call_float") => Some(Symbol::StdFn(StdFn::BridgeCallFloat)),
                    ("std/bridge.krm", "call_bool") => Some(Symbol::StdFn(StdFn::BridgeCallBool)),
                    ("std/bridge.krm", "call_str") => Some(Symbol::StdFn(StdFn::BridgeCallStr)),
                    ("std/bridge.krm", "call_bytes_hex") => {
                        Some(Symbol::StdFn(StdFn::BridgeCallBytesHex))
                    }
                    ("std/json.krm", "is_valid") => Some(Symbol::StdFn(StdFn::JsonIsValid)),
                    ("std/json.krm", "escape") => Some(Symbol::StdFn(StdFn::JsonEscape)),
                    ("std/json.krm", "minify") => Some(Symbol::StdFn(StdFn::JsonMinify)),
                    ("std/json.krm", "get_str") => Some(Symbol::StdFn(StdFn::JsonGetStr)),
                    ("std/json.krm", "get_int") => Some(Symbol::StdFn(StdFn::JsonGetInt)),
                    ("std/json.krm", "get_bool") => Some(Symbol::StdFn(StdFn::JsonGetBool)),
                    ("std/bytes.krm", "empty") => Some(Symbol::StdFn(StdFn::BytesEmpty)),
                    ("std/bytes.krm", "from_list") => Some(Symbol::StdFn(StdFn::BytesFromList)),
                    ("std/bytes.krm", "to_list") => Some(Symbol::StdFn(StdFn::BytesToList)),
                    ("std/bytes.krm", "from_str") => Some(Symbol::StdFn(StdFn::BytesFromStr)),
                    ("std/bytes.krm", "to_utf8") => Some(Symbol::StdFn(StdFn::BytesToUtf8)),
                    ("std/encoding.krm", "base64_encode") => {
                        Some(Symbol::StdFn(StdFn::EncBase64Encode))
                    }
                    ("std/encoding.krm", "base64_decode") => {
                        Some(Symbol::StdFn(StdFn::EncBase64Decode))
                    }
                    ("std/encoding.krm", "hex_encode") => Some(Symbol::StdFn(StdFn::EncHexEncode)),
                    ("std/encoding.krm", "hex_decode") => Some(Symbol::StdFn(StdFn::EncHexDecode)),
                    ("std/encoding.krm", "url_encode") => Some(Symbol::StdFn(StdFn::EncUrlEncode)),
                    ("std/encoding.krm", "url_decode") => Some(Symbol::StdFn(StdFn::EncUrlDecode)),
                    ("std/crypto/random.krm", "bytes") => Some(Symbol::StdFn(StdFn::CryptoBytes)),
                    ("std/fs.krm", "read_bytes") => Some(Symbol::StdFn(StdFn::FsReadBytes)),
                    ("std/fs.krm", "write_bytes") => Some(Symbol::StdFn(StdFn::FsWriteBytes)),
                    ("std/bridge.krm", "call_bytes") => Some(Symbol::StdFn(StdFn::BridgeCallBytes)),
                    ("std/task.krm", "sleep") => Some(Symbol::StdFn(StdFn::AsyncSleep)),
                    ("std/task.krm", "yield_now") => Some(Symbol::StdFn(StdFn::AsyncYield)),
                    _ => None,
                };
                let Some(sym) = sym else {
                    self.error("K1107", *item, "module does not declare this item");
                    continue;
                };
                let binding = alias.unwrap_or(*item);
                let key = self.slice(binding);
                if matches!(
                    key,
                    "Option" | "Result" | "Some" | "None" | "Ok" | "Err" | "IoError" | "ParseError"
                ) {
                    self.error("K1100", binding, "cannot shadow a reserved prelude name");
                } else if self.visible[module].contains_key(key) {
                    self.error("K1107", binding, "import name is already in scope");
                } else {
                    self.visible[module].insert(key, sym);
                    self.facts.resolutions[id] = Some(sym);
                }
                continue;
            }
            let Some(file) = self.ast.files.iter().find(|f| f.path == *path) else {
                self.error("K1107", node.span, "imported module not found");
                continue;
            };
            let Some(&Symbol::Declaration(target)) = self.visible[file.id].get(self.slice(*item))
            else {
                self.error("K1107", *item, "module does not declare this item");
                continue;
            };
            let decl = &self.ast.nodes[target];
            if self.ast.module(decl.span.start) != file.id {
                self.error("K1107", *item, "imports cannot be re-exported");
                continue;
            }
            let name = match decl.syntax {
                Syntax::Protocol { name, .. }
                | Syntax::TypeAlias { name, .. }
                | Syntax::Struct { name, .. }
                | Syntax::Enum { name, .. }
                | Syntax::Const { name, .. }
                | Syntax::Function { name, .. } => name,
                _ => unreachable!("only top-level declarations"),
            };
            if !self.ast.public.contains(&name.start) {
                let mut d = Diagnostic::error("K1109", *item, "imported item is private");
                d.related = Some((name, "declared here"));
                self.reports.push(d);
                continue;
            }
            let binding = alias.unwrap_or(*item);
            let key = self.slice(binding);
            if let Some(&previous) = bound.get(&(module, target)) {
                let mut d = Diagnostic::error("K1107", node.span, "duplicate import");
                d.related = Some((previous, "first imported"));
                self.reports.push(d);
            } else if matches!(
                key,
                "Option" | "Result" | "Some" | "None" | "Ok" | "Err" | "IoError" | "ParseError"
            ) {
                self.error("K1100", binding, "cannot shadow a reserved prelude name");
            } else if self.visible[module].contains_key(key) {
                self.error("K1107", binding, "import name is already in scope");
            } else {
                bound.insert((module, target), node.span);
                self.visible[module].insert(key, Symbol::Declaration(target));
                self.facts.resolutions[id] = Some(Symbol::Declaration(target));
            }
        }
    }

    // Resolved layouts may cycle through heap-allocated List/Map/Set/Fn indirections;
    // mark `memo[i] = Some(true)` before recursing to break coinductive cycles safely.
    fn exportable(&self, ty: Type, memo: &mut [Option<bool>]) -> bool {
        match ty {
            Type::List(i) | Type::Array(i, _) | Type::Set(i) | Type::Task(i) => {
                if let Some(ok) = memo[i] {
                    return ok;
                }
                memo[i] = Some(true);
                let ok = self.exportable(self.facts.layouts[i].fields[0].ty, memo);
                memo[i] = Some(ok);
                return ok;
            }
            Type::Map(i) => {
                if let Some(ok) = memo[i] {
                    return ok;
                }
                memo[i] = Some(true);
                let ok = self.exportable(self.facts.layouts[i].fields[0].ty, memo)
                    && self.exportable(self.facts.layouts[i].fields[1].ty, memo);
                memo[i] = Some(ok);
                return ok;
            }
            _ => {}
        }
        let Some((i, kind)) = ty.aggregate() else {
            return true;
        };
        if let Some(ok) = memo[i] {
            return ok;
        }
        let layout = &self.facts.layouts[i];
        if layout.builtin_name.is_some() {
            memo[i] = Some(true);
            return true;
        }
        memo[i] = Some(true);
        let nominal = kind == LayoutKind::Struct;
        let ok = (!nominal || self.ast.public.contains(&layout.name.start))
            && layout
                .fields
                .iter()
                .filter(|f| !nominal || self.ast.public.contains(&f.name.start))
                .all(|f| self.exportable(f.ty, memo));
        memo[i] = Some(ok);
        ok
    }

    fn slice(&self, span: Span) -> &'a str {
        &self.text[span.start..span.end]
    }

    fn io_error_type(&mut self, span: Span) -> Type {
        if let Some(ty) = self.io_error {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        layouts.push(Layout {
            kind: LayoutKind::Struct,
            name: Span::default(),
            builtin_name: Some("IoError"),
            fields: vec![
                Field {
                    name: Span::default(),
                    builtin_name: Some("code"),
                    ty: Type::Int,
                    offset: [0, 0],
                },
                Field {
                    name: Span::default(),
                    builtin_name: Some("message"),
                    ty: Type::Str,
                    offset: [1, 0],
                },
            ],
            width: [1, 1],
            depth: 1,
        });
        let ty = Type::Struct(i);
        self.io_error = Some(ty);
        ty
    }

    fn parse_error_type(&mut self, span: Span) -> Type {
        if let Some(ty) = self.parse_error {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        layouts.push(Layout {
            kind: LayoutKind::Struct,
            name: Span::default(),
            builtin_name: Some("ParseError"),
            fields: vec![
                Field {
                    name: Span::default(),
                    builtin_name: Some("code"),
                    ty: Type::Int,
                    offset: [0, 0],
                },
                Field {
                    name: Span::default(),
                    builtin_name: Some("position"),
                    ty: Type::Int,
                    offset: [1, 0],
                },
                Field {
                    name: Span::default(),
                    builtin_name: Some("message"),
                    ty: Type::Str,
                    offset: [2, 0],
                },
            ],
            width: [2, 1],
            depth: 1,
        });
        let ty = Type::Struct(i);
        self.parse_error = Some(ty);
        ty
    }

    // One argument identifies Option, two ordered arguments identify Result.
    fn application(&mut self, first: Type, error: Option<Type>, span: Span) -> Type {
        let key = (first, error);
        if let Some(&ty) = self.applications.get(&key) {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        let (kind, ty) = if error.is_some() {
            (LayoutKind::Result, Type::Result(i))
        } else {
            (LayoutKind::Option, Type::Option(i))
        };
        let fields = std::iter::once(first)
            .chain(error)
            .map(|ty| Field {
                name: span,
                builtin_name: None,
                ty,
                offset: [1, 0],
            })
            .collect();
        layouts.push(Layout {
            kind,
            name: span,
            builtin_name: None,
            fields,
            width: [0; 2],
            depth: 0,
        });
        if self.in_body
            && let Err(d) = crate::layout::finish(layouts, i)
        {
            self.reports.push(d);
        }
        self.applications.insert(key, ty);
        ty
    }

    fn tuple_type(&mut self, elems: Vec<Type>, span: Span) -> Type {
        if elems.is_empty() {
            return Type::Unit;
        }
        if let Some(&ty) = self.tuples.get(&elems) {
            return ty;
        }
        if elems.len() > 64 {
            self.reports
                .push(Diagnostic::limit(span, "tuple exceeds 64 elements"));
            return Type::Unit;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        let fields = elems
            .iter()
            .map(|&ty| Field {
                name: span,
                builtin_name: None,
                ty,
                offset: [0; 2],
            })
            .collect();
        layouts.push(Layout {
            kind: LayoutKind::Tuple,
            name: span,
            builtin_name: None,
            fields,
            width: [0; 2],
            depth: 0,
        });
        if self.in_body
            && let Err(d) = crate::layout::finish(layouts, i)
        {
            self.reports.push(d);
        }
        let ty = Type::Tuple(i);
        self.tuples.insert(elems, ty);
        ty
    }

    fn fn_type(&mut self, params: Vec<Type>, result: Type, span: Span) -> Type {
        let key = (params.clone(), result);
        if let Some(&ty) = self.fn_types.get(&key) {
            return ty;
        }
        if params.len() > 64 {
            self.reports.push(Diagnostic::limit(
                span,
                "function type exceeds 64 parameters",
            ));
            return Type::Unit;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        let mut fields = Vec::with_capacity(params.len() + 1);
        fields.push(Field {
            name: span,
            builtin_name: None,
            ty: result,
            offset: [0; 2],
        });
        for &pt in &params {
            fields.push(Field {
                name: span,
                builtin_name: None,
                ty: pt,
                offset: [0; 2],
            });
        }
        layouts.push(Layout {
            kind: LayoutKind::Fn,
            name: span,
            builtin_name: None,
            fields,
            width: [1, 1],
            depth: 1,
        });
        let ty = Type::Fn(i);
        self.fn_types.insert(key, ty);
        ty
    }

    fn array_type(&mut self, elem: Type, len: usize, span: Span) -> Type {
        match self.list_type(elem, span) {
            Type::List(i) => Type::Array(i, len),
            _ => Type::Unit,
        }
    }

    fn list_type(&mut self, elem: Type, span: Span) -> Type {
        if let Some(&ty) = self.lists.get(&elem) {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        layouts.push(Layout {
            kind: LayoutKind::List,
            name: span,
            builtin_name: None,
            fields: vec![Field {
                name: span,
                builtin_name: None,
                ty: elem,
                offset: [0, 0],
            }],
            width: [0, 1],
            depth: 1,
        });
        let ty = Type::List(i);
        self.lists.insert(elem, ty);
        ty
    }

    fn task_type(&mut self, inner: Type, span: Span) -> Type {
        if let Some(&ty) = self.tasks.get(&inner) {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        layouts.push(Layout {
            kind: LayoutKind::Task,
            name: span,
            builtin_name: None,
            fields: vec![Field {
                name: span,
                builtin_name: None,
                ty: inner,
                offset: [0, 0],
            }],
            width: [0, 1],
            depth: 1,
        });
        let ty = Type::Task(i);
        self.tasks.insert(inner, ty);
        ty
    }

    fn map_type(&mut self, key: Type, val: Type, span: Span) -> Type {
        if !matches!(key, Type::Int | Type::Str | Type::Bool | Type::Param(_)) {
            self.error("K1001", span, "Map key type must be int, str, or bool");
        }
        if let Some(&ty) = self.maps.get(&(key, val)) {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        layouts.push(Layout {
            kind: LayoutKind::Map,
            name: span,
            builtin_name: None,
            fields: vec![
                Field {
                    name: span,
                    builtin_name: None,
                    ty: key,
                    offset: [0, 0],
                },
                Field {
                    name: span,
                    builtin_name: None,
                    ty: val,
                    offset: [0, 0],
                },
            ],
            width: [0, 1],
            depth: 1,
        });
        let ty = Type::Map(i);
        self.maps.insert((key, val), ty);
        ty
    }

    fn set_type(&mut self, elem: Type, span: Span) -> Type {
        if !matches!(elem, Type::Int | Type::Str | Type::Bool | Type::Param(_)) {
            self.error("K1001", span, "Set element type must be int, str, or bool");
        }
        if let Some(&ty) = self.sets.get(&elem) {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        layouts.push(Layout {
            kind: LayoutKind::Set,
            name: span,
            builtin_name: None,
            fields: vec![Field {
                name: span,
                builtin_name: None,
                ty: elem,
                offset: [0, 0],
            }],
            width: [0, 1],
            depth: 1,
        });
        let ty = Type::Set(i);
        self.sets.insert(elem, ty);
        ty
    }

    fn instantiate_struct(&mut self, decl: NodeId, concrete: Vec<Type>, span: Span) -> Type {
        if let Some(&ty) = self.generic_structs.get(&(decl, concrete.clone())) {
            return ty;
        }
        let Some(Type::Struct(tmpl_idx)) = self.facts.types[decl] else {
            return Type::Unit;
        };
        if self.facts.layouts.len() == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        let tmpl_name = self.facts.layouts[tmpl_idx].name;
        let tmpl_fields: Vec<(Span, Type)> = self.facts.layouts[tmpl_idx]
            .fields
            .iter()
            .map(|f| (f.name, f.ty))
            .collect();
        let mut fields = Vec::with_capacity(tmpl_fields.len());
        for (fname, fty) in tmpl_fields {
            let sty = self.subst_type(fty, &concrete, span);
            fields.push(Field {
                name: fname,
                builtin_name: None,
                ty: sty,
                offset: [0; 2],
            });
        }
        let idx = self.facts.layouts.len();
        self.facts.layouts.push(Layout {
            kind: LayoutKind::Struct,
            name: tmpl_name,
            builtin_name: None,
            fields,
            width: [0; 2],
            depth: 0,
        });
        if self.in_body
            && let Err(d) = crate::layout::finish(&mut self.facts.layouts, idx)
        {
            self.reports.push(d);
        }
        let ty = Type::Struct(idx);
        self.layout_decl.insert(idx, decl);
        self.layout_args.insert(idx, concrete.clone());
        self.generic_structs.insert((decl, concrete), ty);
        ty
    }

    fn instantiate_enum(&mut self, decl: NodeId, concrete: Vec<Type>, span: Span) -> Type {
        if let Some(&ty) = self.generic_enums.get(&(decl, concrete.clone())) {
            return ty;
        }
        let Some(Type::Enum(tmpl_idx)) = self.facts.types[decl] else {
            return Type::Unit;
        };
        if self.facts.layouts.len() == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        let tmpl_name = self.facts.layouts[tmpl_idx].name;
        let tmpl_fields: Vec<(Span, Type)> = self.facts.layouts[tmpl_idx]
            .fields
            .iter()
            .map(|f| (f.name, f.ty))
            .collect();
        let arities = self
            .facts
            .enum_arities
            .get(&tmpl_idx)
            .cloned()
            .unwrap_or_default();
        let mut fields = Vec::with_capacity(tmpl_fields.len());
        for (vname, vty) in tmpl_fields {
            let sty = self.subst_type(vty, &concrete, span);
            fields.push(Field {
                name: vname,
                builtin_name: None,
                ty: sty,
                offset: [0; 2],
            });
        }
        let idx = self.facts.layouts.len();
        self.facts.layouts.push(Layout {
            kind: LayoutKind::Enum,
            name: tmpl_name,
            builtin_name: None,
            fields,
            width: [0; 2],
            depth: 0,
        });
        if self.in_body
            && let Err(d) = crate::layout::finish(&mut self.facts.layouts, idx)
        {
            self.reports.push(d);
        }
        self.facts.enum_arities.insert(idx, arities);
        let ty = Type::Enum(idx);
        self.layout_decl.insert(idx, decl);
        self.layout_args.insert(idx, concrete.clone());
        self.generic_enums.insert((decl, concrete), ty);
        ty
    }

    fn annotation(&mut self, id: NodeId) -> Type {
        let node = &self.ast.nodes[id];
        let ty = match &node.syntax {
            Syntax::TupleType(elems) => {
                let types = elems.iter().map(|&e| self.annotation(e)).collect();
                self.tuple_type(types, node.span)
            }
            Syntax::FnType { params, result } => {
                let param_tys = params.iter().map(|&p| self.annotation(p)).collect();
                let ret_ty = result.map_or(Type::Unit, |r| self.annotation(r));
                self.fn_type(param_tys, ret_ty, node.span)
            }
            Syntax::Nullable(inner) => {
                let ty = self.annotation(*inner);
                self.application(ty, None, node.span)
            }
            Syntax::Application { name, args }
                if self.slice(*name) == "Option" && args.len() == 1 =>
            {
                let ty = self.annotation(args[0]);
                self.application(ty, None, node.span)
            }
            Syntax::Application { name, args }
                if self.slice(*name) == "Result" && args.len() == 2 =>
            {
                let ok = self.annotation(args[0]);
                let err = self.annotation(args[1]);
                self.application(ok, Some(err), node.span)
            }
            Syntax::Application { name, args } if self.slice(*name) == "Array" => {
                if args.len() != 2 || !matches!(self.ast.nodes[args[1]].syntax, Syntax::Integer) {
                    self.error(
                        "K1103",
                        node.span,
                        "expected Array<T, N> with a nonnegative decimal length",
                    );
                    return Type::Unit;
                }
                let span = self.ast.nodes[args[1]].span;
                let Ok(n) = self.slice(span).replace('_', "").parse::<u32>() else {
                    self.error(
                        "K1103",
                        span,
                        "array length must fit an unsigned 32-bit integer",
                    );
                    return Type::Unit;
                };
                let elem = self.annotation(args[0]);
                self.array_type(elem, n as usize, node.span)
            }
            Syntax::Application { name, args }
                if self.slice(*name) == "List" && args.len() == 1 =>
            {
                let elem = self.annotation(args[0]);
                self.list_type(elem, node.span)
            }
            Syntax::Application { name, args } if self.slice(*name) == "Map" && args.len() == 2 => {
                let key = self.annotation(args[0]);
                let val = self.annotation(args[1]);
                self.map_type(key, val, node.span)
            }
            Syntax::Application { name, args } if self.slice(*name) == "Set" && args.len() == 1 => {
                let elem = self.annotation(args[0]);
                self.set_type(elem, node.span)
            }
            Syntax::Application { name, args }
                if self.slice(*name) == "Task" && args.len() == 1 =>
            {
                let inner = self.annotation(args[0]);
                self.task_type(inner, node.span)
            }
            Syntax::Application { name, args } => {
                let tname = self.slice(*name);
                if let Some(&Symbol::Declaration(decl)) = self.visible[self.module].get(tname) {
                    match &self.ast.nodes[decl].syntax {
                        Syntax::Struct { type_params, .. } if !type_params.is_empty() => {
                            if args.len() != type_params.len() {
                                self.reports.push(Diagnostic::error(
                                    "K1103",
                                    node.span,
                                    format!(
                                        "expected {} type arguments, found {}",
                                        type_params.len(),
                                        args.len()
                                    ),
                                ));
                                return Type::Unit;
                            }
                            let concrete: Vec<Type> =
                                args.iter().map(|&a| self.annotation(a)).collect();
                            self.instantiate_struct(decl, concrete, node.span)
                        }
                        Syntax::Enum { type_params, .. } if !type_params.is_empty() => {
                            if args.len() != type_params.len() {
                                self.reports.push(Diagnostic::error(
                                    "K1103",
                                    node.span,
                                    format!(
                                        "expected {} type arguments, found {}",
                                        type_params.len(),
                                        args.len()
                                    ),
                                ));
                                return Type::Unit;
                            }
                            let concrete: Vec<Type> =
                                args.iter().map(|&a| self.annotation(a)).collect();
                            self.instantiate_enum(decl, concrete, node.span)
                        }
                        _ => {
                            self.error(
                                "K1103",
                                node.span,
                                "expected Option<T>, Result<T, E>, List<T>, Map<K, V>, Set<T>, or generic type",
                            );
                            for &arg in args {
                                if self.reports.stopped() {
                                    break;
                                }
                                self.annotation(arg);
                            }
                            Type::Unit
                        }
                    }
                } else {
                    self.error(
                        "K1103",
                        node.span,
                        "expected Option<T>, Result<T, E>, List<T>, Map<K, V>, Set<T>, or generic type",
                    );
                    for &arg in args {
                        if self.reports.stopped() {
                            break;
                        }
                        self.annotation(arg);
                    }
                    Type::Unit
                }
            }
            _ => match self.slice(node.span) {
                "Result" => {
                    self.error("K1103", node.span, "Result requires two type arguments");
                    Type::Unit
                }
                "Option" => {
                    self.error("K1103", node.span, "Option requires one type argument");
                    Type::Unit
                }
                "List" => {
                    self.error("K1103", node.span, "List requires one type argument");
                    Type::Unit
                }
                "Map" => {
                    self.error("K1103", node.span, "Map requires two type arguments");
                    Type::Unit
                }
                "Set" => {
                    self.error("K1103", node.span, "Set requires one type argument");
                    Type::Unit
                }
                "Task" => {
                    self.error("K1103", node.span, "Task requires one type argument");
                    Type::Unit
                }
                "int" | "i64" => Type::Int,
                "f64" | "float" => Type::Float,
                "str" => Type::Str,
                "Bytes" => Type::Bytes,
                "bool" => Type::Bool,
                "unit" => Type::Unit,
                "IoError" => self.io_error_type(node.span),
                "ParseError" => self.parse_error_type(node.span),
                name => {
                    if let Some(&(_, pty)) = self.type_param_env.iter().find(|&&(n, _)| n == name) {
                        pty
                    } else if let Some(&Symbol::Declaration(target)) =
                        self.visible[self.module].get(name)
                        && matches!(self.ast.nodes[target].syntax, Syntax::TypeAlias { .. })
                    {
                        self.facts.resolutions[id] = Some(Symbol::Declaration(target));
                        self.facts.types[target].unwrap_or(Type::Unit)
                    } else if let Some(Symbol::Declaration(target)) =
                        self.visible[self.module].get(name)
                        && matches!(
                            self.ast.nodes[*target].syntax,
                            Syntax::Struct { .. } | Syntax::Enum { .. }
                        )
                        && let Some(ty) = self.facts.types[*target]
                    {
                        if matches!(&self.ast.nodes[*target].syntax, Syntax::Struct { type_params, .. } | Syntax::Enum { type_params, .. } if !type_params.is_empty())
                        {
                            self.error("K1103", node.span, "generic type requires type arguments");
                            return Type::Unit;
                        }
                        ty
                    } else {
                        self.error("K1003", self.ast.nodes[id].span, "unknown type");
                        return Type::Unit;
                    }
                }
            },
        };
        self.facts.types[id] = Some(ty);
        ty
    }

    fn error(&mut self, code: &'static str, span: Span, message: &'static str) {
        self.reports.push(Diagnostic::error(code, span, message));
    }

    fn type_name(&self, ty: Type) -> String {
        // Repeated Result children form a DAG. Bound rendering independently of width.
        fn write(c: &Checker<'_>, ty: Type, out: &mut String) {
            if out.len() >= 120 {
                return;
            }
            match ty {
                Type::Option(i) => {
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push('?');
                }
                Type::Result(i) => {
                    let fields = &c.facts.layouts[i].fields;
                    out.push_str("Result<");
                    write(c, fields[0].ty, out);
                    out.push_str(", ");
                    write(c, fields[1].ty, out);
                    out.push('>');
                }
                Type::Int => out.push_str("int"),
                Type::Float => out.push_str("f64"),
                Type::Str => out.push_str("str"),
                Type::Bytes => out.push_str("Bytes"),
                Type::Bool => out.push_str("bool"),
                Type::Unit => out.push_str("unit"),
                Type::Struct(i) | Type::Enum(i) => {
                    let layout = &c.facts.layouts[i];
                    let name = layout.builtin_name.unwrap_or_else(|| c.slice(layout.name));
                    out.push_str(if name.len() > 120 {
                        "struct (name omitted)"
                    } else {
                        name
                    });
                }
                Type::Tuple(i) => {
                    let fields = &c.facts.layouts[i].fields;
                    out.push('(');
                    for (idx, field) in fields.iter().enumerate() {
                        if idx > 0 {
                            out.push_str(", ");
                        }
                        write(c, field.ty, out);
                    }
                    if fields.len() == 1 {
                        out.push(',');
                    }
                    out.push(')');
                }
                Type::Fn(i) => {
                    let fields = &c.facts.layouts[i].fields;
                    out.push_str("fn(");
                    for (idx, field) in fields[1..].iter().enumerate() {
                        if idx > 0 {
                            out.push_str(", ");
                        }
                        write(c, field.ty, out);
                    }
                    out.push(')');
                    if fields[0].ty != Type::Unit {
                        out.push_str(" -> ");
                        write(c, fields[0].ty, out);
                    }
                }
                Type::Array(i, n) => {
                    out.push_str("Array<");
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push_str(&format!(", {n}>"));
                }
                Type::List(i) => {
                    out.push_str("List<");
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push('>');
                }
                Type::Map(i) => {
                    out.push_str("Map<");
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push_str(", ");
                    write(c, c.facts.layouts[i].fields[1].ty, out);
                    out.push('>');
                }
                Type::Set(i) => {
                    out.push_str("Set<");
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push('>');
                }
                Type::Task(i) => {
                    out.push_str("Task<");
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push('>');
                }
                Type::Param(i) => {
                    out.push_str(&format!("T{i}"));
                }
            }
        }
        let mut out = String::new();
        write(self, ty, &mut out);
        if out.len() > 120 {
            out.truncate(117);
            out.push_str("...");
        }
        out
    }

    fn require(&mut self, span: Span, expected: Type, actual: Option<Type>) {
        if let Some(actual) = actual
            && actual != expected
        {
            self.reports.push(Diagnostic::error(
                "K1001",
                span,
                format!(
                    "expected {}, found {}",
                    self.type_name(expected),
                    self.type_name(actual)
                ),
            ));
        }
    }

    fn declare(&mut self, name: Span, id: NodeId, local: bool) {
        let key = self.slice(name);
        if matches!(
            key,
            "Option" | "Result" | "Some" | "None" | "Ok" | "Err" | "IoError" | "ParseError"
        ) {
            self.error("K1100", name, "cannot shadow a reserved prelude name");
            return;
        }
        let symbol = Symbol::Declaration(id);
        if let Some(&prior) = self.visible[self.module].get(key) {
            let mut d = Diagnostic::error("K1002", name, "name is already in scope");
            if let Symbol::Declaration(previous) = prior {
                let span = match self.ast.nodes[previous].syntax {
                    Syntax::Function { name, .. }
                    | Syntax::Const { name, .. }
                    | Syntax::Protocol { name, .. }
                    | Syntax::TypeAlias { name, .. }
                    | Syntax::Struct { name, .. }
                    | Syntax::Enum { name, .. }
                    | Syntax::Parameter { name, .. }
                    | Syntax::LambdaParam { name, .. }
                    | Syntax::Arm {
                        binding: Some(name),
                        ..
                    }
                    | Syntax::Binding { name, .. }
                    | Syntax::LetElse { binding: name, .. }
                    | Syntax::TupleBind { name, .. }
                    | Syntax::For { var: name, .. }
                    | Syntax::ForIn { var: name, .. } => name,
                    _ => unreachable!("only declarations enter scope"),
                };
                d.related = Some((span, "first declared"));
            } else {
                d.message = format!("cannot redefine the built-in function '{key}'").into();
            }
            self.reports.push(d);
            return;
        }
        self.visible[self.module].insert(key, symbol);
        self.facts.resolutions[id] = Some(symbol);
        if local {
            self.locals.push(key);
            if let Some((own, _)) = self.lambda_scopes.last_mut() {
                own.insert(id);
            }
        }
    }

    fn note_capture(&mut self, target: NodeId, use_span: Span) {
        if self.lambda_scopes.is_empty() {
            return;
        }
        let is_local_decl = matches!(
            self.ast.nodes[target].syntax,
            Syntax::Arm { .. }
                | Syntax::Parameter { .. }
                | Syntax::LambdaParam { .. }
                | Syntax::Binding { .. }
                | Syntax::LetElse { .. }
                | Syntax::TupleBind { .. }
                | Syntax::For { .. }
                | Syntax::ForIn { .. }
        );
        if !is_local_decl {
            return;
        }
        let is_mutable = matches!(
            self.ast.nodes[target].syntax,
            Syntax::Binding { mutable: true, .. } | Syntax::TupleBind { mutable: true, .. }
        );
        let mut captured = false;
        for (own, captures) in self.lambda_scopes.iter_mut().rev() {
            if own.contains(&target) {
                break;
            }
            captured = true;
            if !captures.contains(&target) {
                captures.push(target);
            }
        }
        if captured
            && is_mutable
            && let Some(ty) = self.facts.types[target]
        {
            // The declaring scope and every escaping closure share one traced cell.
            let cell = self.array_type(ty, 1, use_span);
            self.facts
                .capture_cells
                .insert((target, self.active_mono), cell);
        }
    }

    // Shadowing is illegal, so scope exit only removes successful insertions.
    fn leave(&mut self, mark: usize) {
        for key in self.locals.drain(mark..) {
            self.visible[self.module].remove(key);
        }
    }

    fn resolve(&mut self, id: NodeId, name: Span) -> Option<Symbol> {
        let symbol = self.visible[self.module].get(self.slice(name)).copied();
        if symbol.is_none() {
            self.error("K1003", name, "undefined name");
        }
        self.facts.resolutions[id] = symbol;
        if let Some(Symbol::Declaration(target)) = symbol {
            self.note_capture(target, name);
        }
        symbol
    }

    fn variable(&mut self, id: NodeId, name: Span) -> Option<NodeId> {
        if let Symbol::Declaration(target) = self.resolve(id, name)?
            && matches!(
                self.ast.nodes[target].syntax,
                Syntax::Arm { .. }
                    | Syntax::Parameter { .. }
                    | Syntax::Binding { .. }
                    | Syntax::TupleBind { .. }
                    | Syntax::For { .. }
                    | Syntax::ForIn { .. }
            )
        {
            return Some(target);
        }
        self.error("K1004", name, "expected a variable");
        None
    }

    fn eval_const(&mut self, id: NodeId) -> Option<ConstValue> {
        let node = &self.ast.nodes[id];
        match &node.syntax {
            Syntax::Integer => {
                let text = self.slice(node.span).replace('_', "");
                text.parse::<i64>().ok().map(ConstValue::Int)
            }
            Syntax::Float => {
                let text = self.slice(node.span).replace('_', "");
                text.parse::<f64>()
                    .ok()
                    .map(|v| ConstValue::Float(v.to_bits()))
            }
            Syntax::Boolean(b) => Some(ConstValue::Bool(*b)),
            Syntax::String => Some(ConstValue::Str(crate::mir::unescape_literal(
                self.slice(node.span),
            ))),
            Syntax::Group(inner) => self.eval_const(*inner),
            Syntax::Name => {
                if let Some(Symbol::Declaration(target)) = self.facts.resolutions[id]
                    && let Some(cv) = self.facts.const_values.get(&target)
                {
                    return Some(cv.clone());
                }
                self.error(
                    "K1001",
                    node.span,
                    "const initializer must be a compile-time constant expression",
                );
                None
            }
            Syntax::Unary { op, operand } => match (op.kind, self.eval_const(*operand)?) {
                (Kind::Minus, ConstValue::Int(v)) => match v.checked_neg() {
                    Some(n) => Some(ConstValue::Int(n)),
                    None => {
                        self.error("K1001", node.span, "integer overflow in const expression");
                        None
                    }
                },
                (Kind::Minus, ConstValue::Float(bits)) => {
                    Some(ConstValue::Float((-f64::from_bits(bits)).to_bits()))
                }
                (Kind::Bang, ConstValue::Bool(b)) => Some(ConstValue::Bool(!b)),
                _ => {
                    self.error("K1001", node.span, "unsupported unary operator in const");
                    None
                }
            },
            Syntax::Binary { left, op, right } => {
                let l = self.eval_const(*left)?;
                let r = self.eval_const(*right)?;
                match (op.kind, l, r) {
                    (Kind::Plus, ConstValue::Int(a), ConstValue::Int(b)) => {
                        a.checked_add(b).map(ConstValue::Int).or_else(|| {
                            self.error("K1001", node.span, "integer overflow in const expression");
                            None
                        })
                    }
                    (Kind::Minus, ConstValue::Int(a), ConstValue::Int(b)) => {
                        a.checked_sub(b).map(ConstValue::Int).or_else(|| {
                            self.error("K1001", node.span, "integer overflow in const expression");
                            None
                        })
                    }
                    (Kind::Star, ConstValue::Int(a), ConstValue::Int(b)) => {
                        a.checked_mul(b).map(ConstValue::Int).or_else(|| {
                            self.error("K1001", node.span, "integer overflow in const expression");
                            None
                        })
                    }
                    (Kind::Slash, ConstValue::Int(a), ConstValue::Int(b)) => {
                        if b == 0 {
                            self.error("K1001", node.span, "division by zero in const expression");
                            None
                        } else {
                            a.checked_div(b).map(ConstValue::Int).or_else(|| {
                                self.error(
                                    "K1001",
                                    node.span,
                                    "integer overflow in const expression",
                                );
                                None
                            })
                        }
                    }
                    (Kind::Plus, ConstValue::Float(a), ConstValue::Float(b)) => Some(
                        ConstValue::Float((f64::from_bits(a) + f64::from_bits(b)).to_bits()),
                    ),
                    (Kind::Minus, ConstValue::Float(a), ConstValue::Float(b)) => Some(
                        ConstValue::Float((f64::from_bits(a) - f64::from_bits(b)).to_bits()),
                    ),
                    (Kind::Star, ConstValue::Float(a), ConstValue::Float(b)) => Some(
                        ConstValue::Float((f64::from_bits(a) * f64::from_bits(b)).to_bits()),
                    ),
                    (Kind::Slash, ConstValue::Float(a), ConstValue::Float(b)) => Some(
                        ConstValue::Float((f64::from_bits(a) / f64::from_bits(b)).to_bits()),
                    ),
                    (Kind::Plus, ConstValue::Str(mut a), ConstValue::Str(b)) => {
                        a.push_str(&b);
                        Some(ConstValue::Str(a))
                    }
                    (Kind::And, ConstValue::Bool(a), ConstValue::Bool(b)) => {
                        Some(ConstValue::Bool(a && b))
                    }
                    (Kind::Or, ConstValue::Bool(a), ConstValue::Bool(b)) => {
                        Some(ConstValue::Bool(a || b))
                    }
                    _ => {
                        self.error("K1001", node.span, "unsupported operator in const");
                        None
                    }
                }
            }
            _ => {
                self.error(
                    "K1001",
                    node.span,
                    "const initializer must be a compile-time constant expression",
                );
                None
            }
        }
    }

    fn block(&mut self, id: NodeId) -> bool {
        let result = self.result;
        let ast = self.ast;
        let Syntax::Block(stmts) = &ast.nodes[id].syntax else {
            unreachable!("expected block")
        };
        let mark = self.locals.len();
        let mut returned = false;
        for &stmt in stmts {
            if self.reports.stopped() {
                break;
            }
            let node = &ast.nodes[stmt];
            if returned {
                self.error("K1010", node.span, "unreachable statement");
                continue;
            }
            match &node.syntax {
                Syntax::LetElse {
                    variant,
                    binding,
                    value,
                    else_block,
                } => {
                    let val_ty = self.expr(*value, None, Position::Ordinary);
                    let vname = self.slice(*variant);
                    let bound_ty = match (vname, val_ty) {
                        ("Some", Some(Type::Option(i))) => Some(self.facts.layouts[i].fields[0].ty),
                        ("Ok", Some(Type::Result(i))) => Some(self.facts.layouts[i].fields[0].ty),
                        ("Err", Some(Type::Result(i))) => Some(self.facts.layouts[i].fields[1].ty),
                        _ => {
                            if val_ty.is_some() {
                                self.error(
                                    "K1001",
                                    *variant,
                                    "let-else pattern requires Some(...), Ok(...), or Err(...) matching Option or Result",
                                );
                            }
                            None
                        }
                    };
                    if !self.block(*else_block) {
                        self.error(
                            "K1009",
                            ast.nodes[*else_block].span,
                            "let-else block must diverge (return, break, or continue)",
                        );
                    }
                    self.facts.types[stmt] = bound_ty;
                    self.declare(*binding, stmt, true);
                    returned |= self.diverges[*value];
                }
                Syntax::Binding {
                    name, ty, value, ..
                } => {
                    let declared = ty.map(|t| self.annotation(t));
                    let inferred = self.expr(*value, declared, Position::Ordinary);
                    returned = self.diverges[*value];
                    if let Some(expected) = declared {
                        self.require(ast.nodes[*value].span, expected, inferred);
                    }
                    self.facts.types[stmt] = declared.or(inferred);
                    self.declare(*name, stmt, true);
                }
                Syntax::TupleDestructure {
                    bindings, value, ..
                } => {
                    let inferred = self.expr(*value, None, Position::Ordinary);
                    returned = self.diverges[*value];
                    match inferred {
                        Some(Type::Tuple(layout_idx)) => {
                            let field_types: Vec<Type> = self.facts.layouts[layout_idx]
                                .fields
                                .iter()
                                .map(|f| f.ty)
                                .collect();
                            if field_types.len() != bindings.len() {
                                self.error(
                                    "K1001",
                                    node.span,
                                    "tuple destructuring arity mismatch",
                                );
                            }
                            for (i, &bid) in bindings.iter().enumerate() {
                                let Syntax::TupleBind { name, .. } = ast.nodes[bid].syntax else {
                                    continue;
                                };
                                if let Some(&fty) = field_types.get(i) {
                                    self.facts.types[bid] = Some(fty);
                                }
                                if self.slice(name) != "_" {
                                    self.declare(name, bid, true);
                                }
                            }
                        }
                        Some(_) => {
                            self.error(
                                "K1001",
                                ast.nodes[*value].span,
                                "tuple destructuring requires a tuple value",
                            );
                        }
                        None => {}
                    }
                }
                Syntax::Assignment { name, op, value } => {
                    let target = self.variable(stmt, *name);
                    let rhs = self.expr(
                        *value,
                        target.and_then(|t| self.facts.types[t]),
                        Position::Ordinary,
                    );
                    returned = self.diverges[*value];
                    if let Some(target) = target {
                        if self.arm_depth > 0 {
                            self.facts.mutated_in_arm[target] = true;
                        }
                        if !matches!(
                            ast.nodes[target].syntax,
                            Syntax::Binding { mutable: true, .. }
                                | Syntax::TupleBind { mutable: true, .. }
                        ) {
                            self.error("K1005", *name, "cannot assign to an immutable binding");
                        }
                        let lhs = self.facts.types[target];
                        if matches!(
                            op.kind,
                            Kind::AddAssign | Kind::SubAssign | Kind::MulAssign | Kind::DivAssign
                        ) {
                            let numeric = match lhs {
                                Some(Type::Float) => Type::Float,
                                _ => Type::Int,
                            };
                            self.require(*name, numeric, lhs);
                            self.require(ast.nodes[*value].span, numeric, rhs);
                        } else if let Some(expected) = lhs {
                            self.require(ast.nodes[*value].span, expected, rhs);
                        }
                    }
                }
                Syntax::UnitStatement(call) => {
                    let ty = self.expr(*call, Some(Type::Unit), Position::Ordinary);
                    returned = self.diverges[*call];
                    self.require(ast.nodes[*call].span, Type::Unit, ty);
                }
                Syntax::Conditional {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let ty = self.expr(*condition, Some(Type::Bool), Position::Ordinary);
                    self.require(ast.nodes[*condition].span, Type::Bool, ty);
                    let then_returns = self.block(*then_block);
                    let else_returns = else_block.is_some_and(|e| self.block(e));
                    returned = self.diverges[*condition] || then_returns && else_returns;
                }
                Syntax::While { condition, body } => {
                    let ty = self.expr(*condition, Some(Type::Bool), Position::Ordinary);
                    self.require(ast.nodes[*condition].span, Type::Bool, ty);
                    self.loop_depth += 1;
                    self.loop_breaks.push(false);
                    let _ = self.block(*body);
                    self.loop_breaks.pop();
                    self.loop_depth -= 1;
                    returned = self.diverges[*condition];
                }
                Syntax::Loop { body } => {
                    self.loop_depth += 1;
                    self.loop_breaks.push(false);
                    let _ = self.block(*body);
                    let broke = self.loop_breaks.pop().unwrap_or(false);
                    self.loop_depth -= 1;
                    returned = !broke;
                }
                Syntax::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    let st = self.expr(*start, Some(Type::Int), Position::Ordinary);
                    self.require(ast.nodes[*start].span, Type::Int, st);
                    let en = self.expr(*end, Some(Type::Int), Position::Ordinary);
                    self.require(ast.nodes[*end].span, Type::Int, en);
                    let for_mark = self.locals.len();
                    self.facts.types[stmt] = Some(Type::Int);
                    self.declare(*var, stmt, true);
                    self.loop_depth += 1;
                    self.loop_breaks.push(false);
                    let _ = self.block(*body);
                    self.loop_breaks.pop();
                    self.loop_depth -= 1;
                    self.leave(for_mark);
                    returned = self.diverges[*start] || self.diverges[*end];
                }
                Syntax::ForIn {
                    var,
                    iterable,
                    body,
                } => {
                    let iter_ty = self.expr(*iterable, None, Position::Ordinary);
                    let elem_ty = match iter_ty {
                        Some(Type::List(i) | Type::Array(i, _)) => {
                            Some(self.facts.layouts[i].fields[0].ty)
                        }
                        Some(_) => {
                            self.error(
                                "K1001",
                                ast.nodes[*iterable].span,
                                "for-in requires a List",
                            );
                            None
                        }
                        None => None,
                    };
                    let for_mark = self.locals.len();
                    self.facts.types[stmt] = elem_ty;
                    self.declare(*var, stmt, true);
                    self.loop_depth += 1;
                    self.loop_breaks.push(false);
                    let _ = self.block(*body);
                    self.loop_breaks.pop();
                    self.loop_depth -= 1;
                    self.leave(for_mark);
                    returned = self.diverges[*iterable];
                }
                Syntax::IndexAssign {
                    target,
                    index,
                    value,
                } => {
                    let target_id = self.variable(stmt, *target);
                    let idx_ty = self.expr(*index, Some(Type::Int), Position::Ordinary);
                    self.require(ast.nodes[*index].span, Type::Int, idx_ty);
                    let elem_ty = if let Some(tid) = target_id {
                        if !matches!(
                            ast.nodes[tid].syntax,
                            Syntax::Binding { mutable: true, .. }
                                | Syntax::TupleBind { mutable: true, .. }
                        ) {
                            self.error("K1005", *target, "cannot mutate an immutable List binding");
                        }
                        match self.facts.types[tid] {
                            Some(Type::List(i) | Type::Array(i, _)) => {
                                Some(self.facts.layouts[i].fields[0].ty)
                            }
                            Some(_) => {
                                self.error("K1001", *target, "index assignment requires a List");
                                None
                            }
                            None => None,
                        }
                    } else {
                        None
                    };
                    let val_ty = self.expr(*value, elem_ty, Position::Ordinary);
                    if let Some(expected) = elem_ty {
                        self.require(ast.nodes[*value].span, expected, val_ty);
                    }
                    returned = self.diverges[*index] || self.diverges[*value];
                }
                Syntax::Break => {
                    if self.loop_depth == 0 {
                        self.error("K1011", node.span, "break outside of loop");
                    } else {
                        if let Some(flag) = self.loop_breaks.last_mut() {
                            *flag = true;
                        }
                        returned = true;
                    }
                }
                Syntax::Continue => {
                    if self.loop_depth == 0 {
                        self.error("K1011", node.span, "continue outside of loop");
                    } else {
                        returned = true;
                    }
                }
                Syntax::Return(value) => {
                    let ty = value.map_or(Some(Type::Unit), |v| {
                        self.expr(v, Some(result), Position::Ordinary)
                    });
                    self.require(value.map_or(node.span, |v| ast.nodes[v].span), result, ty);
                    returned = true;
                }
                _ => unreachable!("expected syntax-checked statement"),
            }
        }
        self.leave(mark);
        returned
    }

    fn field(&mut self, ty: Type, label: Span) -> Option<(usize, Type)> {
        if let Type::Struct(i) = ty
            && let Some((index, field)) =
                self.facts.layouts[i]
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, f)| {
                        f.builtin_name.unwrap_or_else(|| self.slice(f.name)) == self.slice(label)
                    })
        {
            if field.builtin_name.is_none()
                && self.ast.module(field.name.start) != self.module
                && !self.ast.public.contains(&field.name.start)
            {
                self.error("K1109", label, "field is private");
                return None;
            }
            return Some((index, field.ty));
        }
        self.error("K1102", label, "no such field on this type");
        None
    }

    fn construct(
        &mut self,
        id: NodeId,
        name: Span,
        type_args: &[NodeId],
        fields: &[(Span, NodeId)],
        expected: Option<Type>,
    ) -> Option<Type> {
        let Some(Symbol::Declaration(target)) = self.facts.resolutions[id] else {
            self.error("K1102", name, "expected a struct constructor");
            return None;
        };
        let Syntax::Struct { type_params, .. } = &self.ast.nodes[target].syntax else {
            self.error(
                "K1102",
                name,
                "only struct constructors accept labeled fields",
            );
            return None;
        };
        let ty = if !type_params.is_empty() {
            let tmpl_ty = self.facts.types[target]?;
            let Type::Struct(tmpl_idx) = tmpl_ty else {
                unreachable!()
            };
            let concrete = if !type_args.is_empty() {
                if type_args.len() != type_params.len() {
                    self.reports.push(Diagnostic::error(
                        "K1103",
                        name,
                        format!(
                            "expected {} type arguments, found {}",
                            type_params.len(),
                            type_args.len()
                        ),
                    ));
                    return None;
                }
                type_args.iter().map(|&a| self.annotation(a)).collect()
            } else if let Some(Type::Struct(i)) = expected
                && self.layout_decl.get(&i) == Some(&target)
                && let Some(args) = self.layout_args.get(&i)
            {
                args.clone()
            } else {
                let mut subst: Vec<Option<Type>> = vec![None; type_params.len()];
                for &(label, value) in fields {
                    let lname = self.slice(label);
                    let fty = self.facts.layouts[tmpl_idx]
                        .fields
                        .iter()
                        .find(|f| self.slice(f.name) == lname)
                        .map(|f| f.ty);
                    let actual = self.expr(value, None, Position::Ordinary);
                    if let (Some(template), Some(act)) = (fty, actual)
                        && !self.unify_type(template, act, &mut subst)
                    {
                        self.error(
                            "K1001",
                            self.ast.nodes[value].span,
                            "mismatched generic field type",
                        );
                    }
                }
                if subst.iter().any(Option::is_none) {
                    self.error("K1001", name, "cannot infer generic struct type arguments");
                    return None;
                }
                subst.into_iter().map(|x| x.unwrap()).collect()
            };
            self.instantiate_struct(target, concrete, name)
        } else {
            if !type_args.is_empty() {
                self.error(
                    "K1103",
                    name,
                    "non-generic struct does not accept type arguments",
                );
            }
            self.facts.types[target]?
        };
        let Type::Struct(i) = ty else { unreachable!() };
        if self.ast.module(name.start) != self.ast.module(self.facts.layouts[i].name.start)
            && self.facts.layouts[i]
                .fields
                .iter()
                .any(|f| !self.ast.public.contains(&f.name.start))
        {
            self.error(
                "K1109",
                name,
                "cannot construct a struct with private fields here",
            );
            for &(_, value) in fields {
                self.expr(value, None, Position::Ordinary);
            }
            return None;
        }
        let mut seen = [false; 64];
        let mut order = Vec::with_capacity(fields.len());
        for &(label, value) in fields {
            if self.reports.stopped() {
                return None;
            }

            if let Some((index, expected)) = self.field(ty, label) {
                let actual = self.expr(value, Some(expected), Position::Ordinary);
                if seen[index] {
                    self.error("K1102", label, "duplicate initializer");
                }
                seen[index] = true;
                order.push(index);
                self.require(self.ast.nodes[value].span, expected, actual);
            } else {
                self.expr(value, None, Position::Ordinary);
            }
        }
        if let Some(field) = self.facts.layouts[i]
            .fields
            .iter()
            .enumerate()
            .find(|(j, _)| !seen[*j])
        {
            let mut d = Diagnostic::error("K1102", name, "missing field initializer");
            d.related = Some((field.1.name, "field declared here"));
            self.reports.push(d);
        }
        self.facts.initializers.insert(id, order);
        Some(ty)
    }

    fn subst_type(&mut self, ty: Type, subst: &[Type], span: Span) -> Type {
        match ty {
            Type::Param(i) => subst[i],
            Type::Struct(idx) | Type::Enum(idx) if self.layout_args.contains_key(&idx) => {
                let decl = self.layout_decl[&idx];
                let args = self.layout_args[&idx]
                    .clone()
                    .into_iter()
                    .map(|arg| self.subst_type(arg, subst, span))
                    .collect();
                match ty {
                    Type::Struct(_) => self.instantiate_struct(decl, args, span),
                    _ => self.instantiate_enum(decl, args, span),
                }
            }
            Type::Array(idx, n) => {
                let inner = self.facts.layouts[idx].fields[0].ty;
                let elem = self.subst_type(inner, subst, span);
                self.array_type(elem, n, span)
            }
            Type::List(idx) => {
                let inner = self.facts.layouts[idx].fields[0].ty;
                let s = self.subst_type(inner, subst, span);
                self.list_type(s, span)
            }
            Type::Map(idx) => {
                let k = self.facts.layouts[idx].fields[0].ty;
                let v = self.facts.layouts[idx].fields[1].ty;
                let sk = self.subst_type(k, subst, span);
                let sv = self.subst_type(v, subst, span);
                self.map_type(sk, sv, span)
            }
            Type::Set(idx) => {
                let inner = self.facts.layouts[idx].fields[0].ty;
                let s = self.subst_type(inner, subst, span);
                self.set_type(s, span)
            }
            Type::Task(idx) => {
                let inner = self.facts.layouts[idx].fields[0].ty;
                let s = self.subst_type(inner, subst, span);
                self.task_type(s, span)
            }
            Type::Option(idx) => {
                let inner = self.facts.layouts[idx].fields[0].ty;
                let s = self.subst_type(inner, subst, span);
                self.application(s, None, span)
            }
            Type::Result(idx) => {
                let ok = self.facts.layouts[idx].fields[0].ty;
                let err = self.facts.layouts[idx].fields[1].ty;
                let sok = self.subst_type(ok, subst, span);
                let serr = self.subst_type(err, subst, span);
                self.application(sok, Some(serr), span)
            }
            Type::Tuple(idx) => {
                let elems: Vec<Type> = self.facts.layouts[idx]
                    .fields
                    .iter()
                    .map(|f| f.ty)
                    .collect();
                let mapped = elems
                    .into_iter()
                    .map(|e| self.subst_type(e, subst, span))
                    .collect();
                self.tuple_type(mapped, span)
            }
            Type::Fn(idx) => {
                let fields: Vec<Type> = self.facts.layouts[idx]
                    .fields
                    .iter()
                    .map(|f| f.ty)
                    .collect();
                let ret = self.subst_type(fields[0], subst, span);
                let params = fields[1..]
                    .iter()
                    .map(|&p| self.subst_type(p, subst, span))
                    .collect();
                self.fn_type(params, ret, span)
            }
            other => other,
        }
    }

    fn unify_type(&self, template: Type, actual: Type, subst: &mut [Option<Type>]) -> bool {
        match (template, actual) {
            (Type::Param(i), t) => {
                if let Some(prev) = subst[i] {
                    prev == t
                } else {
                    subst[i] = Some(t);
                    true
                }
            }
            (Type::Struct(a), Type::Struct(b)) | (Type::Enum(a), Type::Enum(b)) => {
                if a == b {
                    return true;
                }
                match (self.layout_args.get(&a), self.layout_args.get(&b)) {
                    (Some(left), Some(right)) if self.layout_decl[&a] == self.layout_decl[&b] => {
                        left.len() == right.len()
                            && left
                                .iter()
                                .zip(right)
                                .all(|(&x, &y)| self.unify_type(x, y, subst))
                    }
                    _ => false,
                }
            }
            (Type::Array(a, n), Type::Array(b, m)) if n == m => self.unify_type(
                self.facts.layouts[a].fields[0].ty,
                self.facts.layouts[b].fields[0].ty,
                subst,
            ),
            (Type::List(a), Type::List(b)) => self.unify_type(
                self.facts.layouts[a].fields[0].ty,
                self.facts.layouts[b].fields[0].ty,
                subst,
            ),
            (Type::Map(a), Type::Map(b)) => {
                self.unify_type(
                    self.facts.layouts[a].fields[0].ty,
                    self.facts.layouts[b].fields[0].ty,
                    subst,
                ) && self.unify_type(
                    self.facts.layouts[a].fields[1].ty,
                    self.facts.layouts[b].fields[1].ty,
                    subst,
                )
            }
            (Type::Set(a), Type::Set(b)) => self.unify_type(
                self.facts.layouts[a].fields[0].ty,
                self.facts.layouts[b].fields[0].ty,
                subst,
            ),
            (Type::Task(a), Type::Task(b)) => self.unify_type(
                self.facts.layouts[a].fields[0].ty,
                self.facts.layouts[b].fields[0].ty,
                subst,
            ),
            (Type::Option(a), Type::Option(b)) => self.unify_type(
                self.facts.layouts[a].fields[0].ty,
                self.facts.layouts[b].fields[0].ty,
                subst,
            ),
            (Type::Result(a), Type::Result(b)) => {
                self.unify_type(
                    self.facts.layouts[a].fields[0].ty,
                    self.facts.layouts[b].fields[0].ty,
                    subst,
                ) && self.unify_type(
                    self.facts.layouts[a].fields[1].ty,
                    self.facts.layouts[b].fields[1].ty,
                    subst,
                )
            }
            (Type::Tuple(a), Type::Tuple(b)) | (Type::Fn(a), Type::Fn(b)) => {
                let fa = &self.facts.layouts[a].fields;
                let fb = &self.facts.layouts[b].fields;
                fa.len() == fb.len()
                    && fa
                        .iter()
                        .zip(fb)
                        .all(|(x, y)| self.unify_type(x.ty, y.ty, subst))
            }
            (a, b) => a == b,
        }
    }

    fn check_protocol(&mut self, requirements: &[NodeId]) {
        let ast = self.ast;
        let mut names = std::collections::BTreeSet::new();
        for &req in requirements {
            let Syntax::Requirement {
                name,
                params,
                result,
            } = &ast.nodes[req].syntax
            else {
                unreachable!()
            };
            if !names.insert(self.slice(*name)) {
                self.error("K1002", *name, "duplicate protocol method");
            }
            if params.is_empty() {
                self.error("K1005", *name, "protocol methods require self");
            }
            for (i, &param) in params.iter().enumerate() {
                let Syntax::Parameter { ty, .. } = ast.nodes[param].syntax else {
                    unreachable!()
                };
                if matches!(ast.nodes[ty].syntax, Syntax::SelfType) != (i == 0) {
                    self.error(
                        "K1005",
                        ast.nodes[param].span,
                        "self must be the first protocol parameter",
                    );
                } else if i != 0 {
                    self.facts.types[param] = Some(self.annotation(ty));
                }
            }
            self.facts.types[req] = Some(result.map_or(Type::Unit, |ty| self.annotation(ty)));
        }
    }

    fn prepare_generics(&mut self, id: NodeId, type_params: &[Span], bounds: &[(usize, Span)]) {
        let ast = self.ast;
        for &(index, bound) in bounds {
            match self.visible[self.module].get(self.slice(bound)).copied() {
                Some(Symbol::Declaration(protocol))
                    if matches!(ast.nodes[protocol].syntax, Syntax::Protocol { .. }) =>
                {
                    self.constraints
                        .entry(id)
                        .or_default()
                        .push((index, protocol));
                }
                _ => self.error("K1003", bound, "expected a trait or protocol name"),
            }
        }
        self.type_param_env = type_params
            .iter()
            .enumerate()
            .map(|(i, sp)| (self.slice(*sp), Type::Param(i)))
            .collect();
    }

    fn check_constraints(&mut self, function: NodeId, concrete: &[Type], site: Span) -> bool {
        let ast = self.ast;
        for &(i, protocol) in self.constraints.get(&function).into_iter().flatten() {
            let Syntax::Protocol { name, requirements } = &ast.nodes[protocol].syntax else {
                unreachable!()
            };
            for &req in requirements {
                let Syntax::Requirement {
                    name: method,
                    params,
                    ..
                } = &ast.nodes[req].syntax
                else {
                    unreachable!()
                };
                let found = match concrete[i] {
                    Type::Struct(layout) | Type::Enum(layout) => self
                        .facts
                        .impl_methods
                        .get(&(layout, self.slice(*method).to_owned())),
                    _ => None,
                };
                let valid = found.is_some_and(|&mid| {
                    let Syntax::Function {
                        params: actual,
                        type_params,
                        name: label,
                        ..
                    } = &ast.nodes[mid].syntax
                    else {
                        return false;
                    };
                    let visible = ast.module(ast.nodes[mid].span.start)
                        == ast.module(ast.nodes[function].span.start)
                        || ast.public.contains(&label.start);
                    visible
                        && type_params.is_empty()
                        && self.facts.method_has_self.get(&mid) == Some(&true)
                        && self.facts.types[req] == self.facts.types[mid]
                        && params.len() == actual.len()
                        && params
                            .iter()
                            .zip(actual)
                            .skip(1)
                            .all(|(&p, &a)| self.facts.types[p] == self.facts.types[a])
                });
                if !valid {
                    let message = format!(
                        "{} does not satisfy {}: missing or incompatible method '{}'",
                        self.type_name(concrete[i]),
                        self.slice(*name),
                        self.slice(*method)
                    );
                    self.reports.push(Diagnostic::error("K1001", site, message));
                    return false;
                }
            }
        }
        true
    }

    fn record_mono_call(&mut self, call_id: NodeId, spec_idx: usize) {
        if let Some(active) = self.active_mono {
            self.facts.mono_instances[active]
                .call_targets
                .insert(call_id, spec_idx);
        } else {
            self.facts.mono_calls.insert(call_id, spec_idx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_generic_call(
        &mut self,
        id: NodeId,
        name: Span,
        function: NodeId,
        type_params: &[Span],
        params: &[NodeId],
        type_args: &[NodeId],
        args: &[NodeId],
        expected: Option<Type>,
    ) -> Option<Type> {
        let ast = self.ast;
        if args.len() != params.len() {
            let noun = if params.len() == 1 {
                "argument"
            } else {
                "arguments"
            };
            self.reports.push(Diagnostic::error(
                "K1006",
                name,
                format!("expected {} {noun}, found {}", params.len(), args.len()),
            ));
            for &arg in args {
                self.expr(arg, None, Position::Ordinary);
            }
            return None;
        }

        let mut subst: Vec<Option<Type>> = vec![None; type_params.len()];
        if !type_args.is_empty() {
            if type_args.len() != type_params.len() {
                self.reports.push(Diagnostic::error(
                    "K1006",
                    name,
                    format!(
                        "expected {} type arguments, found {}",
                        type_params.len(),
                        type_args.len()
                    ),
                ));
                for &arg in args {
                    self.expr(arg, None, Position::Ordinary);
                }
                return None;
            }
            for (i, &ta) in type_args.iter().enumerate() {
                subst[i] = Some(self.annotation(ta));
            }
        }

        if type_args.is_empty()
            && let (Some(result), Some(want)) = (self.facts.types[function], expected)
        {
            let mut inferred = subst.clone();
            if self.unify_type(result, want, &mut inferred) {
                subst = inferred;
            }
        }
        // A recursive call sees concrete types in the active body. Infer from
        // the original declaration even when the same function is on the stack.
        let templates: Vec<_> = params
            .iter()
            .map(|&p| {
                *self
                    .generic_params
                    .entry(p)
                    .or_insert(self.facts.types[p].unwrap_or(Type::Unit))
            })
            .collect();
        let mut arg_types = Vec::with_capacity(args.len());
        for (&arg, &pt) in args.iter().zip(&templates) {
            let exp = if subst.iter().all(Option::is_some) {
                let concrete: Vec<Type> = subst.iter().map(|x| x.unwrap()).collect();
                Some(self.subst_type(pt, &concrete, ast.nodes[arg].span))
            } else if let Type::Array(i, _) = pt
                && matches!(ast.nodes[arg].syntax, Syntax::List(_))
                && let Type::Param(index) = self.facts.layouts[i].fields[0].ty
                && subst[index].is_none()
            {
                Some(pt)
            } else {
                None
            };
            let got = self.expr(arg, exp, Position::Ordinary);
            arg_types.push(got);
            if let Some(actual) = got
                && !self.unify_type(pt, actual, &mut subst)
            {
                self.error(
                    "K1001",
                    ast.nodes[arg].span,
                    "mismatched generic argument type",
                );
            }
        }

        if subst.iter().any(Option::is_none) {
            self.error("K1001", name, "cannot infer generic type argument");
            return None;
        }
        let concrete: Vec<Type> = subst.into_iter().map(|x| x.unwrap()).collect();

        if !self.check_constraints(function, &concrete, name) {
            return None;
        }

        // Re-verify all arguments against concrete substituted parameter types.
        let param_concrete: Vec<Type> = templates
            .into_iter()
            .map(|pt| self.subst_type(pt, &concrete, name))
            .collect();
        for ((&arg, &got), &want) in args.iter().zip(&arg_types).zip(&param_concrete) {
            self.require(ast.nodes[arg].span, want, got);
        }

        if let Some(&spec_idx) = self.mono_cache.get(&(function, concrete.clone())) {
            self.record_mono_call(id, spec_idx);
            return Some(self.facts.mono_instances[spec_idx].result_type);
        }

        if self.mono_depth >= 16 || self.facts.mono_instances.len() >= 256 {
            self.error(
                "K1101",
                name,
                "generic instantiation limit exceeded (possible recursive generic instantiation)",
            );
            return None;
        }

        let template_ret = self.facts.types[function].unwrap_or(Type::Unit);
        let result_type = self.subst_type(template_ret, &concrete, name);
        let spec_idx = self.facts.mono_instances.len();
        self.mono_cache
            .insert((function, concrete.clone()), spec_idx);
        self.facts.mono_instances.push(MonoInstance {
            fn_id: function,
            type_args: concrete.clone(),
            result_type,
            body_types: Vec::new(),
            call_targets: BTreeMap::new(),
            mono_method_calls: BTreeMap::new(),
            mono_projections: BTreeMap::new(),
            mono_enum_tags: BTreeMap::new(),
        });

        // Save caller Checker state and type-check specialized body.
        let saved_module = self.module;
        let saved_in_body = self.in_body;
        let saved_result = self.result;
        let saved_arm_depth = self.arm_depth;
        let saved_loop_depth = self.loop_depth;
        let saved_loop_breaks = std::mem::take(&mut self.loop_breaks);
        let saved_locals = std::mem::take(&mut self.locals);
        let saved_visible_fn_module =
            self.visible[ast.module(ast.nodes[function].span.start)].clone();
        if saved_module == ast.module(ast.nodes[function].span.start) {
            for &local_name in &saved_locals {
                self.visible[saved_module].remove(local_name);
            }
        }
        let saved_type_param_env = std::mem::take(&mut self.type_param_env);
        let saved_types = self.facts.types.clone();
        let saved_projections = self.facts.projections.clone();
        let saved_method_calls = self.facts.method_calls.clone();
        let saved_enum_tags = self.facts.enum_tags.clone();
        let saved_active_mono = self.active_mono;
        let saved_scopes = std::mem::take(&mut self.lambda_scopes);

        self.module = ast.module(ast.nodes[function].span.start);
        self.in_body = true;
        let saved_async = self.in_async;
        self.in_async = matches!(
            ast.nodes[function].syntax,
            Syntax::Function { is_async: true, .. }
        );
        self.result = match result_type {
            Type::Task(index) if self.in_async => self.facts.layouts[index].fields[0].ty,
            ty => ty,
        };
        self.arm_depth = 0;
        self.loop_depth = 0;
        self.active_mono = Some(spec_idx);
        self.mono_depth += 1;
        self.type_param_env = type_params
            .iter()
            .zip(&concrete)
            .map(|(sp, &ty)| (self.slice(*sp), ty))
            .collect();

        let Syntax::Function {
            name: fn_name,
            params: all_params,
            body,
            ..
        } = &ast.nodes[function].syntax
        else {
            unreachable!()
        };
        // The receiver was checked before inference and is absent from the explicit arguments.
        if self.facts.method_has_self.get(&function) == Some(&true) {
            let receiver = all_params[0];
            let Syntax::Parameter { name, .. } = ast.nodes[receiver].syntax else {
                unreachable!()
            };
            self.declare(name, receiver, true);
        }
        for (&p, &pty) in params.iter().zip(&param_concrete) {
            self.facts.types[p] = Some(pty);
            let Syntax::Parameter { name: pname, .. } = ast.nodes[p].syntax else {
                unreachable!()
            };
            self.declare(pname, p, true);
        }
        if !self.block(*body) && self.result != Type::Unit {
            self.error(
                "K1009",
                *fn_name,
                "function may finish without returning a value",
            );
        }
        self.leave(0);

        let body_types = self.facts.types.clone();
        let mono_projections = self.facts.projections.clone();
        let mono_method_calls = self.facts.method_calls.clone();
        let mono_enum_tags = self.facts.enum_tags.clone();

        // Restore caller Checker state.
        self.mono_depth -= 1;
        self.active_mono = saved_active_mono;
        self.lambda_scopes = saved_scopes;
        self.in_async = saved_async;
        self.visible[self.module] = saved_visible_fn_module;
        self.module = saved_module;
        self.in_body = saved_in_body;
        self.result = saved_result;
        self.arm_depth = saved_arm_depth;
        self.loop_depth = saved_loop_depth;
        self.loop_breaks = saved_loop_breaks;
        self.locals = saved_locals;
        self.type_param_env = saved_type_param_env;
        self.facts.types = saved_types;
        self.facts.projections = saved_projections;
        self.facts.method_calls = saved_method_calls;
        self.facts.enum_tags = saved_enum_tags;

        self.facts.mono_instances[spec_idx].body_types = body_types;
        self.facts.mono_instances[spec_idx].mono_projections = mono_projections;
        self.facts.mono_instances[spec_idx].mono_method_calls = mono_method_calls;
        self.facts.mono_instances[spec_idx].mono_enum_tags = mono_enum_tags;

        self.record_mono_call(id, spec_idx);
        Some(result_type)
    }

    fn call(
        &mut self,
        id: NodeId,
        name: Span,
        type_args: &[NodeId],
        args: &[NodeId],
        expected: Option<Type>,
    ) -> Option<Type> {
        let ast = self.ast;
        let resolved = self.resolve(id, name);
        let (params, result) = match resolved {
            Some(
                Symbol::SomeConstructor
                | Symbol::NoneConstructor
                | Symbol::OkConstructor
                | Symbol::ErrConstructor,
            ) => {
                unreachable!("constructors are resolved before function calls")
            }
            Some(Symbol::Print) => (None, Some(Type::Unit)),
            Some(Symbol::Write) => {
                let err = self.io_error_type(name);
                (None, Some(self.application(Type::Unit, Some(err), name)))
            }
            Some(Symbol::Flush) => {
                let err = self.io_error_type(name);
                (None, Some(self.application(Type::Unit, Some(err), name)))
            }
            Some(Symbol::ReadLine) => {
                let opt = self.application(Type::Str, None, name);
                let err = self.io_error_type(name);
                (None, Some(self.application(opt, Some(err), name)))
            }
            Some(Symbol::Input) => {
                if args.len() > 1 {
                    self.reports.push(Diagnostic::error(
                        "K1006",
                        name,
                        format!("expected 0 or 1 argument, found {}", args.len()),
                    ));
                }
                for (i, &arg) in args.iter().enumerate() {
                    if self.reports.stopped() {
                        break;
                    }
                    let expected = (i == 0).then_some(Type::Str);
                    let ty = self.expr(arg, expected, Position::Ordinary);
                    if let Some(expected) = expected {
                        self.require(ast.nodes[arg].span, expected, ty);
                    }
                }
                return Some(Type::Str);
            }
            Some(Symbol::StrConvert) => (None, Some(Type::Str)),
            Some(Symbol::IntConvert) => {
                let err = self.parse_error_type(name);
                (None, Some(self.application(Type::Int, Some(err), name)))
            }
            Some(Symbol::FloatConvert) => {
                if args.len() != 1 {
                    self.reports.push(Diagnostic::error(
                        "K1006",
                        name,
                        format!("expected 1 argument, found {}", args.len()),
                    ));
                    for &arg in args {
                        if self.reports.stopped() {
                            break;
                        }
                        self.expr(arg, None, Position::Ordinary);
                    }
                    return Some(Type::Float);
                }
                let ty = self.expr(args[0], None, Position::Ordinary);
                return match ty {
                    Some(Type::Int | Type::Float) => Some(Type::Float),
                    Some(Type::Str) => {
                        let err = self.parse_error_type(name);
                        Some(self.application(Type::Float, Some(err), name))
                    }
                    Some(actual) => {
                        self.reports.push(Diagnostic::error(
                            "K1001",
                            ast.nodes[args[0]].span,
                            format!(
                                "expected int, f64, or str, found {}",
                                self.type_name(actual)
                            ),
                        ));
                        None
                    }
                    None => None,
                };
            }
            Some(Symbol::ToInt) => (None, Some(Type::Int)),
            Some(Symbol::ToFloat) => (None, Some(Type::Float)),
            Some(Symbol::Format) => {
                return self.check_format(name, args);
            }
            Some(Symbol::Expect) => {
                return self.check_expect_or_unwrap(name, args, true);
            }
            Some(Symbol::UnwrapOr) => {
                return self.check_expect_or_unwrap(name, args, false);
            }
            Some(Symbol::MathFn(math_fn)) => {
                return self.check_math_call(name, args, math_fn);
            }
            Some(Symbol::StdFn(std_fn)) => {
                return self.check_std_call(name, args, std_fn);
            }
            Some(Symbol::MathConst(_)) => {
                self.error("K1004", name, "expected a function, found a constant");
                (None, None)
            }
            Some(Symbol::Declaration(function)) => match &ast.nodes[function].syntax {
                Syntax::Struct { .. } => {
                    if !args.is_empty() {
                        self.error("K1102", name, "struct fields require labels");
                        return None;
                    }
                    return self.construct(id, name, &[], &[], expected);
                }
                Syntax::Function {
                    type_params,
                    params,
                    ..
                } => {
                    if !type_params.is_empty() {
                        return self.check_generic_call(
                            id,
                            name,
                            function,
                            type_params,
                            params,
                            type_args,
                            args,
                            expected,
                        );
                    }
                    if !type_args.is_empty() {
                        self.error(
                            "K1006",
                            name,
                            "non-generic function does not accept type arguments",
                        );
                    }
                    (Some(params.as_slice()), self.facts.types[function])
                }
                _ => {
                    if let Some(Type::Fn(sig_idx)) = self.facts.types[function] {
                        if !type_args.is_empty() {
                            self.error(
                                "K1006",
                                name,
                                "function value does not accept type arguments",
                            );
                        }
                        let fields: Vec<Type> = self.facts.layouts[sig_idx]
                            .fields
                            .iter()
                            .map(|f| f.ty)
                            .collect();
                        let ret_ty = fields[0];
                        let param_tys = &fields[1..];
                        if param_tys.len() != args.len() {
                            let noun = if param_tys.len() == 1 {
                                "argument"
                            } else {
                                "arguments"
                            };
                            self.reports.push(Diagnostic::error(
                                "K1006",
                                name,
                                format!(
                                    "expected {} {noun}, found {}",
                                    param_tys.len(),
                                    args.len()
                                ),
                            ));
                        }
                        for (i, &arg) in args.iter().enumerate() {
                            if self.reports.stopped() {
                                break;
                            }
                            let expected = param_tys.get(i).copied();
                            let ty = self.expr(arg, expected, Position::Ordinary);
                            if let Some(expected) = expected {
                                self.require(ast.nodes[arg].span, expected, ty);
                            }
                        }
                        return Some(ret_ty);
                    }
                    self.error("K1004", name, "expected a function, found a variable");
                    (None, None)
                }
            },
            None => (None, None),
        };
        // Only prelude functions have a result without an AST parameter list.
        if result.is_some() {
            let count = match resolved {
                Some(Symbol::Flush | Symbol::ReadLine) => 0,
                _ => params.map_or(1, <[NodeId]>::len),
            };
            if count != args.len() {
                let noun = if count == 1 { "argument" } else { "arguments" };
                self.reports.push(Diagnostic::error(
                    "K1006",
                    name,
                    format!("expected {count} {noun}, found {}", args.len()),
                ));
            }
        }
        for (i, &arg) in args.iter().enumerate() {
            if self.reports.stopped() {
                break;
            }

            if matches!(
                resolved,
                Some(Symbol::Print | Symbol::Write | Symbol::StrConvert)
            ) {
                let ty = self.expr(arg, None, Position::Ordinary);
                if i == 0
                    && let Some(actual) = ty
                    && !matches!(actual, Type::Str | Type::Int | Type::Float | Type::Bool)
                {
                    self.reports.push(Diagnostic::error(
                        "K1001",
                        ast.nodes[arg].span,
                        format!(
                            "expected str, int, f64, or bool, found {}",
                            self.type_name(actual)
                        ),
                    ));
                }
                continue;
            }
            if matches!(resolved, Some(Symbol::IntConvert | Symbol::ToInt)) {
                let ty = self.expr(arg, None, Position::Ordinary);
                if i == 0
                    && let Some(actual) = ty
                    && !matches!(actual, Type::Str | Type::Float)
                {
                    self.reports.push(Diagnostic::error(
                        "K1001",
                        ast.nodes[arg].span,
                        format!("expected str or f64, found {}", self.type_name(actual)),
                    ));
                }
                continue;
            }
            if resolved == Some(Symbol::ToFloat) {
                let expected = (i == 0).then_some(Type::Str);
                let ty = self.expr(arg, expected, Position::Ordinary);
                if let Some(expected) = expected {
                    self.require(ast.nodes[arg].span, expected, ty);
                }
                continue;
            }

            let expected = params.and_then(|p| p.get(i).and_then(|&id| self.facts.types[id]));
            let ty = self.expr(arg, expected, Position::Ordinary);
            if let Some(expected) = expected {
                self.require(ast.nodes[arg].span, expected, ty);
            }
        }
        result
    }

    fn check_format(&mut self, name: Span, args: &[NodeId]) -> Option<Type> {
        let ast = self.ast;
        if args.is_empty() {
            self.error("K1006", name, "expected at least 1 argument, found 0");
            return Some(Type::Str);
        }
        let template_id = args[0];
        let template_node = &ast.nodes[template_id];
        let mut expected_placeholders = None;
        if template_node.syntax == Syntax::String {
            let _ = self.expr(template_id, Some(Type::Str), Position::Ordinary);
            match parse_format_template(self.slice(template_node.span)) {
                Ok(parts) => {
                    let count = parts
                        .iter()
                        .filter(|p| matches!(p, FormatPart::Placeholder))
                        .count();
                    expected_placeholders = Some(count);
                }
                Err(msg) => {
                    self.error("K1001", template_node.span, msg);
                }
            }
        } else {
            let _ = self.expr(template_id, Some(Type::Str), Position::Ordinary);
            self.error(
                "K1001",
                template_node.span,
                "format template must be a string literal",
            );
        }
        let value_args = &args[1..];
        if let Some(count) = expected_placeholders
            && count != value_args.len()
        {
            let noun = if count == 1 { "argument" } else { "arguments" };
            self.reports.push(Diagnostic::error(
                "K1006",
                name,
                format!("expected {count} format {noun}, found {}", value_args.len()),
            ));
        }
        for &arg in value_args {
            if self.reports.stopped() {
                break;
            }
            let ty = self.expr(arg, None, Position::Ordinary);
            if let Some(actual) = ty
                && !matches!(actual, Type::Str | Type::Int | Type::Float | Type::Bool)
            {
                self.reports.push(Diagnostic::error(
                    "K1001",
                    ast.nodes[arg].span,
                    format!(
                        "expected str, int, f64, or bool, found {}",
                        self.type_name(actual)
                    ),
                ));
            }
        }
        Some(Type::Str)
    }

    fn check_expect_or_unwrap(
        &mut self,
        name: Span,
        args: &[NodeId],
        is_expect: bool,
    ) -> Option<Type> {
        let ast = self.ast;
        if args.len() != 2 {
            self.reports.push(Diagnostic::error(
                "K1006",
                name,
                format!("expected 2 arguments, found {}", args.len()),
            ));
        }
        let mut inner = None;
        if let Some(&first) = args.first() {
            let ty = self.expr(first, None, Position::Ordinary);
            match ty {
                Some(Type::Option(i) | Type::Result(i)) => {
                    inner = Some(self.facts.layouts[i].fields[0].ty);
                }
                Some(_) => {
                    self.error(
                        "K1001",
                        ast.nodes[first].span,
                        "expected an Option or Result",
                    );
                }
                None => {}
            }
        }
        if let Some(&second) = args.get(1) {
            let expected = if is_expect { Some(Type::Str) } else { inner };
            let ty = self.expr(second, expected, Position::Ordinary);
            if let Some(expected) = expected {
                self.require(ast.nodes[second].span, expected, ty);
            }
        }
        for &extra in args.iter().skip(2) {
            if self.reports.stopped() {
                break;
            }
            self.expr(extra, None, Position::Ordinary);
        }
        inner
    }

    fn check_std_call(&mut self, name: Span, args: &[NodeId], op: StdFn) -> Option<Type> {
        let str_list = if matches!(
            op,
            StdFn::ProcessRun
                | StdFn::ProcessOutput
                | StdFn::ProcessOutputFull
                | StdFn::ProcessOutputTimeout
        ) {
            Some(self.list_type(Type::Str, name))
        } else {
            None
        };
        let int_list = (op == StdFn::BytesFromList).then(|| self.list_type(Type::Int, name));
        let expected_types: Vec<Type> = match op {
            StdFn::EnvArgs
            | StdFn::EnvCurrentDir
            | StdFn::EnvHomeDir
            | StdFn::TimeNowUnix
            | StdFn::TimeNowMs
            | StdFn::TimeMonotonicMs
            | StdFn::TimeMonotonicNs
            | StdFn::RandNextInt
            | StdFn::RandFloat01
            | StdFn::BytesEmpty
            | StdFn::AsyncYield => vec![],
            StdFn::TimeParse
            | StdFn::FileSize
            | StdFn::FileModified
            | StdFn::FileSymlink
            | StdFn::TempFile
            | StdFn::EnvGet
            | StdFn::EnvRemove
            | StdFn::PathFileName
            | StdFn::PathParent
            | StdFn::PathFileStem
            | StdFn::PathExtension
            | StdFn::PathIsAbsolute
            | StdFn::PathNormalize
            | StdFn::PathCanonicalize
            | StdFn::FsReadText
            | StdFn::FsReadBytes
            | StdFn::FsExists
            | StdFn::FsIsFile
            | StdFn::FsIsDir
            | StdFn::FsListDir
            | StdFn::FsCreateDirAll
            | StdFn::FsRemoveDir
            | StdFn::FsCreateDir
            | StdFn::FsRemoveFile
            | StdFn::BridgeOpen
            | StdFn::JsonIsValid
            | StdFn::JsonEscape
            | StdFn::JsonMinify
            | StdFn::BytesFromStr
            | StdFn::EncBase64Decode
            | StdFn::EncHexDecode
            | StdFn::EncUrlEncode
            | StdFn::EncUrlDecode => vec![Type::Str],
            StdFn::HmacSha256 | StdFn::SecureEq => vec![Type::Bytes, Type::Bytes],
            StdFn::TimeFormat => vec![Type::Int, Type::Int],
            StdFn::RegexMatch => vec![Type::Str, Type::Str],
            StdFn::Sha256
            | StdFn::BytesToList
            | StdFn::BytesToUtf8
            | StdFn::BytesLen
            | StdFn::EncBase64Encode
            | StdFn::EncHexEncode => vec![Type::Bytes],
            StdFn::BytesFromList => vec![int_list.unwrap()],
            StdFn::BytesAt | StdFn::BytesGetOpt => vec![Type::Bytes, Type::Int],
            StdFn::BytesSlice => vec![Type::Bytes, Type::Int, Type::Int],
            StdFn::FsWriteBytes => vec![Type::Str, Type::Bytes],
            StdFn::EnvExit
            | StdFn::TimeSleepMs
            | StdFn::TimeFormatUtc
            | StdFn::RandSeed
            | StdFn::CryptoBytesHex
            | StdFn::CryptoBytes
            | StdFn::BridgeClose
            | StdFn::AsyncSleep => {
                vec![Type::Int]
            }
            StdFn::RandIntRange | StdFn::RandSeededIntRange | StdFn::CryptoIntRange => {
                vec![Type::Int, Type::Int]
            }
            StdFn::BridgeCallInt
            | StdFn::BridgeCallBool
            | StdFn::BridgeCallStr
            | StdFn::BridgeCallBytesHex
            | StdFn::BridgeCallBytes => {
                vec![Type::Int, Type::Str, Type::Int, Type::Int, Type::Str]
            }
            StdFn::BridgeCallFloat => {
                vec![Type::Int, Type::Str, Type::Int, Type::Float, Type::Str]
            }
            StdFn::EnvSet
            | StdFn::PathJoin
            | StdFn::FsWriteText
            | StdFn::FsAppendText
            | StdFn::FsRename
            | StdFn::FsCopy
            | StdFn::JsonGetStr
            | StdFn::JsonGetInt
            | StdFn::JsonGetBool => vec![Type::Str, Type::Str],
            StdFn::ProcessOutputTimeout => vec![Type::Str, str_list.unwrap(), Type::Int],
            StdFn::ProcessRun | StdFn::ProcessOutput | StdFn::ProcessOutputFull => {
                vec![Type::Str, str_list.unwrap()]
            }
        };
        if args.len() != expected_types.len() {
            self.error("K1005", name, "wrong number of arguments");
            for &arg in args {
                self.expr(arg, None, Position::Ordinary);
            }
            return None;
        }
        let mut ok = true;
        for (&arg, &want) in args.iter().zip(&expected_types) {
            let got = self.expr(arg, Some(want), Position::Ordinary);
            if got != Some(want) {
                if got.is_some() {
                    self.error("K1001", self.ast.nodes[arg].span, "mismatched types");
                }
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        let out = match op {
            StdFn::AsyncSleep | StdFn::AsyncYield => self.task_type(Type::Unit, name),
            StdFn::EnvArgs => self.list_type(Type::Str, name),
            StdFn::BytesToList => self.list_type(Type::Int, name),
            StdFn::BytesGetOpt => self.application(Type::Int, None, name),
            StdFn::SecureEq => Type::Bool,
            StdFn::Sha256
            | StdFn::HmacSha256
            | StdFn::BytesEmpty
            | StdFn::BytesFromStr
            | StdFn::BytesSlice => Type::Bytes,
            StdFn::BytesLen | StdFn::BytesAt => Type::Int,
            StdFn::EncBase64Encode | StdFn::EncHexEncode | StdFn::EncUrlEncode => Type::Str,
            StdFn::BytesFromList
            | StdFn::EncBase64Decode
            | StdFn::EncHexDecode
            | StdFn::CryptoBytes
            | StdFn::FsReadBytes
            | StdFn::BridgeCallBytes => {
                let err = self.io_error_type(name);
                self.application(Type::Bytes, Some(err), name)
            }
            StdFn::EnvGet
            | StdFn::EnvHomeDir
            | StdFn::PathFileName
            | StdFn::PathParent
            | StdFn::PathFileStem
            | StdFn::PathExtension => self.application(Type::Str, None, name),
            StdFn::EnvExit | StdFn::TimeSleepMs | StdFn::RandSeed => Type::Unit,
            StdFn::TimeNowUnix
            | StdFn::TimeNowMs
            | StdFn::TimeMonotonicMs
            | StdFn::TimeMonotonicNs
            | StdFn::RandNextInt
            | StdFn::RandIntRange
            | StdFn::RandSeededIntRange => Type::Int,
            StdFn::RandFloat01 => Type::Float,
            StdFn::PathJoin | StdFn::PathNormalize | StdFn::TimeFormatUtc | StdFn::JsonEscape => {
                Type::Str
            }
            StdFn::PathIsAbsolute
            | StdFn::FsExists
            | StdFn::FsIsFile
            | StdFn::FsIsDir
            | StdFn::JsonIsValid => Type::Bool,
            StdFn::TempFile
            | StdFn::TimeFormat
            | StdFn::EnvCurrentDir
            | StdFn::PathCanonicalize
            | StdFn::FsReadText
            | StdFn::CryptoBytesHex
            | StdFn::BridgeCallStr
            | StdFn::BridgeCallBytesHex
            | StdFn::JsonMinify
            | StdFn::JsonGetStr
            | StdFn::BytesToUtf8
            | StdFn::EncUrlDecode => {
                let err = self.io_error_type(name);
                self.application(Type::Str, Some(err), name)
            }
            StdFn::EnvSet
            | StdFn::EnvRemove
            | StdFn::FsWriteText
            | StdFn::FsWriteBytes
            | StdFn::FsAppendText
            | StdFn::FsCreateDirAll
            | StdFn::FsRemoveDir
            | StdFn::FsCreateDir
            | StdFn::FsRemoveFile
            | StdFn::FsRename
            | StdFn::FsCopy
            | StdFn::BridgeClose => {
                let err = self.io_error_type(name);
                self.application(Type::Unit, Some(err), name)
            }
            StdFn::FsListDir => {
                let list = self.list_type(Type::Str, name);
                let err = self.io_error_type(name);
                self.application(list, Some(err), name)
            }
            StdFn::TimeParse
            | StdFn::FileSize
            | StdFn::FileModified
            | StdFn::ProcessRun
            | StdFn::CryptoIntRange
            | StdFn::BridgeOpen
            | StdFn::BridgeCallInt
            | StdFn::JsonGetInt => {
                let err = self.io_error_type(name);
                self.application(Type::Int, Some(err), name)
            }
            StdFn::BridgeCallFloat => {
                let err = self.io_error_type(name);
                self.application(Type::Float, Some(err), name)
            }
            StdFn::RegexMatch | StdFn::FileSymlink | StdFn::BridgeCallBool | StdFn::JsonGetBool => {
                let err = self.io_error_type(name);
                self.application(Type::Bool, Some(err), name)
            }
            StdFn::ProcessOutput => {
                let pair = self.tuple_type(vec![Type::Int, Type::Str], name);
                let err = self.io_error_type(name);
                self.application(pair, Some(err), name)
            }
            StdFn::ProcessOutputFull | StdFn::ProcessOutputTimeout => {
                let triple = self.tuple_type(vec![Type::Int, Type::Str, Type::Str], name);
                let err = self.io_error_type(name);
                self.application(triple, Some(err), name)
            }
        };
        Some(out)
    }

    fn check_math_call(&mut self, name: Span, args: &[NodeId], op: MathFn) -> Option<Type> {
        let ast = self.ast;
        let expected_arity = match op {
            MathFn::Min | MathFn::Max | MathFn::Pow => 2,
            _ => 1,
        };
        if args.len() != expected_arity {
            let noun = if expected_arity == 1 {
                "argument"
            } else {
                "arguments"
            };
            self.reports.push(Diagnostic::error(
                "K1006",
                name,
                format!("expected {expected_arity} {noun}, found {}", args.len()),
            ));
        }
        match op {
            MathFn::Abs => {
                let mut res = None;
                for (i, &arg) in args.iter().enumerate() {
                    if self.reports.stopped() {
                        break;
                    }
                    let ty = self.expr(arg, None, Position::Ordinary);
                    if i == 0 {
                        match ty {
                            Some(Type::Int | Type::Float) => res = ty,
                            Some(actual) => {
                                self.reports.push(Diagnostic::error(
                                    "K1001",
                                    ast.nodes[arg].span,
                                    format!(
                                        "expected int or f64, found {}",
                                        self.type_name(actual)
                                    ),
                                ));
                            }
                            None => {}
                        }
                    }
                }
                res
            }
            MathFn::Min | MathFn::Max => {
                let mut res = None;
                if let Some(&first) = args.first() {
                    let ty = self.expr(first, None, Position::Ordinary);
                    match ty {
                        Some(Type::Int | Type::Float) => res = ty,
                        Some(actual) => {
                            self.reports.push(Diagnostic::error(
                                "K1001",
                                ast.nodes[first].span,
                                format!("expected int or f64, found {}", self.type_name(actual)),
                            ));
                        }
                        None => {}
                    }
                }
                if let Some(&second) = args.get(1) {
                    let ty = self.expr(second, res, Position::Ordinary);
                    if let Some(expected) = res {
                        self.require(ast.nodes[second].span, expected, ty);
                    }
                }
                for &extra in args.iter().skip(2) {
                    if self.reports.stopped() {
                        break;
                    }
                    self.expr(extra, None, Position::Ordinary);
                }
                res
            }
            _ => {
                for (i, &arg) in args.iter().enumerate() {
                    if self.reports.stopped() {
                        break;
                    }
                    let expected = (i < expected_arity).then_some(Type::Float);
                    let ty = self.expr(arg, expected, Position::Ordinary);
                    if let Some(expected) = expected {
                        self.require(ast.nodes[arg].span, expected, ty);
                    }
                }
                Some(Type::Float)
            }
        }
    }

    fn check_method_call(
        &mut self,
        id: NodeId,
        receiver: NodeId,
        name: Span,
        args: &[NodeId],
        expected: Option<Type>,
    ) -> Option<Type> {
        let ast = self.ast;
        if ast.nodes[receiver].syntax == Syntax::Name
            && let Some(&Symbol::Declaration(target)) =
                self.visible[self.module].get(self.slice(ast.nodes[receiver].span))
            && matches!(
                ast.nodes[target].syntax,
                Syntax::Struct { .. } | Syntax::Enum { .. }
            )
            && let Some(Type::Struct(layout_idx) | Type::Enum(layout_idx)) =
                self.facts.types[target]
            && let Some(&mid) = self
                .facts
                .impl_methods
                .get(&(layout_idx, self.slice(name).to_string()))
            && !self
                .facts
                .method_has_self
                .get(&mid)
                .copied()
                .unwrap_or(false)
        {
            self.facts.resolutions[receiver] = Some(Symbol::Declaration(target));
            let Syntax::Function {
                type_params,
                name: mname,
                params,
                ..
            } = &ast.nodes[mid].syntax
            else {
                unreachable!()
            };
            if ast.module(ast.nodes[mid].span.start) != self.module
                && !ast.public.contains(&mname.start)
            {
                self.error("K1107", name, "method is private");
            }
            if !type_params.is_empty() {
                self.facts.method_calls.insert(id, mid);
                return self.check_generic_call(
                    id,
                    name,
                    mid,
                    type_params,
                    params,
                    &[],
                    args,
                    expected,
                );
            }
            if args.len() != params.len() {
                self.reports.push(Diagnostic::error(
                    "K1006",
                    name,
                    format!("expected {} arguments, found {}", params.len(), args.len()),
                ));
            }
            for (idx, &arg) in args.iter().enumerate() {
                let exp = params.get(idx).and_then(|&p| self.facts.types[p]);
                let got = self.expr(arg, exp, Position::Ordinary);
                if let Some(exp) = exp {
                    self.require(ast.nodes[arg].span, exp, got);
                }
                self.diverges[id] |= self.diverges[arg];
            }
            self.facts.method_calls.insert(id, mid);
            return self.facts.types[mid];
        }
        if ast.nodes[receiver].syntax == Syntax::Name
            && let Some(&Symbol::Declaration(target)) =
                self.visible[self.module].get(self.slice(ast.nodes[receiver].span))
            && let Syntax::Enum { type_params, .. } = &ast.nodes[target].syntax
            && let Some(Type::Enum(tmpl_idx)) = self.facts.types[target]
        {
            let layout_idx = if !type_params.is_empty() {
                if let Some(Type::Enum(exp_idx)) = expected
                    && self.layout_decl.get(&exp_idx) == Some(&target)
                {
                    exp_idx
                } else {
                    self.error(
                        "K1103",
                        name,
                        "generic enum constructor requires an expected type",
                    );
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    return None;
                }
            } else {
                tmpl_idx
            };
            self.facts.resolutions[receiver] = Some(Symbol::Declaration(target));
            let vname = self.slice(name);
            let found = self.facts.layouts[layout_idx]
                .fields
                .iter()
                .position(|f| self.slice(f.name) == vname);
            let Some(vidx) = found else {
                self.error("K1102", name, "unknown enum variant");
                for &arg in args {
                    self.expr(arg, None, Position::Ordinary);
                }
                return None;
            };
            let arity = self.facts.enum_arities[&layout_idx][vidx];
            if arity == 0 {
                self.error("K1006", name, "unit enum variant takes no arguments");
                for &arg in args {
                    self.expr(arg, None, Position::Ordinary);
                }
                return Some(Type::Enum(layout_idx));
            }
            if args.len() != arity {
                self.reports.push(Diagnostic::error(
                    "K1006",
                    name,
                    format!("expected {arity} arguments, found {}", args.len()),
                ));
                for &arg in args {
                    self.expr(arg, None, Position::Ordinary);
                }
                return Some(Type::Enum(layout_idx));
            }
            let payload_ty = self.facts.layouts[layout_idx].fields[vidx].ty;
            let expected_types: Vec<Type> = if arity == 1 {
                vec![payload_ty]
            } else if let Type::Tuple(ti) = payload_ty {
                self.facts.layouts[ti].fields.iter().map(|f| f.ty).collect()
            } else {
                vec![payload_ty]
            };
            for (&arg, &exp) in args.iter().zip(&expected_types) {
                let got = self.expr(arg, Some(exp), Position::Ordinary);
                self.require(ast.nodes[arg].span, exp, got);
                self.diverges[id] |= self.diverges[arg];
            }
            self.facts.enum_tags.insert(id, vidx);
            return Some(Type::Enum(layout_idx));
        }
        let recv_ty = self.expr(receiver, None, Position::Ordinary);
        self.diverges[id] = self.diverges[receiver];
        let method = self.slice(name);
        let require_arity = |this: &mut Self, expected: usize| {
            if args.len() != expected {
                let noun = if expected == 1 {
                    "argument"
                } else {
                    "arguments"
                };
                this.reports.push(Diagnostic::error(
                    "K1006",
                    name,
                    format!("expected {expected} {noun}, found {}", args.len()),
                ));
            }
        };
        let check_mutable_receiver = |this: &mut Self| {
            if ast.nodes[receiver].syntax == Syntax::Name
                && let Some(Symbol::Declaration(target)) = this.facts.resolutions[receiver]
                && !matches!(
                    ast.nodes[target].syntax,
                    Syntax::Binding { mutable: true, .. } | Syntax::TupleBind { mutable: true, .. }
                )
            {
                this.error(
                    "K1005",
                    ast.nodes[receiver].span,
                    "cannot mutate an immutable List binding",
                );
            }
        };
        match recv_ty {
            Some(Type::Task(_)) => match method {
                "cancel" | "is_done" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Bool)
                }
                _ => {
                    self.error("K1004", name, "unknown method on Task");
                    None
                }
            },
            Some(Type::List(i) | Type::Array(i, _)) => {
                if matches!(recv_ty, Some(Type::Array(..)))
                    && matches!(method, "push" | "pop" | "clear" | "insert" | "remove")
                {
                    self.error("K1102", name, "an Array has fixed length");
                    return None;
                }
                let elem = self.facts.layouts[i].fields[0].ty;
                match method {
                    "push" => {
                        check_mutable_receiver(self);
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(elem);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Unit)
                    }
                    "pop" => {
                        check_mutable_receiver(self);
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(self.application(elem, None, name))
                    }
                    "clear" => {
                        check_mutable_receiver(self);
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Unit)
                    }
                    "insert" => {
                        check_mutable_receiver(self);
                        require_arity(self, 2);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = match idx {
                                0 => Some(Type::Int),
                                1 => Some(elem),
                                _ => None,
                            };
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Unit)
                    }
                    "remove" => {
                        check_mutable_receiver(self);
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(Type::Int);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(elem)
                    }
                    "len" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Int)
                    }
                    "is_empty" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Bool)
                    }
                    "get" => {
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(Type::Int);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(self.application(elem, None, name))
                    }
                    "contains" => {
                        require_arity(self, 1);
                        if !matches!(elem, Type::Int | Type::Float | Type::Bool | Type::Str) {
                            self.error(
                                "K1001",
                                name,
                                "contains requires int, f64, bool, or str elements",
                            );
                        }
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(elem);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Bool)
                    }
                    "join" => {
                        require_arity(self, 1);
                        if elem != Type::Str {
                            self.error("K1001", name, "join requires List<str>");
                        }
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(Type::Str);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Str)
                    }
                    _ => {
                        self.error("K1102", name, "unknown method on List");
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        None
                    }
                }
            }
            Some(Type::Bytes) => match method {
                "len" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Int)
                }
                "is_empty" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Bool)
                }
                "get" => {
                    require_arity(self, 1);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx == 0).then_some(Type::Int);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(self.application(Type::Int, None, name))
                }
                "slice" => {
                    require_arity(self, 2);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx < 2).then_some(Type::Int);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(Type::Bytes)
                }
                "concat" => {
                    require_arity(self, 1);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx == 0).then_some(Type::Bytes);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(Type::Bytes)
                }
                "to_utf8" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    let err = self.io_error_type(name);
                    Some(self.application(Type::Str, Some(err), name))
                }
                "to_list" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(self.list_type(Type::Int, name))
                }
                _ => {
                    self.error("K1107", name, "unknown Bytes method");
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    None
                }
            },
            Some(Type::Str) => match method {
                "len" | "byte_len" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Int)
                }
                "is_empty" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Bool)
                }
                "to_bytes" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Bytes)
                }
                "trim" | "trim_start" | "trim_end" | "to_upper" | "to_lower" => {
                    require_arity(self, 0);
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    Some(Type::Str)
                }
                "repeat" => {
                    require_arity(self, 1);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx == 0).then_some(Type::Int);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(Type::Str)
                }
                "find" => {
                    require_arity(self, 1);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx == 0).then_some(Type::Str);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(self.application(Type::Int, None, name))
                }
                "substring" => {
                    require_arity(self, 2);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx < 2).then_some(Type::Int);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(Type::Str)
                }
                "contains" | "starts_with" | "ends_with" => {
                    require_arity(self, 1);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx == 0).then_some(Type::Str);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(Type::Bool)
                }
                "split" => {
                    require_arity(self, 1);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx == 0).then_some(Type::Str);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(self.list_type(Type::Str, name))
                }
                "replace" => {
                    require_arity(self, 2);
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = (idx < 2).then_some(Type::Str);
                        let ty = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, ty);
                        }
                    }
                    Some(Type::Str)
                }
                _ => {
                    self.error("K1102", name, "unknown method on str");
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    None
                }
            },
            Some(Type::Map(i)) => {
                let kty = self.facts.layouts[i].fields[0].ty;
                let vty = self.facts.layouts[i].fields[1].ty;
                match method {
                    "insert" => {
                        check_mutable_receiver(self);
                        require_arity(self, 2);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = match idx {
                                0 => Some(kty),
                                1 => Some(vty),
                                _ => None,
                            };
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Unit)
                    }
                    "get" => {
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(kty);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(self.application(vty, None, name))
                    }
                    "remove" => {
                        check_mutable_receiver(self);
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(kty);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(self.application(vty, None, name))
                    }
                    "contains" => {
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(kty);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Bool)
                    }
                    "len" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Int)
                    }
                    "is_empty" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Bool)
                    }
                    "clear" => {
                        check_mutable_receiver(self);
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Unit)
                    }
                    "keys" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(self.list_type(kty, name))
                    }
                    _ => {
                        self.error("K1102", name, "unknown method on Map");
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        None
                    }
                }
            }
            Some(Type::Set(i)) => {
                let ety = self.facts.layouts[i].fields[0].ty;
                match method {
                    "insert" | "remove" => {
                        check_mutable_receiver(self);
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(ety);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Bool)
                    }
                    "contains" => {
                        require_arity(self, 1);
                        for (idx, &arg) in args.iter().enumerate() {
                            let exp = (idx == 0).then_some(ety);
                            let ty = self.expr(arg, exp, Position::Ordinary);
                            if let Some(exp) = exp {
                                self.require(ast.nodes[arg].span, exp, ty);
                            }
                        }
                        Some(Type::Bool)
                    }
                    "len" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Int)
                    }
                    "is_empty" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Bool)
                    }
                    "clear" => {
                        check_mutable_receiver(self);
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(Type::Unit)
                    }
                    "to_list" => {
                        require_arity(self, 0);
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        Some(self.list_type(ety, name))
                    }
                    _ => {
                        self.error("K1102", name, "unknown method on Set");
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        None
                    }
                }
            }
            Some(Type::Struct(layout_idx) | Type::Enum(layout_idx)) => {
                if let Some(&mid) = self
                    .facts
                    .impl_methods
                    .get(&(layout_idx, method.to_string()))
                {
                    let has_self = self
                        .facts
                        .method_has_self
                        .get(&mid)
                        .copied()
                        .unwrap_or(false);
                    if !has_self {
                        self.error(
                            "K1102",
                            name,
                            "associated function must be called on the type, not a value",
                        );
                        for &arg in args {
                            self.expr(arg, None, Position::Ordinary);
                        }
                        return None;
                    }
                    let Syntax::Function {
                        type_params,
                        name: mname,
                        params,
                        ..
                    } = &ast.nodes[mid].syntax
                    else {
                        unreachable!()
                    };
                    if ast.module(ast.nodes[mid].span.start) != self.module
                        && !ast.public.contains(&mname.start)
                    {
                        self.error("K1107", name, "method is private");
                    }
                    let rest = &params[1..];
                    if !type_params.is_empty() {
                        self.facts.method_calls.insert(id, mid);
                        return self.check_generic_call(
                            id,
                            name,
                            mid,
                            type_params,
                            rest,
                            &[],
                            args,
                            expected,
                        );
                    }
                    require_arity(self, rest.len());
                    for (idx, &arg) in args.iter().enumerate() {
                        let exp = rest.get(idx).and_then(|&p| self.facts.types[p]);
                        let got = self.expr(arg, exp, Position::Ordinary);
                        if let Some(exp) = exp {
                            self.require(ast.nodes[arg].span, exp, got);
                        }
                        self.diverges[id] |= self.diverges[arg];
                    }
                    self.facts.method_calls.insert(id, mid);
                    self.facts.types[mid]
                } else {
                    self.error("K1102", name, "no such method on this type");
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                    None
                }
            }
            Some(_) => {
                self.error("K1102", name, "no such method on this type");
                for &arg in args {
                    self.expr(arg, None, Position::Ordinary);
                }
                None
            }
            None => {
                for &arg in args {
                    self.expr(arg, None, Position::Ordinary);
                }
                None
            }
        }
    }

    fn check_guard(&mut self, guard: Option<NodeId>) {
        if let Some(condition) = guard {
            let ty = self.expr(condition, Some(Type::Bool), Position::Ordinary);
            let span = self.ast.nodes[condition].span;
            self.require(span, Type::Bool, ty);
            if self.diverges[condition] {
                self.error("K1105", span, "match guard must produce a boolean");
            }
        }
    }

    fn check_match(
        &mut self,
        id: NodeId,
        input: NodeId,
        arms: &[NodeId],
        position: Position,
        expected: Option<Type>,
    ) -> Option<Type> {
        let ast = self.ast;
        // Coverage and lexical scope do not depend on knowing the payload type.
        let input_type = self.expr(input, None, Position::Ordinary);
        if let Some(Type::Enum(enum_idx)) = input_type {
            return self.match_enum(id, input, enum_idx, arms, position, expected);
        }
        let mut family = match input_type {
            Some(Type::Option(_)) => Some(LayoutKind::Option),
            Some(Type::Result(_)) => Some(LayoutKind::Result),
            Some(_) => {
                self.error(
                    "K1001",
                    ast.nodes[input].span,
                    "expected an Option, Result, or enum to match",
                );
                None
            }
            None => None,
        };
        let known = family.is_some();
        self.diverges[id] = self.diverges[input];
        let mut seen = [None; 2];
        let mut result = expected;
        let mut continues = false;
        for &arm in arms {
            if self.reports.stopped() {
                return None;
            }
            let Syntax::Arm {
                qualifier,
                pattern,
                synthetic,
                guard,
                binding,
                body,
                ..
            } = ast.nodes[arm].syntax
            else {
                unreachable!("parsed arm")
            };
            let pat_name = synthetic.unwrap_or_else(|| self.slice(pattern));
            let variant = if qualifier.is_some() {
                None
            } else {
                match (pat_name, binding) {
                    ("Some", Some(_)) => Some((LayoutKind::Option, 1)),
                    ("None", None) => Some((LayoutKind::Option, 0)),
                    ("Ok", Some(_)) => Some((LayoutKind::Result, 0)),
                    ("Err", Some(_)) => Some((LayoutKind::Result, 1)),
                    _ => None,
                }
            };
            let tag = match variant {
                Some((kind, tag)) if *family.get_or_insert(kind) == kind => Some(tag),
                _ => {
                    self.error("K1105", pattern, "invalid pattern for this match");
                    None
                }
            };
            if let Some(tag) = tag {
                if let Some(first) = seen[tag] {
                    let mut d = Diagnostic::error("K1105", pattern, "duplicate match arm");
                    d.related = Some((first, "first matched here"));
                    self.reports.push(d);
                } else if guard.is_none() {
                    seen[tag] = Some(pattern);
                }
            }
            let mark = self.locals.len();
            if synthetic.is_none()
                && let Some(name) = binding
                && self.slice(name) != "_"
            {
                self.facts.types[arm] = match (input_type, tag) {
                    (Some(Type::Option(i)), Some(1)) => Some(self.facts.layouts[i].fields[0].ty),
                    (Some(Type::Result(i)), Some(j)) => Some(self.facts.layouts[i].fields[j].ty),
                    _ => None,
                };
                self.declare(name, arm, true);
            }
            self.arm_depth += 1;
            self.check_guard(guard);
            let (returns, actual) = if matches!(ast.nodes[body].syntax, Syntax::Block(_)) {
                (self.block(body), Some(Type::Unit))
            } else {
                let actual = self.expr(body, expected, Position::Arm);
                (self.diverges[body], actual)
            };
            self.arm_depth -= 1;
            self.leave(mark);
            if !returns {
                continues = true;
                if let Some(t) = result {
                    self.require(ast.nodes[body].span, t, actual);
                } else {
                    result = actual;
                }
            }
        }
        let span = ast.nodes[id].span;
        if seen.contains(&None) {
            self.error(
                "K1105",
                span,
                if family == Some(LayoutKind::Result) {
                    "match requires both Ok and Err"
                } else {
                    "match requires both Some and None"
                },
            );
            return None;
        }
        self.diverges[id] |= !continues;
        // The input already has a diagnostic. Do not infer a usable result
        // from an invalid match or report a second missing-context error.
        if !known {
            return None;
        }
        if !continues && expected.is_none() && !matches!(position, Position::Arm) {
            self.error("K1104", span, "returning match requires an expected type");
        }
        result
    }

    fn match_enum(
        &mut self,
        id: NodeId,
        input: NodeId,
        enum_idx: usize,
        arms: &[NodeId],
        position: Position,
        expected: Option<Type>,
    ) -> Option<Type> {
        let ast = self.ast;
        self.diverges[id] = self.diverges[input];
        let variant_count = self.facts.layouts[enum_idx].fields.len();
        let mut seen = vec![None; variant_count];
        let mut wildcard_seen: Option<Span> = None;
        let mut result = expected;
        let mut continues = false;
        for &arm in arms {
            if self.reports.stopped() {
                return None;
            }
            let Syntax::Arm {
                qualifier,
                pattern,
                synthetic,
                guard,
                bindings,
                body,
                ..
            } = &ast.nodes[arm].syntax
            else {
                unreachable!("parsed arm")
            };
            let pat_name = synthetic.unwrap_or_else(|| self.slice(*pattern));
            let is_wildcard = qualifier.is_none() && pat_name == "_" && bindings.is_empty();
            let mut matched_tag: Option<usize> = None;
            if !is_wildcard && wildcard_seen.is_some() {
                self.error("K1105", *pattern, "unreachable arm after wildcard");
            }
            if is_wildcard {
                if guard.is_some() && seen.iter().all(Option::is_some) {
                    self.error("K1105", *pattern, "all variants are already covered");
                }
                if let Some(first) = wildcard_seen {
                    let mut d = Diagnostic::error("K1105", *pattern, "duplicate wildcard arm");
                    d.related = Some((first, "first matched here"));
                    self.reports.push(d);
                } else if guard.is_none() {
                    wildcard_seen = Some(*pattern);
                }
            } else {
                if let Some(q) = qualifier {
                    let qname = self.slice(*q);
                    let valid_q = match self.visible[self.module].get(qname) {
                        Some(&Symbol::Declaration(target)) => {
                            self.facts.types[target] == Some(Type::Enum(enum_idx))
                                || self.layout_decl.get(&enum_idx) == Some(&target)
                        }
                        _ => false,
                    };
                    if !valid_q {
                        self.error("K1105", *q, "pattern enum type does not match scrutinee");
                    }
                }
                let vname = self.slice(*pattern);
                let found = self.facts.layouts[enum_idx]
                    .fields
                    .iter()
                    .position(|f| self.slice(f.name) == vname);
                if let Some(vidx) = found {
                    let arity = self.facts.enum_arities[&enum_idx][vidx];
                    if bindings.len() != arity {
                        self.reports.push(Diagnostic::error(
                            "K1105",
                            *pattern,
                            format!("variant expects {arity} bindings, found {}", bindings.len()),
                        ));
                    }
                    if let Some(first) = seen[vidx] {
                        let mut d = Diagnostic::error("K1105", *pattern, "duplicate match arm");
                        d.related = Some((first, "first matched here"));
                        self.reports.push(d);
                    } else if guard.is_none() {
                        seen[vidx] = Some(*pattern);
                    }
                    self.facts.enum_tags.insert(arm, vidx);
                    matched_tag = Some(vidx);
                } else {
                    self.error("K1105", *pattern, "unknown enum variant in match");
                }
            }
            let mark = self.locals.len();
            if let Some(vidx) = matched_tag {
                let arity = self.facts.enum_arities[&enum_idx][vidx];
                let payload_ty = self.facts.layouts[enum_idx].fields[vidx].ty;
                let bind_types: Vec<Type> = if arity == 0 {
                    vec![]
                } else if arity == 1 {
                    vec![payload_ty]
                } else if let Type::Tuple(ti) = payload_ty {
                    self.facts.layouts[ti].fields.iter().map(|f| f.ty).collect()
                } else {
                    vec![payload_ty]
                };
                for (&bid, &bty) in bindings.iter().zip(&bind_types) {
                    let Syntax::TupleBind { name, .. } = ast.nodes[bid].syntax else {
                        continue;
                    };
                    self.facts.types[bid] = Some(bty);
                    if self.slice(name) != "_" {
                        self.declare(name, bid, true);
                    }
                }
            }
            self.arm_depth += 1;
            self.check_guard(*guard);
            let (returns, actual) = if matches!(ast.nodes[*body].syntax, Syntax::Block(_)) {
                (self.block(*body), Some(Type::Unit))
            } else {
                let actual = self.expr(*body, expected, Position::Arm);
                (self.diverges[*body], actual)
            };
            self.arm_depth -= 1;
            self.leave(mark);
            if !returns {
                continues = true;
                if let Some(t) = result {
                    self.require(ast.nodes[*body].span, t, actual);
                } else {
                    result = actual;
                }
            }
        }
        let span = ast.nodes[id].span;
        if wildcard_seen.is_none() && seen.iter().any(Option::is_none) {
            self.error("K1105", span, "non-exhaustive match on enum");
            return None;
        }
        self.diverges[id] |= !continues;
        if !continues && expected.is_none() && !matches!(position, Position::Arm) {
            self.error("K1104", span, "returning match requires an expected type");
        }
        result
    }

    fn propagate(&mut self, input: NodeId, question: Span, expected: Option<Type>) -> Option<Type> {
        let error = match self.result {
            Type::Result(i) => Some(self.facts.layouts[i].fields[1].ty),
            _ => {
                self.error(
                    "K1106",
                    question,
                    "'?' requires a Result-returning function",
                );
                None
            }
        };
        let context = expected
            .zip(error)
            .map(|(ok, e)| self.application(ok, Some(e), question));
        let actual = self.expr(input, context, Position::Ordinary)?;
        let Type::Result(i) = actual else {
            if error.is_some() {
                self.error("K1106", question, "'?' requires a Result operand");
            }
            return None;
        };
        let fields = &self.facts.layouts[i].fields;
        let ok = fields[0].ty;
        if let Some(e) = error
            && fields[1].ty != e
        {
            self.error(
                "K1106",
                question,
                "propagated error type differs from the function error type",
            );
        }
        Some(ok)
    }

    fn result_constructor(
        &mut self,
        id: NodeId,
        name: Span,
        args: &[NodeId],
        expected: Option<Type>,
    ) -> Option<Type> {
        if args.len() != 1 {
            self.error("K1103", name, "Ok and Err require one argument");
            for &arg in args {
                self.expr(arg, None, Position::Ordinary);
            }
            return None;
        }
        let err = self.slice(name) == "Err";
        self.facts.resolutions[id] = Some(if err {
            Symbol::ErrConstructor
        } else {
            Symbol::OkConstructor
        });
        let payload = if let Some(Type::Result(i)) = expected {
            Some(self.facts.layouts[i].fields[usize::from(err)].ty)
        } else {
            self.error("K1104", name, "Ok and Err require an expected Result type");
            None
        };
        let actual = self.expr(args[0], payload, Position::Ordinary);
        if let Some(ty) = payload {
            self.require(self.ast.nodes[args[0]].span, ty, actual);
            expected
        } else {
            None
        }
    }

    fn expr(&mut self, id: NodeId, expected: Option<Type>, position: Position) -> Option<Type> {
        if self.reports.stopped() {
            return None;
        }
        let ast = self.ast;
        let node = &ast.nodes[id];
        let ty = match &node.syntax {
            Syntax::Unit => Some(Type::Unit),
            Syntax::Propagate { input, question } => self.propagate(*input, *question, expected),
            Syntax::Name if matches!(self.slice(node.span), "Ok" | "Err") => {
                self.error("K1103", node.span, "Ok and Err require one argument");
                None
            }
            Syntax::Construct { name, fields, .. } if matches!(self.slice(*name), "Ok" | "Err") => {
                self.error("K1103", *name, "expected one positional argument");
                for &(_, arg) in fields {
                    self.expr(arg, None, Position::Ordinary);
                }
                None
            }
            Syntax::Call { name, args, .. } if matches!(self.slice(*name), "Ok" | "Err") => {
                self.result_constructor(id, *name, args, expected)
            }
            Syntax::Construct { name, .. } if matches!(self.slice(*name), "Some" | "None") => {
                self.error("K1103", *name, "use Some(value) or None");
                None
            }
            Syntax::Construct {
                name,
                type_args,
                fields,
            } => {
                self.resolve(id, *name)?;
                self.construct(id, *name, type_args, fields, expected)
            }
            Syntax::Project { base, field } => {
                if ast.nodes[*base].syntax == Syntax::Name
                    && let Some(&Symbol::Declaration(target)) =
                        self.visible[self.module].get(self.slice(ast.nodes[*base].span))
                    && let Syntax::Enum { type_params, .. } = &ast.nodes[target].syntax
                    && let Some(Type::Enum(tmpl_idx)) = self.facts.types[target]
                {
                    let layout_idx = if !type_params.is_empty() {
                        if let Some(Type::Enum(exp_idx)) = expected
                            && self.layout_decl.get(&exp_idx) == Some(&target)
                        {
                            exp_idx
                        } else {
                            self.error(
                                "K1103",
                                *field,
                                "generic enum variant requires an expected type",
                            );
                            return None;
                        }
                    } else {
                        tmpl_idx
                    };
                    self.facts.resolutions[*base] = Some(Symbol::Declaration(target));
                    let vname = self.slice(*field);
                    let found = self.facts.layouts[layout_idx]
                        .fields
                        .iter()
                        .position(|f| self.slice(f.name) == vname);
                    if let Some(vidx) = found {
                        let arity = self.facts.enum_arities[&layout_idx][vidx];
                        if arity != 0 {
                            self.error("K1006", *field, "enum variant requires payload arguments");
                        }
                        self.facts.enum_tags.insert(id, vidx);
                        Some(Type::Enum(layout_idx))
                    } else {
                        self.error("K1102", *field, "unknown enum variant");
                        None
                    }
                } else {
                    self.expr(*base, None, Position::Ordinary)
                        .and_then(|ty| self.field(ty, *field))
                        .map(|(index, ty)| {
                            self.facts.projections.insert(id, index);
                            ty
                        })
                }
            }
            Syntax::Tuple(elems) => {
                let expected_fields = match expected {
                    Some(Type::Tuple(i)) => Some(
                        self.facts.layouts[i]
                            .fields
                            .iter()
                            .map(|f| f.ty)
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                };
                let mut types = Vec::with_capacity(elems.len());
                let mut ok = true;
                for (idx, &elem) in elems.iter().enumerate() {
                    if self.reports.stopped() {
                        return None;
                    }
                    let exp = expected_fields.as_ref().and_then(|f| f.get(idx).copied());
                    let ty = self.expr(elem, exp, Position::Ordinary);
                    self.diverges[id] |= self.diverges[elem];
                    if let Some(t) = ty {
                        types.push(t);
                    } else {
                        ok = false;
                    }
                }
                if ok {
                    Some(self.tuple_type(types, node.span))
                } else {
                    None
                }
            }
            Syntax::TupleProject { base, index } => {
                let base_ty = self.expr(*base, None, Position::Ordinary)?;
                let Type::Tuple(i) = base_ty else {
                    self.error("K1102", *index, "numeric projection requires a tuple");
                    return None;
                };
                let Ok(idx) = self.slice(*index).parse::<usize>() else {
                    self.error("K1102", *index, "invalid tuple index");
                    return None;
                };
                let Some(field) = self.facts.layouts[i].fields.get(idx) else {
                    self.error("K1102", *index, "tuple index out of bounds");
                    return None;
                };
                self.facts.projections.insert(id, idx);
                Some(field.ty)
            }
            Syntax::List(elems) => {
                let length = if let Some(Type::Array(_, n)) = expected {
                    if elems.len() != n {
                        self.reports.push(Diagnostic::error(
                            "K1001",
                            node.span,
                            format!("expected {n} array elements, found {}", elems.len()),
                        ));
                    }
                    Some(n)
                } else {
                    None
                };
                let expected_elem = match expected {
                    Some(Type::List(i) | Type::Array(i, _)) => {
                        Some(self.facts.layouts[i].fields[0].ty)
                    }
                    _ => None,
                }
                .filter(|t| !matches!(t, Type::Param(_)));
                if elems.is_empty() {
                    if expected_elem.is_some() {
                        expected
                    } else {
                        self.error(
                            "K1104",
                            node.span,
                            "empty list requires an expected List<T> type",
                        );
                        None
                    }
                } else {
                    let mut elem_ty = expected_elem;
                    for &elem in elems {
                        if self.reports.stopped() {
                            return None;
                        }
                        let ty = self.expr(elem, elem_ty, Position::Ordinary);
                        self.diverges[id] |= self.diverges[elem];
                        if let Some(exp) = elem_ty {
                            self.require(ast.nodes[elem].span, exp, ty);
                        } else if let Some(t) = ty {
                            elem_ty = Some(t);
                        }
                    }
                    elem_ty.map(|t| match length {
                        Some(n) => self.array_type(t, n, node.span),
                        None => self.list_type(t, node.span),
                    })
                }
            }
            Syntax::Index { base, index } => {
                let base_ty = self.expr(*base, None, Position::Ordinary);
                let idx_ty = self.expr(*index, Some(Type::Int), Position::Ordinary);
                self.require(ast.nodes[*index].span, Type::Int, idx_ty);
                self.diverges[id] = self.diverges[*base] || self.diverges[*index];
                match base_ty {
                    Some(Type::List(i) | Type::Array(i, _)) => {
                        Some(self.facts.layouts[i].fields[0].ty)
                    }
                    Some(Type::Bytes) => Some(Type::Int),
                    Some(_) => {
                        self.error(
                            "K1001",
                            ast.nodes[*base].span,
                            "indexing requires a List or Bytes",
                        );
                        None
                    }
                    None => None,
                }
            }
            Syntax::MethodCall {
                receiver,
                name,
                args,
            } => self.check_method_call(id, *receiver, *name, args, expected),
            Syntax::Integer => {
                // Only grouping may carry the extra magnitude through a unary minus.
                let max = (i64::MAX as u64)
                    .saturating_add(u64::from(matches!(position, Position::Negated)));
                let magnitude = self.slice(node.span).bytes().try_fold(0u64, |n, d| {
                    n.checked_mul(10)?.checked_add(u64::from(d - b'0'))
                });
                if magnitude.is_none_or(|n| n > max) {
                    self.error(
                        "K1007",
                        node.span,
                        "integer literal exceeds the signed 64-bit range",
                    );
                    None
                } else {
                    Some(Type::Int)
                }
            }
            Syntax::Float => match self.slice(node.span).parse::<f64>() {
                Ok(v) if v.is_finite() => Some(Type::Float),
                _ => {
                    self.error(
                        "K1007",
                        node.span,
                        "float literal exceeds IEEE 754 f64 range",
                    );
                    None
                }
            },
            Syntax::Boolean(_) => Some(Type::Bool),
            Syntax::String => Some(Type::Str),
            Syntax::FString(parts) => {
                for part in parts {
                    if self.reports.stopped() {
                        break;
                    }
                    if let crate::parser::FPart::Expr(expr_id) = part {
                        let ty = self.expr(*expr_id, None, Position::Ordinary);
                        self.diverges[id] |= self.diverges[*expr_id];
                        if let Some(actual) = ty
                            && !matches!(actual, Type::Str | Type::Int | Type::Float | Type::Bool)
                        {
                            self.reports.push(Diagnostic::error(
                                "K1001",
                                self.ast.nodes[*expr_id].span,
                                format!(
                                    "expected str, int, f64, or bool, found {}",
                                    self.type_name(actual)
                                ),
                            ));
                        }
                    }
                }
                Some(Type::Str)
            }
            Syntax::Match { input, arms } => self.check_match(id, *input, arms, position, expected),
            Syntax::Name if self.slice(node.span) == "None" => {
                self.facts.resolutions[id] = Some(Symbol::NoneConstructor);
                if !matches!(expected, Some(Type::Option(_))) {
                    self.error("K1104", node.span, "None requires an expected Option type");
                    None
                } else {
                    expected
                }
            }
            Syntax::Name if self.slice(node.span) == "Some" => {
                self.error("K1103", node.span, "Some requires one argument");
                None
            }
            Syntax::Call { name, args, .. } if matches!(self.slice(*name), "Some" | "None") => {
                if args.len() != 1 || self.slice(*name) != "Some" {
                    self.error("K1103", *name, "use Some(value) or None");
                    None
                } else {
                    self.facts.resolutions[id] = Some(Symbol::SomeConstructor);
                    let payload = if let Some(Type::Option(i)) = expected {
                        Some(self.facts.layouts[i].fields[0].ty)
                    } else {
                        None
                    };
                    self.expr(args[0], payload, Position::Ordinary)
                        .map(|t| self.application(t, None, node.span))
                }
            }
            Syntax::Name => match self.resolve(id, node.span) {
                Some(Symbol::MathConst(_)) => Some(Type::Float),
                Some(Symbol::Declaration(target))
                    if matches!(
                        self.ast.nodes[target].syntax,
                        Syntax::Arm { .. }
                            | Syntax::Parameter { .. }
                            | Syntax::LambdaParam { .. }
                            | Syntax::Binding { .. }
                            | Syntax::LetElse { .. }
                            | Syntax::TupleBind { .. }
                            | Syntax::For { .. }
                            | Syntax::ForIn { .. }
                            | Syntax::Const { .. }
                    ) =>
                {
                    self.facts.types[target]
                }
                Some(Symbol::Declaration(target))
                    if matches!(self.ast.nodes[target].syntax, Syntax::Function { .. }) =>
                {
                    if let Syntax::Function {
                        type_params,
                        params,
                        ..
                    } = &self.ast.nodes[target].syntax
                    {
                        if !type_params.is_empty() {
                            self.error(
                                "K1004",
                                node.span,
                                "generic function cannot be used directly as a function value",
                            );
                            None
                        } else {
                            let mut param_tys = Vec::with_capacity(params.len());
                            for &p in params {
                                param_tys.push(self.facts.types[p].unwrap_or(Type::Unit));
                            }
                            let ret_ty = self.facts.types[target].unwrap_or(Type::Unit);
                            Some(self.fn_type(param_tys, ret_ty, node.span))
                        }
                    } else {
                        None
                    }
                }
                Some(_) => {
                    self.error("K1004", node.span, "expected a variable");
                    None
                }
                None => None,
            },
            Syntax::Group(inner) => self.expr(*inner, expected, position),
            Syntax::Lambda {
                is_async,
                params,
                result,
                body,
            } => {
                let expected_sig = match expected {
                    Some(Type::Fn(sig_idx)) => Some(
                        self.facts.layouts[sig_idx]
                            .fields
                            .iter()
                            .map(|f| f.ty)
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                };
                let mut param_tys = Vec::with_capacity(params.len());
                for (idx, &pid) in params.iter().enumerate() {
                    let Syntax::LambdaParam { name: pname, ty } = ast.nodes[pid].syntax else {
                        unreachable!()
                    };
                    let pty = if let Some(ty_node) = ty {
                        self.annotation(ty_node)
                    } else if let Some(ref sig) = expected_sig
                        && let Some(&inferred) = sig.get(idx + 1)
                    {
                        inferred
                    } else {
                        self.error(
                            "K1001",
                            pname,
                            "cannot infer parameter type for anonymous function; add an explicit type annotation",
                        );
                        Type::Unit
                    };
                    self.facts.types[pid] = Some(pty);
                    param_tys.push(pty);
                }
                let ret_ty = if let Some(ret_node) = result {
                    self.annotation(*ret_node)
                } else if let Some(ref sig) = expected_sig {
                    match sig[0] {
                        Type::Task(i) if *is_async => self.facts.layouts[i].fields[0].ty,
                        _ if *is_async => Type::Unit,
                        t => t,
                    }
                } else {
                    Type::Unit
                };

                // Resolve captures in the enclosing lexical scope.
                let saved_result = self.result;
                let saved_in_async = self.in_async;
                let saved_arm_depth = self.arm_depth;
                let saved_loop_depth = self.loop_depth;
                let saved_loop_breaks = std::mem::take(&mut self.loop_breaks);
                let saved_locals = std::mem::take(&mut self.locals);
                let saved_visible = self.visible[self.module].clone();
                self.lambda_scopes
                    .push((std::collections::BTreeSet::new(), Vec::new()));

                self.result = ret_ty;
                self.in_async = *is_async;
                self.arm_depth = 0;
                self.loop_depth = 0;
                for &pid in params {
                    let Syntax::LambdaParam { name: pname, .. } = ast.nodes[pid].syntax else {
                        unreachable!()
                    };
                    self.declare(pname, pid, true);
                }
                if !self.block(*body) && ret_ty != Type::Unit {
                    self.error(
                        "K1009",
                        node.span,
                        "anonymous function may finish without returning a value",
                    );
                }
                self.leave(0);

                let (_, captures) = self.lambda_scopes.pop().unwrap();
                self.facts.lambda_captures.insert(id, captures);

                // Restore outer function state.
                self.visible[self.module] = saved_visible;
                self.locals = saved_locals;
                self.loop_breaks = saved_loop_breaks;
                self.loop_depth = saved_loop_depth;
                self.arm_depth = saved_arm_depth;
                self.in_async = saved_in_async;
                self.result = saved_result;

                let key = (id, self.active_mono);
                self.facts.lambda_indices.entry(key).or_insert_with(|| {
                    let index = self.facts.lambdas.len();
                    self.facts.lambdas.push(key);
                    index
                });
                let output = if *is_async {
                    self.task_type(ret_ty, node.span)
                } else {
                    ret_ty
                };
                Some(self.fn_type(param_tys, output, node.span))
            }
            Syntax::Call {
                name,
                type_args,
                args,
            } if self.slice(*name) == "Map" => {
                if !args.is_empty() {
                    self.error("K1006", *name, "Map() takes no arguments");
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                }
                if type_args.len() == 2 {
                    let k = self.annotation(type_args[0]);
                    let v = self.annotation(type_args[1]);
                    Some(self.map_type(k, v, *name))
                } else if type_args.is_empty() {
                    if let Some(Type::Map(i)) = expected {
                        Some(Type::Map(i))
                    } else {
                        self.error(
                            "K1103",
                            *name,
                            "Map() requires type arguments Map<K, V>() or type annotation",
                        );
                        None
                    }
                } else {
                    self.error("K1103", *name, "Map requires two type arguments");
                    None
                }
            }
            Syntax::Call {
                name,
                type_args,
                args,
            } if self.slice(*name) == "Set" => {
                if !args.is_empty() {
                    self.error("K1006", *name, "Set() takes no arguments");
                    for &arg in args {
                        self.expr(arg, None, Position::Ordinary);
                    }
                }
                if type_args.len() == 1 {
                    let e = self.annotation(type_args[0]);
                    Some(self.set_type(e, *name))
                } else if type_args.is_empty() {
                    if let Some(Type::Set(i)) = expected {
                        Some(Type::Set(i))
                    } else {
                        self.error(
                            "K1103",
                            *name,
                            "Set() requires type argument Set<T>() or type annotation",
                        );
                        None
                    }
                } else {
                    self.error("K1103", *name, "Set requires one type argument");
                    None
                }
            }
            Syntax::Call {
                name,
                type_args,
                args,
            } => self.call(id, *name, type_args, args, expected),
            Syntax::IfExpr {
                condition,
                then_expr,
                else_expr,
            } => {
                let cond_ty = self.expr(*condition, Some(Type::Bool), Position::Ordinary);
                self.require(ast.nodes[*condition].span, Type::Bool, cond_ty);
                let t_ty = self.expr(*then_expr, expected, Position::Ordinary);
                let e_ty = self.expr(*else_expr, t_ty.or(expected), Position::Ordinary);
                if let Some(want) = t_ty {
                    self.require(ast.nodes[*else_expr].span, want, e_ty);
                }
                t_ty.or(e_ty)
            }
            Syntax::Await(operand) => {
                if !self.in_async {
                    self.error(
                        "K1001",
                        node.span,
                        "'await' is only allowed inside an 'async fn'",
                    );
                }
                let exp_task = expected.map(|t| self.task_type(t, node.span));
                let actual = self.expr(*operand, exp_task, Position::Ordinary);
                match actual {
                    Some(Type::Task(ti)) => Some(self.facts.layouts[ti].fields[0].ty),
                    Some(other) => {
                        self.reports.push(Diagnostic::error(
                            "K1001",
                            ast.nodes[*operand].span,
                            format!("'await' expects a Task<T>, found {}", self.type_name(other)),
                        ));
                        None
                    }
                    None => None,
                }
            }
            Syntax::Unary { op, operand } => {
                if op.kind == Kind::Bang {
                    let actual = self.expr(*operand, Some(Type::Bool), Position::Ordinary);
                    self.require(ast.nodes[*operand].span, Type::Bool, actual);
                    Some(Type::Bool)
                } else {
                    let actual = self.expr(*operand, expected, Position::Negated);
                    match actual {
                        Some(Type::Float) => Some(Type::Float),
                        Some(Type::Int) => Some(Type::Int),
                        Some(_) => {
                            self.require(ast.nodes[*operand].span, Type::Int, actual);
                            Some(Type::Int)
                        }
                        None => None,
                    }
                }
            }
            Syntax::Binary { left, op, right } => {
                let lhs_ctx = match op.kind {
                    Kind::Or | Kind::And => Some(Type::Bool),
                    Kind::Percent => Some(Type::Int),
                    Kind::Minus | Kind::Star | Kind::Slash => {
                        expected.filter(|t| matches!(t, Type::Int | Type::Float))
                    }
                    _ => None,
                };
                let lhs = self.expr(*left, lhs_ctx, Position::Ordinary);
                let rhs_ctx = match op.kind {
                    Kind::Or | Kind::And => Some(Type::Bool),
                    Kind::Percent => Some(Type::Int),
                    _ => lhs.or(lhs_ctx),
                };
                let rhs = self.expr(*right, rhs_ctx, Position::Ordinary);
                let (operand, result) = match op.kind {
                    Kind::Or | Kind::And => (Some(Type::Bool), Some(Type::Bool)),
                    Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge => {
                        if lhs == Some(Type::Float) || rhs == Some(Type::Float) {
                            (Some(Type::Float), Some(Type::Bool))
                        } else {
                            (Some(Type::Int), Some(Type::Bool))
                        }
                    }
                    Kind::Eq | Kind::Ne => {
                        if matches!(lhs, Some(Type::Fn(_))) || matches!(rhs, Some(Type::Fn(_))) {
                            self.error("K1011", op.span, "function values cannot be compared");
                        } else if lhs.and_then(Type::aggregate).is_some()
                            || rhs.and_then(Type::aggregate).is_some()
                        {
                            self.error("K1011", op.span, "aggregate values cannot be compared");
                        } else if lhs == Some(Type::Unit) || rhs == Some(Type::Unit) {
                            self.error("K1011", op.span, "unit values cannot be compared");
                        } else if let Some(expected) = lhs {
                            self.require(ast.nodes[*right].span, expected, rhs);
                        }
                        (None, Some(Type::Bool))
                    }
                    // An unknown operand cannot select an overload.
                    Kind::Plus if lhs.is_none() || rhs.is_none() => {
                        for (child, ty) in [(*left, lhs), (*right, rhs)] {
                            if let Some(ty) = ty
                                && !matches!(ty, Type::Int | Type::Float | Type::Str)
                            {
                                self.error(
                                    "K1001",
                                    ast.nodes[child].span,
                                    "expected int, f64, or str for '+'",
                                );
                            }
                        }
                        (None, None)
                    }
                    Kind::Plus if lhs == Some(Type::Str) => (Some(Type::Str), Some(Type::Str)),
                    Kind::Plus if lhs == Some(Type::Bytes) => {
                        (Some(Type::Bytes), Some(Type::Bytes))
                    }
                    Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash
                        if lhs == Some(Type::Float) =>
                    {
                        (Some(Type::Float), Some(Type::Float))
                    }
                    Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash | Kind::Percent => {
                        (Some(Type::Int), Some(Type::Int))
                    }
                    _ => unreachable!("expected binary operator"),
                };
                if let Some(operand) = operand {
                    self.require(ast.nodes[*left].span, operand, lhs);
                    self.require(ast.nodes[*right].span, operand, rhs);
                }
                result
            }
            _ => unreachable!("expected syntax-checked expression"),
        };
        self.diverges[id] = match &node.syntax {
            Syntax::Match { .. } => self.diverges[id],
            Syntax::IfExpr {
                condition,
                then_expr,
                else_expr,
            } => {
                self.diverges[*condition]
                    || (self.diverges[*then_expr] && self.diverges[*else_expr])
            }
            Syntax::Group(x)
            | Syntax::Await(x)
            | Syntax::Unary { operand: x, .. }
            | Syntax::Propagate { input: x, .. }
            | Syntax::Project { base: x, .. } => self.diverges[*x],
            Syntax::Call { args, .. } => args.iter().any(|&x| self.diverges[x]),
            Syntax::Construct { fields, .. } => fields.iter().any(|&(_, x)| self.diverges[x]),
            Syntax::Binary { left, right, op } => {
                self.diverges[*left]
                    || (!matches!(op.kind, Kind::Or | Kind::And) && self.diverges[*right])
            }
            _ => false,
        };
        self.facts.types[id] = ty;
        ty
    }
}
