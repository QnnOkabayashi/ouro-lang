use index_vec::IndexVec;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Bytes {
    Const(u32),
    Expr(ByteExprId),
}

index_vec::define_index_type! {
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

    pub fn sym_layout(&mut self, sym: SymId) -> Layout {
        Layout {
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

    pub fn append(&mut self, base: Layout, field: Layout) -> (Layout, Bytes) {
        let offset = self.align_up(base.size, field.align);
        let size = self.add(offset, field.size);
        let align = self.max_align(base.align, field.align);
        (Layout { size, align }, offset)
    }

    pub fn union(&mut self, a: Layout, b: Layout) -> Layout {
        Layout {
            size: self.max(a.size, b.size),
            align: self.max_align(a.align, b.align),
        }
    }

    pub fn pad(&mut self, layout: Layout) -> Layout {
        Layout {
            size: self.align_up(layout.size, layout.align),
            align: layout.align,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: Bytes,
    pub align: Bytes,
}

impl Layout {
    pub const ZERO: Self = Self::new(0, 1);

    pub const fn new(size: u32, align: u32) -> Self {
        assert!(align.is_power_of_two());
        Self {
            size: Bytes::Const(size),
            align: Bytes::Const(align),
        }
    }
}
