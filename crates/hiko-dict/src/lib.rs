//! Persistent AVL updates adapted from pfds 0.6.0 src/map.rs.
//! Copyright 2021-Present (c) Raja Lehtihet & Wael El Oraiby. See LICENSE.pfds.
//! Storage owns the nodes and must keep all intermediate handles live until
//! the operation finishes. No operation changes an existing node.
#![forbid(unsafe_code)]

use std::cmp::Ordering;

#[cfg(kani)]
mod verification;

#[derive(Clone, Copy, Debug)]
pub struct Node<H, V> {
    pub key: H,
    pub value: V,
    pub left: Option<H>,
    pub right: Option<H>,
    pub size: u32,
    pub height: u8,
}

pub trait Store {
    type Handle: Copy + Eq;
    type Value: Copy;
    type Error;
    fn read(&mut self, h: Self::Handle) -> Result<Node<Self::Handle, Self::Value>, Self::Error>;
    fn compare(&mut self, a: Self::Handle, b: Self::Handle) -> Result<Ordering, Self::Error>;
    fn alloc(&mut self, node: Node<Self::Handle, Self::Value>)
    -> Result<Self::Handle, Self::Error>;
    fn overflow() -> Self::Error;
}

type H<S> = <S as Store>::Handle;
type Link<S> = Option<H<S>>;
type Entry<S> = (H<S>, <S as Store>::Value);

fn stats<S: Store>(s: &mut S, h: Link<S>) -> Result<(u8, u32), S::Error> {
    let Some(h) = h else { return Ok((0, 0)) };
    let n = s.read(h)?;
    Ok((n.height, n.size))
}

fn make<S: Store>(
    s: &mut S,
    left: Link<S>,
    (key, value): Entry<S>,
    right: Link<S>,
) -> Result<H<S>, S::Error> {
    let (a, x) = stats(s, left)?;
    let (b, y) = stats(s, right)?;
    let size = x
        .checked_add(y)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(S::overflow)?;
    let height = a.max(b).checked_add(1).ok_or_else(S::overflow)?;
    s.alloc(Node {
        key,
        value,
        left,
        right,
        height,
        size,
    })
}

impl<H: Copy, V: Copy> Node<H, V> {
    fn entry(&self) -> (H, V) {
        (self.key, self.value)
    }
}

fn balance<S: Store>(s: &mut S, l: Link<S>, entry: Entry<S>, r: Link<S>) -> Result<H<S>, S::Error> {
    let delta = i16::from(stats(s, l)?.0) - i16::from(stats(s, r)?.0);
    if delta > 1 {
        let a = s.read(l.expect("left-heavy"))?;
        if stats(s, a.right)?.0 > stats(s, a.left)?.0 {
            let b = s.read(a.right.expect("inner child"))?;
            let x = make(s, a.left, a.entry(), b.left)?;
            let y = make(s, b.right, entry, r)?;
            return make(s, Some(x), b.entry(), Some(y));
        }
        let y = make(s, a.right, entry, r)?;
        return make(s, a.left, a.entry(), Some(y));
    }
    if delta < -1 {
        let a = s.read(r.expect("right-heavy"))?;
        if stats(s, a.left)?.0 > stats(s, a.right)?.0 {
            let b = s.read(a.left.expect("inner child"))?;
            let x = make(s, l, entry, b.left)?;
            let y = make(s, b.right, a.entry(), a.right)?;
            return make(s, Some(x), b.entry(), Some(y));
        }
        let x = make(s, l, entry, a.left)?;
        return make(s, Some(x), a.entry(), a.right);
    }
    make(s, l, entry, r)
}

pub fn get<S: Store>(
    s: &mut S,
    mut root: Link<S>,
    key: H<S>,
) -> Result<Option<S::Value>, S::Error> {
    while let Some(h) = root {
        let n = s.read(h)?;
        root = match s.compare(key, n.key)? {
            Ordering::Less => n.left,
            Ordering::Greater => n.right,
            Ordering::Equal => return Ok(Some(n.value)),
        };
    }
    Ok(None)
}

pub fn insert<S: Store>(
    s: &mut S,
    root: Link<S>,
    key: H<S>,
    value: S::Value,
) -> Result<H<S>, S::Error> {
    let Some(h) = root else {
        return make(s, None, (key, value), None);
    };
    let mut n = s.read(h)?;
    match s.compare(key, n.key)? {
        Ordering::Less => n.left = Some(insert(s, n.left, key, value)?),
        Ordering::Greater => n.right = Some(insert(s, n.right, key, value)?),
        Ordering::Equal => return s.alloc(Node { value, ..n }),
    }
    balance(s, n.left, n.entry(), n.right)
}

type Split<S> = (Entry<S>, Link<S>);
fn take_min<S: Store>(s: &mut S, h: H<S>) -> Result<Split<S>, S::Error> {
    let n = s.read(h)?;
    let Some(l) = n.left else {
        return Ok((n.entry(), n.right));
    };
    let (first, left) = take_min(s, l)?;
    Ok((first, Some(balance(s, left, n.entry(), n.right)?)))
}

pub fn remove<S: Store>(s: &mut S, root: Link<S>, key: H<S>) -> Result<Link<S>, S::Error> {
    let Some(h) = root else { return Ok(None) };
    let n = s.read(h)?;
    let (left, entry, right) = match s.compare(key, n.key)? {
        Ordering::Less => (remove(s, n.left, key)?, n.entry(), n.right),
        Ordering::Greater => (n.left, n.entry(), remove(s, n.right, key)?),
        Ordering::Equal => {
            let (Some(_), Some(r)) = (n.left, n.right) else {
                return Ok(n.left.or(n.right));
            };
            let (next, right) = take_min(s, r)?;
            (n.left, next, right)
        }
    };
    if left == n.left && right == n.right {
        return Ok(root);
    }
    balance(s, left, entry, right).map(Some)
}

/// Traverse without allocating an auxiliary list. Recursion follows AVL height.
pub fn visit<S: Store>(
    s: &mut S,
    root: Link<S>,
    reverse: bool,
    f: &mut impl FnMut(&mut S, H<S>, S::Value) -> Result<(), S::Error>,
) -> Result<(), S::Error> {
    let Some(h) = root else { return Ok(()) };
    let n = s.read(h)?;
    let (a, b) = if reverse {
        (n.right, n.left)
    } else {
        (n.left, n.right)
    };
    visit(s, a, reverse, f)?;
    f(s, n.key, n.value)?;
    visit(s, b, reverse, f)
}
