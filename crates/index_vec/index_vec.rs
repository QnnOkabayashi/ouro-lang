use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{
    Add, AddAssign, Index, IndexMut, Range, RangeFrom, RangeFull, RangeTo, Sub, SubAssign,
};

pub trait Idx: Copy + Eq {
    fn from_usize(idx: usize) -> Self;
    fn index(self) -> usize;
}

pub struct IndexVec<I, T> {
    raw: Vec<T>,
    _marker: PhantomData<fn(&I)>,
}

impl<I: Idx, T> IndexVec<I, T> {
    pub fn new() -> Self {
        Self::from_vec(Vec::new())
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self::from_vec(Vec::with_capacity(capacity))
    }

    pub fn from_vec(raw: Vec<T>) -> Self {
        Self {
            raw,
            _marker: PhantomData,
        }
    }

    pub fn from_elem(value: T, len: usize) -> Self
    where
        T: Clone,
    {
        Self::from_vec(vec![value; len])
    }

    pub fn as_slice(&self) -> &[T] {
        &self.raw
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.raw
    }

    pub fn len(&self) -> usize {
        self.raw.len()
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn next_idx(&self) -> I {
        I::from_usize(self.raw.len())
    }

    pub fn get(&self, idx: I) -> Option<&T> {
        self.raw.get(idx.index())
    }

    pub fn last(&self) -> Option<&T> {
        self.raw.last()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.raw.iter()
    }

    pub fn iter_enumerated(&self) -> impl Iterator<Item = (I, &T)> {
        self.raw
            .iter()
            .enumerate()
            .map(|(i, v)| (I::from_usize(i), v))
    }

    pub fn indices(&self) -> RangeIter<I> {
        RangeIter((I::from_usize(0)..self.next_idx()).into())
    }

    pub fn push(&mut self, value: T) -> I {
        let idx = I::from_usize(self.raw.len());
        self.raw.push(value);
        idx
    }

    pub fn truncate(&mut self, len: I) {
        self.raw.truncate(len.index());
    }

    pub fn resize(&mut self, len: I, value: T)
    where
        T: Clone,
    {
        self.raw.resize(len.index(), value);
    }

    pub fn clear(&mut self) {
        self.raw.clear();
    }

    pub fn extend(&mut self, iter: impl IntoIterator<Item = T>) -> std::range::Range<I> {
        let start = self.next_idx();
        self.raw.extend(iter);
        (start..self.next_idx()).into()
    }

    pub fn extend_from_slice(&mut self, other: &[T]) -> std::range::Range<I>
    where
        T: Clone,
    {
        let start = self.next_idx();
        self.raw.extend_from_slice(other);
        (start..self.next_idx()).into()
    }

    pub fn extend_n(&mut self, value: T, count: Delta<I>) -> std::range::Range<I>
    where
        T: Clone,
    {
        self.extend(std::iter::repeat_n(value, count.to_usize()))
    }

    pub fn copy_within(&mut self, src: impl Into<std::range::Range<I>>, dst: I)
    where
        T: Copy,
    {
        let src = src.into();
        self.raw
            .copy_within(src.start.index()..src.end.index(), dst.index());
    }
}

impl<I: Idx, T> Index<I> for IndexVec<I, T> {
    type Output = T;
    fn index(&self, idx: I) -> &T {
        &self.raw[idx.index()]
    }
}

impl<I: Idx, T> IndexMut<I> for IndexVec<I, T> {
    fn index_mut(&mut self, idx: I) -> &mut T {
        &mut self.raw[idx.index()]
    }
}

impl<I: Idx, T> Index<std::range::Range<I>> for IndexVec<I, T> {
    type Output = IndexSlice<Delta<I>, T>;
    fn index(&self, range: std::range::Range<I>) -> &IndexSlice<Delta<I>, T> {
        IndexSlice::from_slice(&self.raw[range.start.index()..range.end.index()])
    }
}

impl<I: Idx, T> IndexMut<std::range::Range<I>> for IndexVec<I, T> {
    fn index_mut(&mut self, range: std::range::Range<I>) -> &mut IndexSlice<Delta<I>, T> {
        IndexSlice::from_mut_slice(&mut self.raw[range.start.index()..range.end.index()])
    }
}

impl<I: Idx, T> Index<Range<I>> for IndexVec<I, T> {
    type Output = IndexSlice<Delta<I>, T>;
    fn index(&self, range: Range<I>) -> &IndexSlice<Delta<I>, T> {
        IndexSlice::from_slice(&self.raw[range.start.index()..range.end.index()])
    }
}

impl<I: Idx, T> IndexMut<Range<I>> for IndexVec<I, T> {
    fn index_mut(&mut self, range: Range<I>) -> &mut IndexSlice<Delta<I>, T> {
        IndexSlice::from_mut_slice(&mut self.raw[range.start.index()..range.end.index()])
    }
}

impl<I: Idx, T> Index<RangeFrom<I>> for IndexVec<I, T> {
    type Output = IndexSlice<Delta<I>, T>;
    fn index(&self, range: RangeFrom<I>) -> &IndexSlice<Delta<I>, T> {
        IndexSlice::from_slice(&self.raw[range.start.index()..])
    }
}

impl<I: Idx, T> IndexMut<RangeFrom<I>> for IndexVec<I, T> {
    fn index_mut(&mut self, range: RangeFrom<I>) -> &mut IndexSlice<Delta<I>, T> {
        IndexSlice::from_mut_slice(&mut self.raw[range.start.index()..])
    }
}

impl<I: Idx, T> Index<RangeTo<I>> for IndexVec<I, T> {
    type Output = IndexSlice<I, T>;
    fn index(&self, range: RangeTo<I>) -> &IndexSlice<I, T> {
        IndexSlice::from_slice(&self.raw[..range.end.index()])
    }
}

impl<I: Idx, T> IndexMut<RangeTo<I>> for IndexVec<I, T> {
    fn index_mut(&mut self, range: RangeTo<I>) -> &mut IndexSlice<I, T> {
        IndexSlice::from_mut_slice(&mut self.raw[..range.end.index()])
    }
}

impl<I: Idx, T> Index<RangeFull> for IndexVec<I, T> {
    type Output = IndexSlice<I, T>;
    fn index(&self, _: RangeFull) -> &IndexSlice<I, T> {
        IndexSlice::from_slice(&self.raw[..])
    }
}

#[repr(transparent)]
pub struct IndexSlice<I, T> {
    _marker: PhantomData<fn(&I)>,
    raw: [T],
}

impl<I, T> IndexSlice<I, T> {
    pub fn from_slice(raw: &[T]) -> &Self {
        unsafe { &*(raw as *const [T] as *const Self) }
    }

