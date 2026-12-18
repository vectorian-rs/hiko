use hiko_dict::{Node, Store, get, insert, remove, visit};
use std::{cmp::Ordering, collections::BTreeMap};
#[derive(Default)]
struct Arena {
    nodes: Vec<Node<usize, usize>>,
    fail: Option<usize>,
    reads: usize,
}
impl Store for Arena {
    type Handle = usize;
    type Value = usize;
    type Error = ();
    fn read(&mut self, h: usize) -> Result<Node<usize, usize>, ()> {
        self.reads += 1;
        Ok(self.nodes[h])
    }
    fn compare(&mut self, a: usize, b: usize) -> Result<Ordering, ()> {
        Ok(a.cmp(&b))
    }
    fn alloc(&mut self, n: Node<usize, usize>) -> Result<usize, ()> {
        let h = self.nodes.len();
        if self.fail == Some(h) {
            return Err(());
        }
        self.nodes.push(n);
        Ok(h)
    }
    fn overflow() {}
}
fn verify(a: &Arena, h: Option<usize>) -> (u8, u32) {
    let Some(h) = h else { return (0, 0) };
    let n = a.nodes[h];
    let (l, x) = verify(a, n.left);
    let (r, y) = verify(a, n.right);
    assert!(l.abs_diff(r) <= 1);
    assert_eq!(n.height, l.max(r) + 1);
    assert_eq!(n.size, x + y + 1);
    (n.height, n.size)
}
fn check(a: &mut Arena, h: Option<usize>, map: &BTreeMap<usize, usize>) {
    assert_eq!(verify(a, h).1 as usize, map.len());
    let mut out = vec![];
    visit(a, h, false, &mut |_, k, v| {
        out.push((k, v));
        Ok(())
    })
    .unwrap();
    assert!(out.into_iter().eq(map.iter().map(|(&k, &v)| (k, v))));
}
#[test]
fn rotations_and_failed_update_preserve_versions() {
    for order in [[1, 2, 3], [3, 2, 1], [1, 3, 2], [3, 1, 2]] {
        let mut a = Arena::default();
        let mut root = None;
        for k in order {
            root = Some(insert(&mut a, root, k, k).unwrap());
        }
        let h = root.unwrap();
        assert_eq!(a.nodes[h].key, 2);
        verify(&a, root);
        let replaced = insert(&mut a, root, 2, 88).unwrap();
        assert_eq!(verify(&a, Some(replaced)).1, 3);
        assert_eq!(get(&mut a, Some(replaced), 2), Ok(Some(88)));
        let without_root = remove(&mut a, root, 2).unwrap();
        assert_eq!(verify(&a, without_root).1, 2);
        assert_eq!(get(&mut a, without_root, 2), Ok(None));
        assert_eq!(get(&mut a, root, 2), Ok(Some(2)));
        let newer = insert(&mut a, root, 1, 99).unwrap();
        assert_eq!(a.nodes[h].right, a.nodes[newer].right);
        assert_eq!(get(&mut a, root, 1), Ok(Some(1)));
        assert_eq!(get(&mut a, Some(newer), 1), Ok(Some(99)));
        assert_eq!(remove(&mut a, root, 8), Ok(root));
        let old = Some(insert(&mut a, root, 4, 4).unwrap());
        a.fail = Some(a.nodes.len() + 2);
        assert!(insert(&mut a, old, 5, 5).is_err());
        assert_eq!(get(&mut a, old, 5), Ok(None));
        verify(&a, old);
    }
}
#[test]
fn mixed_histories_match_btree() {
    let mut a = Arena::default();
    let mut root = None;
    let mut map = BTreeMap::new();
    let mut seed = 42u32;
    for i in 0..8000 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let k = (seed >> 24) as usize;
        if seed & 3 == 0 {
            root = remove(&mut a, root, k).unwrap();
            map.remove(&k);
        } else {
            root = Some(insert(&mut a, root, k, i).unwrap());
            map.insert(k, i);
        }
        if i % 31 == 0 {
            check(&mut a, root, &map);
        }
    }
    check(&mut a, root, &map);
    for k in 0..256 {
        root = remove(&mut a, root, k).unwrap();
        map.remove(&k);
        check(&mut a, root, &map)
    }
    assert!(root.is_none());
    let again = insert(&mut a, root, 7, 9).unwrap();
    assert_eq!(get(&mut a, Some(again), 7), Ok(Some(9)));
}
#[test]
fn ordered_paths() {
    for n in [256, 1024, 4096] {
        for reverse in [false, true] {
            let mut a = Arena::default();
            let mut root = None;
            for i in 0..n {
                let k = if reverse { n - i - 1 } else { i };
                root = Some(insert(&mut a, root, k, k).unwrap());
            }
            let (height, size) = verify(&a, root);
            assert_eq!(size as usize, n);
            let before = a.nodes.len();
            a.reads = 0;
            let next = insert(&mut a, root, n, n).unwrap();
            let copied = a.nodes.len() - before;
            assert!(copied <= usize::from(height) + 3);
            assert_eq!(verify(&a, Some(next)).1, size + 1);
            println!(
                "n={n} reverse={reverse} height={height} reads={} allocations={copied} node_payload_bytes={}",
                a.reads,
                copied * size_of::<Node<usize, usize>>()
            );
        }
    }
}
