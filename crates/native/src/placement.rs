use kurumi_compiler::{CompileError, Layout, mir::Function};

// One explicit stack allocation. No slot sharing or later offset reassignment.
pub(super) struct Placement {
    offsets: Vec<[usize; 2]>,
    roots: usize,
    words: usize,
}

impl Placement {
    pub fn new(f: &Function, layouts: &[Layout]) -> Result<Self, CompileError> {
        // MIR validation caps the sum at 16,384 words.
        let roots = f.locals.iter().map(|ty| ty.width(layouts)[1]).sum();
        let mut next = [roots, 0];
        let offsets = f
            .locals
            .iter()
            .map(|ty| {
                let start = next;
                let [s, m] = ty.width(layouts);
                next[0] += s;
                next[1] += m;
                start
            })
            .collect();
        let placement = Self {
            offsets,
            roots,
            words: next[0],
        };
        placement.verify(f, layouts)?;
        Ok(placement)
    }

    fn verify(&self, f: &Function, layouts: &[Layout]) -> Result<(), CompileError> {
        let invalid = || CompileError::Internal("invalid native frame placement".into());
        if self.roots > self.words || self.words > 16384 || self.offsets.len() != f.locals.len() {
            return Err(invalid());
        }
        let mut occupied = vec![false; self.words];
        for (ty, offsets) in f.locals.iter().zip(&self.offsets) {
            for (part, n) in ty.width(layouts).into_iter().enumerate() {
                let start = offsets[part];
                let end = start.checked_add(n).ok_or_else(invalid)?;
                if (part == 0 && start < self.roots) || (part == 1 && end > self.roots) {
                    return Err(invalid());
                }
                for word in occupied.get_mut(start..end).ok_or_else(invalid)? {
                    if std::mem::replace(word, true) {
                        return Err(invalid());
                    }
                }
            }
        }
        Ok(())
    }

    pub fn roots(&self) -> usize {
        self.roots
    }
    pub fn bytes(&self) -> u32 {
        (16 + 8 * self.words) as u32
    }
    pub fn offset(&self, local: usize, part: usize) -> i32 {
        (16 + 8 * self.offsets[local][part]) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurumi_compiler::{check, mir};

    #[test]
    fn reject_call_result_overlapping_a_borrowed_input() {
        let p = mir::lower(&check(
            "test",
            br#"
            struct Pair{n:int,s:str}
            fn id(p:Pair)->Pair{return p}
            fn main(){var p=Pair(n:1,s:"s")
                p=id(p)}
        "#,
        ))
        .unwrap();
        let f = &p.functions[p.entry];
        f.root_plan(&p.layouts).unwrap();
        let (dest, input) = f.blocks[0]
            .instructions
            .iter()
            .find_map(|i| match &i.op {
                mir::Op::Call(_, args) => Some((i.dest, args[0])),
                _ => None,
            })
            .unwrap();
        assert_ne!(dest, input);
        for part in 0..2 {
            let mut plan = Placement::new(f, &p.layouts).unwrap();
            plan.offsets[dest][part] = plan.offsets[input][part];
            assert!(matches!(
                plan.verify(f, &p.layouts),
                Err(CompileError::Internal(_))
            ));
            plan.offsets[dest][part] = plan.offsets[input][1 - part];
            assert!(matches!(
                plan.verify(f, &p.layouts),
                Err(CompileError::Internal(_))
            ));
        }
    }

    #[test]
    fn reject_partial_overlap_in_either_range() {
        let p = mir::lower(&check(
            "test",
            b"struct P{a:str,b:str,x:int,y:int} fn f(p:P,q:P){} fn main(){}",
        ))
        .unwrap();
        let f = &p.functions[0];
        for part in 0..2 {
            let mut plan = Placement::new(f, &p.layouts).unwrap();
            plan.offsets[1][part] = plan.offsets[0][part] + 1;
            assert!(plan.verify(f, &p.layouts).is_err());
            plan.offsets[1][part] = usize::MAX;
            assert!(plan.verify(f, &p.layouts).is_err());
        }
    }
}
