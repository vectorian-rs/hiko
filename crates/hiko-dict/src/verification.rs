//! Bounded checks of the production functions, not a second AVL implementation.
use super::*;

type N = Node<u8, u8>;
const EMPTY: N = N {
    key: 0,
    value: 0,
    left: None,
    right: None,
    height: 0,
    size: 0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Error {
    Injected,
    Overflow,
}

struct Arena {
    nodes: [N; 16],
    next: u8,
    fail_at: u8,
    calls: u8,
}

impl Arena {
    fn new() -> Self {
        Self {
            nodes: [EMPTY; 16],
            next: 0,
            fail_at: 0,
            calls: 0,
        }
    }
    fn step(&mut self) -> Result<(), Error> {
        self.calls += 1;
        if self.calls == self.fail_at {
            Err(Error::Injected)
        } else {
            Ok(())
        }
    }
}

// Different handles can denote the same logical key.
fn rank(k: u8) -> u8 {
    k >> 1
}

impl Store for Arena {
    type Handle = u8;
    type Value = u8;
    type Error = Error;
    fn read(&mut self, h: u8) -> Result<N, Error> {
        self.step()?;
        assert!(h < self.next);
        Ok(self.nodes[h as usize])
    }
    fn compare(&mut self, a: u8, b: u8) -> Result<Ordering, Error> {
        self.step()?;
        Ok(rank(a).cmp(&rank(b)))
    }
    fn alloc(&mut self, n: N) -> Result<u8, Error> {
        self.step()?;
        let h = self.next;
        self.nodes[h as usize] = n;
        self.next += 1;
        Ok(h)
    }
    fn overflow() -> Error {
        Error::Overflow
    }
}

// Recompute metadata from links, independently of stats and make.
fn check_tree(a: &Arena, root: Option<u8>) -> (u8, u32) {
    let Some(h) = root else { return (0, 0) };
    assert!(h < a.next);
    let n = a.nodes[h as usize];
    let (l, x) = check_tree(a, n.left);
    let (r, y) = check_tree(a, n.right);
    assert!(l.abs_diff(r) <= 1);
    assert_eq!(n.height, l.max(r) + 1);
    assert_eq!(n.size, x + y + 1);
    (n.height, n.size)
}

fn check(a: &mut Arena, root: Option<u8>, expected: &[(u8, u8)]) {
    assert_eq!(check_tree(a, root).1 as usize, expected.len());
    let mut i = 0;
    visit(a, root, false, &mut |_, k, v| {
        assert_eq!((rank(k), v), expected[i]);
        i += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(i, expected.len());
}

fn rotations(x: u8, y: u8, z: u8) {
    let mut a = Arena::new();
    let v: [u8; 3] = kani::any();
    let one = insert(&mut a, None, x, v[rank(x) as usize]).unwrap();
    let two = insert(&mut a, Some(one), y, v[rank(y) as usize]).unwrap();
    let three = insert(&mut a, Some(two), z, v[rank(z) as usize]).unwrap();
    check(&mut a, Some(three), &[(0, v[0]), (1, v[1]), (2, v[2])]);
    assert_eq!(rank(a.nodes[three as usize].key), 1);
    assert_eq!(get(&mut a, Some(one), y), Ok(None));
    assert_eq!(get(&mut a, Some(two), z), Ok(None));
}

#[kani::proof]
#[kani::unwind(5)]
fn four_rotations() {
    rotations(0, 2, 4);
    rotations(4, 2, 0);
    rotations(0, 4, 2);
    rotations(4, 0, 2);
}

#[kani::proof]
#[kani::unwind(2)]
fn replacement_and_miss() {
    let mut a = Arena::new();
    let key = 2;
    let (old, new): (u8, u8) = kani::any();
    let root = Some(insert(&mut a, None, key, old).unwrap());
    let updated = Some(insert(&mut a, root, key ^ 1, new).unwrap());
    assert_eq!(get(&mut a, updated, key), Ok(Some(new)));
    check(&mut a, updated, &[(rank(key), new)]);
    let before = a.next;
    assert_eq!(remove(&mut a, updated, key ^ 2), Ok(updated));
    assert_eq!(a.next, before);
    assert_eq!(remove(&mut a, updated, key), Ok(None));
    check(&mut a, root, &[(rank(key), old)]);
}

// A right subtree whose minimum itself has a right child.
#[kani::proof]
#[kani::unwind(6)]
fn successor() {
    let mut a = Arena::new();
    let v: [u8; 7] = kani::any();
    let zero = Some(make(&mut a, None, (0, v[0]), None).unwrap());
    let left = Some(make(&mut a, zero, (2, v[1]), None).unwrap());
    let four = Some(make(&mut a, None, (8, v[4]), None).unwrap());
    let three = Some(make(&mut a, None, (6, v[3]), four).unwrap());
    let six = Some(make(&mut a, None, (12, v[6]), None).unwrap());
    let right = Some(make(&mut a, three, (10, v[5]), six).unwrap());
    let root = Some(make(&mut a, left, (4, v[2]), right).unwrap());
    let newer = remove(&mut a, root, 5).unwrap();
    check(
        &mut a,
        newer,
        &[
            (0, v[0]),
            (1, v[1]),
            (3, v[3]),
            (4, v[4]),
            (5, v[5]),
            (6, v[6]),
        ],
    );
    check(
        &mut a,
        root,
        &[
            (0, v[0]),
            (1, v[1]),
            (2, v[2]),
            (3, v[3]),
            (4, v[4]),
            (5, v[5]),
            (6, v[6]),
        ],
    );
}

#[kani::proof]
#[kani::unwind(7)]
fn deletion_tie() {
    let mut a = Arena::new();
    let v: u8 = kani::any();
    let mut root = None;
    for key in [6, 2, 8, 0, 4] {
        root = Some(insert(&mut a, root, key, v).unwrap());
    }
    let newer = remove(&mut a, root, 8).unwrap();
    assert_eq!(a.nodes[newer.unwrap() as usize].key, 2);
    check(&mut a, newer, &[(0, v), (1, v), (2, v), (3, v)]);
}

const DOUBLE_ROTATION_CALLS: u8 = 17;

#[kani::proof]
#[kani::unwind(19)]
fn failed_double_rotation() {
    for fail_at in 0..=DOUBLE_ROTATION_CALLS {
        inject(fail_at);
    }
}

fn inject(fail_at: u8) {
    let mut a = Arena::new();
    let v: u8 = kani::any();
    let one = Some(insert(&mut a, None, 0, 1).unwrap());
    let two = Some(insert(&mut a, one, 4, 2).unwrap());
    // Snapshot every node of both pre-update versions.
    assert_eq!(a.next, 3);
    let before = a.nodes;
    a.calls = 0;
    a.fail_at = fail_at;
    let result = insert(&mut a, two, 2, v);
    // Tie the injection sweep to this path: extending it must fail the check.
    if fail_at == 0 {
        assert!(result.is_ok());
        assert_eq!(a.calls, DOUBLE_ROTATION_CALLS);
    } else {
        assert_eq!(result, Err(Error::Injected));
        assert_eq!(a.calls, fail_at);
        if fail_at == DOUBLE_ROTATION_CALLS {
            assert!(a.next > 3);
        }
    }
    assert!(a.next >= 3);
    for (old, n) in before[..3].iter().zip(&a.nodes) {
        assert_eq!(
            (n.key, n.value, n.left, n.right, n.height, n.size),
            (
                old.key, old.value, old.left, old.right, old.height, old.size
            )
        );
    }
}

// Synthetic cached fields exercise the arithmetic guards without a huge heap.
#[kani::proof]
fn checked_metadata() {
    let mut a = Arena::new();
    let (x, y, h): (u32, u32, u8) = kani::any();
    let left = a
        .alloc(N {
            size: x,
            height: h,
            ..EMPTY
        })
        .unwrap();
    let right = a.alloc(N { size: y, ..EMPTY }).unwrap();
    let n = make(&mut a, Some(left), (0, 0), Some(right));
    let size = u64::from(x) + u64::from(y) + 1;
    if size > u64::from(u32::MAX) || h == u8::MAX {
        assert_eq!(n, Err(Error::Overflow));
        assert_eq!(a.next, 2);
    } else {
        let node = a.nodes[n.unwrap() as usize];
        assert_eq!(u64::from(node.size), size);
        assert_eq!(node.height, h + 1);
    }
}