    pub fn from_mut_slice(raw: &mut [T]) -> &mut Self {
        unsafe { &mut *(raw as *mut [T] as *mut Self) }
    }

    pub fn as_slice(&self) -> &[T] {
        &self.raw
    }

    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.raw
    }

    pub fn len(&self) -> usize {
        self.raw.len()
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.raw.iter()
    }

    pub fn copy_within(&mut self, src: impl Into<std::range::Range<I>>, dst: I)
    where
        I: Idx,
        T: Copy,
    {
        let src = src.into();
        self.raw
            .copy_within(src.start.index()..src.end.index(), dst.index());
    }
}

impl<I: Idx, T> Index<I> for IndexSlice<I, T> {
    type Output = T;
    fn index(&self, idx: I) -> &T {
        &self.raw[idx.index()]
    }
}

impl<I: Idx, T> IndexMut<I> for IndexSlice<I, T> {
    fn index_mut(&mut self, idx: I) -> &mut T {
        &mut self.raw[idx.index()]
    }
}

impl<I: Idx, T> Index<RangeTo<I>> for IndexSlice<I, T> {
    type Output = IndexSlice<I, T>;
    fn index(&self, range: RangeTo<I>) -> &IndexSlice<I, T> {
        IndexSlice::from_slice(&self.raw[..range.end.index()])
    }
}

impl<I: Idx, T> IndexMut<RangeTo<I>> for IndexSlice<I, T> {
    fn index_mut(&mut self, range: RangeTo<I>) -> &mut IndexSlice<I, T> {
        IndexSlice::from_mut_slice(&mut self.raw[..range.end.index()])
    }
}

impl<'a, I, T> IntoIterator for &'a IndexSlice<I, T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.raw.iter()
    }
}

impl<I, T: fmt::Debug> fmt::Debug for IndexSlice<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

impl<I: Idx, T> Default for IndexVec<I, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I, T: fmt::Debug> fmt::Debug for IndexVec<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.raw.fmt(f)
    }
}

impl<I, T> Extend<T> for IndexVec<I, T> {
    fn extend<Iter: IntoIterator<Item = T>>(&mut self, iter: Iter) {
        self.raw.extend(iter);
    }
}

