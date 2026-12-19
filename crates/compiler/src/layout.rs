use crate::{Diagnostic, Span, Type};

pub(crate) const MAX_LAYOUTS: usize = 65_536 - 4; // Four primitive types.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: Span,
    pub ty: Type,
    pub offset: [usize; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub option: bool,
    pub name: Span,
    pub fields: Vec<Field>,
    pub width: [usize; 2],
    pub depth: usize,
}

impl Type {
    /// Scalar words first, managed words second. Unit has no storage.
    pub fn width(self, layouts: &[Layout]) -> [usize; 2] {
        match self {
            Self::Struct(i) | Self::Option(i) => layouts[i].width,
            Self::Int | Self::Bool => [1, 0],
            Self::Str => [0, 1],
            Self::Unit => [0, 0],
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
    let mut depth = 1;
    let mut width = [usize::from(layouts[i].option), 0];
    for j in 0..layouts[i].fields.len() {
        let ty = layouts[i].fields[j].ty;
        if let Type::Struct(child) | Type::Option(child) = ty {
            visit(child, layouts, active, level.saturating_add(1))?;
            depth = depth.max(layouts[child].depth.saturating_add(1));
        }
        layouts[i].fields[j].offset = width;
        let [s, m] = ty.width(layouts);
        // Both the accumulated value and each completed child are bounded by 256.
        width[0] += s;
        width[1] += m;
        if width[0] + width[1] > 256 {
            return Err(Diagnostic::limit(
                layouts[i].fields[j].name,
                "aggregate exceeds 256 words",
            ));
        }
    }
    layouts[i].depth = depth;
    layouts[i].width = width;
    active[i] = false;
    Ok(())
}
