use std::range::Range;

use index_vec::IndexVec;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Bytes {
    Const(u32),
    Expr(ByteExprId),
}

index_vec::define_index_type! {
    #[derive(Default)]
    pub struct ByteExprId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ByteExpr {
    SizeOf(SymId),
    AlignOf(SymId),
    AddExprConst(ByteExprId, u32),
    AddExprExpr(ByteExprId, ByteExprId),
    MaxExprConst(ByteExprId, u32),
    MaxExprExpr(ByteExprId, ByteExprId),
    AlignUpConstExpr(u32, ByteExprId),
    AlignUpExprConst(ByteExprId, u32),
    AlignUpExprExpr(ByteExprId, ByteExprId),
}

index_vec::define_index_type! {
    pub struct SymId = u32;
}

#[derive(Debug, Default)]
pub struct ByteExprs {
    pub exprs: IndexVec<ByteExprId, ByteExpr>,
}

impl ByteExprs {
    pub fn clear(&mut self) {
        self.exprs.clear();
    }

    pub fn size_of(&mut self, sym: SymId) -> Bytes {
        Bytes::Expr(self.exprs.push(ByteExpr::SizeOf(sym)))
    }

    pub fn align_of(&mut self, sym: SymId) -> Bytes {
        Bytes::Expr(self.exprs.push(ByteExpr::AlignOf(sym)))
    }

    pub fn sym_layout(&mut self, sym: SymId) -> ByteLayout {
        ByteLayout {
            size: self.size_of(sym),
            align: self.align_of(sym),
        }
    }

    pub fn add(&mut self, a: Bytes, b: Bytes) -> Bytes {
        match (a, b) {
            (Bytes::Const(a), Bytes::Const(b)) => Bytes::Const(a + b),
            (Bytes::Const(0), x) | (x, Bytes::Const(0)) => x,
            (Bytes::Expr(e), Bytes::Const(c)) | (Bytes::Const(c), Bytes::Expr(e)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::AddExprConst(e, c)))
            }
            (Bytes::Expr(a), Bytes::Expr(b)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::AddExprExpr(a.min(b), a.max(b))))
            }
        }
    }

    pub fn max(&mut self, a: Bytes, b: Bytes) -> Bytes {
        match (a, b) {
            (Bytes::Const(a), Bytes::Const(b)) => Bytes::Const(a.max(b)),
            (Bytes::Const(0), x) | (x, Bytes::Const(0)) => x,
            (Bytes::Expr(e), Bytes::Const(c)) | (Bytes::Const(c), Bytes::Expr(e)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::MaxExprConst(e, c)))
            }
            (Bytes::Expr(a), Bytes::Expr(b)) if a == b => Bytes::Expr(a),
            (Bytes::Expr(a), Bytes::Expr(b)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::MaxExprExpr(a.min(b), a.max(b))))
            }
        }
    }

    pub fn max_align(&mut self, a: Bytes, b: Bytes) -> Bytes {
        match (a, b) {
            (Bytes::Const(a), Bytes::Const(b)) => Bytes::Const(a.max(b)),
            (Bytes::Const(1), x) | (x, Bytes::Const(1)) => x,
            _ => self.max(a, b),
        }
    }

    pub fn align_up(&mut self, size: Bytes, align: Bytes) -> Bytes {
        match (size, align) {
            (Bytes::Const(s), Bytes::Const(a)) => Bytes::Const(s.next_multiple_of(a)),
            (Bytes::Const(0), _) => Bytes::Const(0),
            (x, Bytes::Const(1)) => x,
            (Bytes::Const(s), Bytes::Expr(a)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::AlignUpConstExpr(s, a)))
            }
            (Bytes::Expr(s), Bytes::Const(a)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::AlignUpExprConst(s, a)))
            }
            (Bytes::Expr(s), Bytes::Expr(a)) => {
                Bytes::Expr(self.exprs.push(ByteExpr::AlignUpExprExpr(s, a)))
            }
        }
    }

    pub fn append(&mut self, base: ByteLayout, field: ByteLayout) -> (ByteLayout, Bytes) {
        let offset = self.align_up(base.size, field.align);
        let size = self.add(offset, field.size);
        let align = self.max_align(base.align, field.align);
        (ByteLayout { size, align }, offset)
    }

    pub fn union(&mut self, a: ByteLayout, b: ByteLayout) -> ByteLayout {
        ByteLayout {
            size: self.max(a.size, b.size),
            align: self.max_align(a.align, b.align),
        }
    }

    pub fn pad(&mut self, layout: ByteLayout) -> ByteLayout {
        ByteLayout {
            size: self.align_up(layout.size, layout.align),
            align: layout.align,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EvalBuf {
    start: ByteExprId,
    vals: Vec<u32>,
}

impl EvalBuf {
    pub fn eval(
        &mut self,
        exprs: &ByteExprs,
        range: Range<ByteExprId>,
        mut resolve: impl FnMut(SymId) -> Option<(u32, u32)>,
    ) -> Result<(), SymId> {
        let slice = &exprs.exprs[range];
        self.start = range.start;
        self.vals.clear();
        self.vals.reserve(slice.len());
        for &expr in slice {
            let val = match expr {
                ByteExpr::SizeOf(sym) => resolve(sym).ok_or(sym)?.0,
                ByteExpr::AlignOf(sym) => resolve(sym).ok_or(sym)?.1,
                ByteExpr::AddExprConst(e, c) => self.expr(e) + c,
                ByteExpr::AddExprExpr(a, b) => self.expr(a) + self.expr(b),
                ByteExpr::MaxExprConst(e, c) => self.expr(e).max(c),
                ByteExpr::MaxExprExpr(a, b) => self.expr(a).max(self.expr(b)),
                ByteExpr::AlignUpConstExpr(s, a) => s.next_multiple_of(self.expr(a)),
                ByteExpr::AlignUpExprConst(s, a) => self.expr(s).next_multiple_of(a),
                ByteExpr::AlignUpExprExpr(s, a) => self.expr(s).next_multiple_of(self.expr(a)),
            };
            self.vals.push(val);
        }
        Ok(())
    }

    pub fn bytes(&self, b: Bytes) -> u32 {
        match b {
            Bytes::Const(n) => n,
            Bytes::Expr(id) => self.expr(id),
        }
    }

    pub fn layout(&self, layout: ByteLayout) -> (u32, u32) {
        (self.bytes(layout.size), self.bytes(layout.align))
    }

    fn expr(&self, id: ByteExprId) -> u32 {
        self.vals[(id - self.start).to_usize()]
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ByteLayout {
    pub size: Bytes,
    pub align: Bytes,
}

impl ByteLayout {
    pub const ZERO: Self = Self::new(0, 1);

    pub const fn new(size: u32, align: u32) -> Self {
        assert!(align.is_power_of_two());
        Self {
            size: Bytes::Const(size),
            align: Bytes::Const(align),
        }
    }
}
