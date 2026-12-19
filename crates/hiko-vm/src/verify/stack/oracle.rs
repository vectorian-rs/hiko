//! Test the stack solver independently of instruction encoding and CFG shape.
//! Synthetic nodes may have arbitrary fan-out, including irreducible loops
//! (e.g. 0 enters both 1 and 2, and 1 and 2 reach one another).
use crate::verify::{Instr, Op, Operands, StackRule, VerifiedInst};

fn has_edge(mask: u16, from: usize, to: usize) -> bool {
    mask & (1 << (3 * from + to)) != 0
}

// Enumerate simple paths, keeping depths only for the current path. A repeated
// vertex closes a cycle: if it lost depth, fail, otherwise skip that detour.
fn safe(mask: u16, deltas: [i32; 3], initial: i32) -> bool {
    let mut paths = vec![(0, initial, [None; 3])];
    while let Some((i, depth, mut path)) = paths.pop() {
        if let Some(previous) = path[i] {
            if depth < previous {
                return false;
            }
            continue;
        }
        path[i] = Some(depth);
        let after = depth + deltas[i];
        if after < 0 {
            return false;
        }
        for j in 0..3 {
            if has_edge(mask, i, j) {
                paths.push((j, after, path));
            }
        }
    }
    true
}

fn build_graph(mask: u16, deltas: [i32; 3]) -> Vec<VerifiedInst> {
    deltas
        .iter()
        .enumerate()
        .map(|(i, &delta)| {
            let successors: Vec<_> = (0..3).filter(|&j| has_edge(mask, i, j)).collect();
            let op = match delta {
                -1 => Op::Pop,
                0 => Op::Jump,
                _ => Op::True,
            };
            VerifiedInst {
                instr: Instr {
                    offset: i,
                    end: i + 1,
                    op,
                    operands: Operands::None,
                },
                stack: StackRule::Exact {
                    min_depth: usize::from(delta < 0),
                    delta: delta as isize,
                },
                successors,
            }
        })
        .collect()
}

#[test]
fn all_three_vertex_graphs() {
    let mut comparisons = 0;
    for mask in 0..512 {
        for pattern in 0..27 {
            let deltas = [pattern % 3 - 1, pattern / 3 % 3 - 1, pattern / 9 - 1];
            let code = build_graph(mask, deltas);
            // Six slots let a draining cycle finish a lap before underflow.
            for depth in [0, 1, 6] {
                let result = super::verify(&code, &[0, 1, 2], depth);
                assert_eq!(
                    result.is_ok(),
                    safe(mask, deltas, depth as i32),
                    "{code:?} depth={depth}: {result:?}"
                );
                comparisons += 1;
            }
        }
    }
    assert_eq!(comparisons, 41_472);
}
