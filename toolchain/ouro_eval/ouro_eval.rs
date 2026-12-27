use std::num::NonZero;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub size: u32,
    pub align: NonZero<u32>,
}

impl Layout {
    pub const ZERO: Self = Self::new(0, 1);

    pub const fn new(size: u32, align: u32) -> Self {
        assert!(align.is_power_of_two());
        Self {
            size,
            align: NonZero::new(align).expect("power of two is non-zero"),
        }
    }

    pub fn append(self, field: Self) -> (Self, u32) {
        let offset = self.size.next_multiple_of(field.align.get());
        (
            Self {
                size: offset + field.size,
                align: self.align.max(field.align),
            },
            offset,
        )
    }

    pub fn union(self, variant: Self) -> Self {
        Self {
            size: self.size.max(variant.size),
            align: self.align.max(variant.align),
        }
    }

    pub fn pad(self) -> Self {
        Self {
            size: self.size.next_multiple_of(self.align.get()),
            align: self.align,
        }
    }
}
