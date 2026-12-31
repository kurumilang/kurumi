use crate::{Diagnostic, Span, Type};

pub(crate) const MAX_LAYOUTS: usize = 65_536 - 4; // Four primitive types.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: Span,
    pub builtin_name: Option<&'static str>,
    pub ty: Type,
    pub offset: [usize; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutKind {
    Struct,
    Enum,
    Tuple,
    List,
    Map,
    Set,
    Task,
    Option,
    Result,
    Fn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub kind: LayoutKind,
    pub name: Span,
    pub builtin_name: Option<&'static str>,
    pub fields: Vec<Field>,
    pub width: [usize; 2],
    pub depth: usize,
}

impl Type {
    pub fn aggregate(self) -> Option<(usize, LayoutKind)> {
        match self {
            Self::Struct(i) => Some((i, LayoutKind::Struct)),
            Self::Enum(i) => Some((i, LayoutKind::Enum)),
            Self::Tuple(i) => Some((i, LayoutKind::Tuple)),
            Self::Option(i) => Some((i, LayoutKind::Option)),
            Self::Result(i) => Some((i, LayoutKind::Result)),
            Self::Fn(i) => Some((i, LayoutKind::Fn)),
            _ => None,
        }
    }
    /// Scalar words first, managed words second. Unit has no storage.
    pub fn width(self, layouts: &[Layout]) -> [usize; 2] {
        match self {
            Self::Struct(i)
            | Self::Enum(i)
            | Self::Tuple(i)
            | Self::Option(i)
            | Self::Result(i)
            | Self::Fn(i) => layouts[i].width,
            Self::Int | Self::Float | Self::Bool => [1, 0],
            Self::Str
            | Self::Bytes
            | Self::List(_)
            | Self::Array(_, _)
            | Self::Map(_)
            | Self::Set(_)
            | Self::Task(_) => [0, 1],
            Self::Unit | Self::Param(_) => [0, 0],
        }
    }
}

pub(crate) fn resolve(layouts: &mut [Layout]) -> Result<(), Diagnostic> {
    let mut active = vec![false; layouts.len()];
    for i in 0..layouts.len() {
        visit(i, layouts, &mut active, 0)?;
    }
    Ok(())
}

// A completed layout has positive depth even when it occupies zero words.
// Bound the active path before descending into an untrusted declaration graph.
fn visit(
    i: usize,
    layouts: &mut [Layout],
    active: &mut [bool],
    level: usize,
) -> Result<(), Diagnostic> {
    if layouts[i].kind == LayoutKind::Fn {
        return finish(layouts, i);
    }
    if active[i] {
        return Err(Diagnostic::error(
            "K1101",
            layouts[i].name,
            "recursive struct has no finite layout",
        ));
    }
    if level.saturating_add(layouts[i].depth.max(1)) > 32 {
        return Err(Diagnostic::limit(
            layouts[i].name,
            "aggregate nesting exceeds 32 levels",
        ));
    }
    if layouts[i].depth != 0 {
        return Ok(());
    }
    active[i] = true;
    for j in 0..layouts[i].fields.len() {
        if let Some((child, _)) = layouts[i].fields[j].ty.aggregate() {
            visit(child, layouts, active, level + 1)?;
        }
    }
    active[i] = false;
    finish(layouts, i)
}

// Signatures use postorder resolution. Inferred applications have completed children.
pub(crate) fn finish(layouts: &mut [Layout], i: usize) -> Result<(), Diagnostic> {
    if layouts[i].kind == LayoutKind::Fn {
        layouts[i].width = [1, 1];
        layouts[i].depth = 1;
        return Ok(());
    }
    if matches!(
        layouts[i].kind,
        LayoutKind::List | LayoutKind::Map | LayoutKind::Set | LayoutKind::Task
    ) {
        layouts[i].width = [0, 1];
        layouts[i].depth = 1;
        return Ok(());
    }
    let tagged = matches!(
        layouts[i].kind,
        LayoutKind::Option | LayoutKind::Result | LayoutKind::Enum
    );
    let mut depth = 1;
    let mut width = [usize::from(tagged), 0];
    for j in 0..layouts[i].fields.len() {
        let ty = layouts[i].fields[j].ty;
        if let Some((child, _)) = ty.aggregate() {
            depth = depth.max(layouts[child].depth + 1);
        }
        let [s, m] = ty.width(layouts);
        if tagged {
            layouts[i].fields[j].offset = [1, 0];
            width = [width[0].max(1 + s), width[1].max(m)];
        } else {
            layouts[i].fields[j].offset = width;
            width = [width[0] + s, width[1] + m];
        }
        if width[0] + width[1] > 256 {
            return Err(Diagnostic::limit(
                layouts[i].fields[j].name,
                "aggregate exceeds 256 words",
            ));
        }
    }
    if depth > 32 {
        return Err(Diagnostic::limit(
            layouts[i].name,
            "aggregate nesting exceeds 32 levels",
        ));
    }
    layouts[i].width = width;
    layouts[i].depth = depth;
    Ok(())
}