/// Defines a `u32` newtype that can index an [`IndexVec`].
/// `Debug` prints it like `NodeId(3)`.
///
/// Ids are points, so they only do point arithmetic, with a [`Delta`]:
/// `id + delta`, `id - delta`, and `id - id` (which gives a `Delta`).
///
/// ```ignore
/// define_index_type! {
///     pub struct NodeId = u32;
/// }
/// ```
#[macro_export]
macro_rules! define_index_type {
    (
        $(#[$attr:meta])*
        $vis:vis struct $name:ident = u32;
    ) => {
        $(#[$attr])*
        #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name(u32);

        impl $crate::Idx for $name {
            fn from_usize(idx: usize) -> Self {
                $name(u32::try_from(idx).expect("index doesn't fit in a u32"))
            }

            fn index(self) -> usize {
                self.0 as usize
            }
        }

        // For when the other side is a `u32`. (For `usize`, use `Idx`.)
        impl $name {
            pub const fn from_raw(raw: u32) -> Self {
                $name(raw)
            }

            pub const fn raw(self) -> u32 {
                self.0
            }
        }

        impl ::std::ops::Add<$crate::Delta<$name>> for $name {
            type Output = $name;
            fn add(self, delta: $crate::Delta<$name>) -> $name {
                $name(self.0 + delta.raw())
            }
        }

        impl ::std::ops::Sub<$crate::Delta<$name>> for $name {
            type Output = $name;
            fn sub(self, delta: $crate::Delta<$name>) -> $name {
                $name(self.0 - delta.raw())
            }
        }

        impl ::std::ops::AddAssign<$crate::Delta<$name>> for $name {
            fn add_assign(&mut self, delta: $crate::Delta<$name>) {
                *self = *self + delta;
            }
        }

        impl ::std::ops::SubAssign<$crate::Delta<$name>> for $name {
            fn sub_assign(&mut self, delta: $crate::Delta<$name>) {
                *self = *self - delta;
            }
        }

        /// How far `start` is behind `self`. Panics in debug builds if
        /// `start` is ahead.
        impl ::std::ops::Sub for $name {
            type Output = $crate::Delta<$name>;
            fn sub(self, start: $name) -> $crate::Delta<$name> {
                $crate::Delta::from_raw(self.0 - start.0)
            }
        }
    };
}

/// The difference between two `I`s, like a `Duration` is to an `Instant`.
///
/// Unsigned: going backwards is `id - delta`, not a negative `Delta`.
///
/// Only constructible for index types: the constructors require `I: Idx`.
pub struct Delta<I> {
    raw: u32,
    _marker: PhantomData<fn() -> I>,
}

impl<I: Idx> Delta<I> {
    pub const ZERO: Self = Delta::from_raw(0);
    pub const ONE: Self = Delta::from_raw(1);

    pub const fn from_raw(raw: u32) -> Self {
        Delta {
            raw,
            _marker: PhantomData,
        }
    }

    pub fn from_usize(delta: usize) -> Self {
        Delta::from_raw(u32::try_from(delta).expect("delta doesn't fit in a u32"))
    }

    pub const fn raw(self) -> u32 {
        self.raw
    }

    pub const fn to_usize(self) -> usize {
        self.raw as usize
    }
}

impl<I: Idx> Idx for Delta<I> {
    fn from_usize(idx: usize) -> Self {
        Delta::from_usize(idx)
    }

    fn index(self) -> usize {
        self.to_usize()
    }
}

impl<I: Idx> Add for Delta<I> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Delta::from_raw(self.raw + rhs.raw)
    }
}

impl<I: Idx> Sub for Delta<I> {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Delta::from_raw(self.raw - rhs.raw)
    }
}

impl<I: Idx> AddAssign for Delta<I> {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl<I: Idx> SubAssign for Delta<I> {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

// Written by hand: `derive` would wrongly require `I` to implement each trait.
impl<I> Clone for Delta<I> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<I> Copy for Delta<I> {}
impl<I: Idx> Default for Delta<I> {
    fn default() -> Self {
        Delta::ZERO
    }
}
impl<I> PartialEq for Delta<I> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}
impl<I> Eq for Delta<I> {}
impl<I> PartialOrd for Delta<I> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<I> Ord for Delta<I> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.raw.cmp(&other.raw)
    }
}
impl<I> Hash for Delta<I> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}
impl<I> fmt::Debug for Delta<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Delta({})", self.raw)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MaxOr<I>(I);

impl<I: Idx> MaxOr<I> {
    pub fn into_non_max(self) -> Option<I> {
        if self.0.index() == u32::MAX as usize {
            None
        } else {
            Some(self.0)
        }
    }

    pub fn new(index: I) -> Self {
        MaxOr(index)
    }

    pub fn max() -> Self {
        MaxOr(I::from_usize(u32::MAX as usize))
    }
}

impl<I: Idx> Default for MaxOr<I> {
    fn default() -> Self {
        MaxOr::max()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeIter<I>(pub std::range::Range<I>);

impl<I: Idx> Iterator for RangeIter<I> {
    type Item = I;

    fn next(&mut self) -> Option<I> {
        let start = self.0.start.index();
        if start < self.0.end.index() {
            self.0.start = I::from_usize(start + 1);
            Some(I::from_usize(start))
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<I: Idx> ExactSizeIterator for RangeIter<I> {
    fn len(&self) -> usize {
        self.0.end.index().saturating_sub(self.0.start.index())
    }
}
