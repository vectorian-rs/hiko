//! Minimum stack depth at each reachable instruction. Check each component
//! only after all of its incoming depths are known. A loop can force another
//! sweep of that component, never of the acyclic code before or after it.

use super::{HandlerClause, StackRule, VerifiedInst};

#[cfg(test)]
mod growth;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod tests;

pub(super) fn verify(
    code: &[VerifiedInst],
    starts: &[usize],
    initial_depth: usize,
) -> Result<(), String> {
    if code.is_empty() {
        return Ok(());
    }
    let graph = Graph { code, starts };
    let (order, sizes) = graph.components();
    let mut state = vec![State::default(); code.len()];
    for (rank, &i) in order.iter().enumerate() {
        state[i].rank = rank;
    }
    state[0].depth = Some(initial_depth);
    let mut remaining = order.as_slice();
    for size in sizes.into_iter().rev() {
        let (component, rest) = remaining.split_at(size);
        graph.check_component(component, &mut state)?;
        remaining = rest;
    }
    Ok(())
}

#[derive(Clone, Default)]
struct State {
    rank: usize,
    depth: Option<usize>,
    back_target: bool,
}

struct Graph<'a> {
    code: &'a [VerifiedInst],
    // Byte offset to index. check_chunk validated every target, even on dead code.
    starts: &'a [usize],
}

impl Graph<'_> {
    /// Target index and extra slots on entry. Panic's boundary-only edge is
    /// not executable. Abort handlers get the payload and a Unit continuation.
    fn edges(&self, i: usize) -> impl Iterator<Item = (usize, usize)> {
        let inst = &self.code[i];
        let normal = match inst.stack {
            StackRule::Terminal { .. } => &[][..],
            StackRule::Exact { .. } => inst.successors.as_slice(),
        };
        #[cfg(test)]
        growth::record(|c| c.clauses += inst.instr.operands.handler_clauses().len());
        let edges = normal.iter().map(|&offset| (self.starts[offset], 0)).chain(
            inst.instr
                .operands
                .abort_targets()
                .map(|offset| (self.starts[offset], 2)),
        );
        #[cfg(test)]
        let edges = edges.inspect(|_| growth::record(|c| c.edges += 1));
        edges
    }

    /// Iterative Tarjan DFS. Components close sinks first. Within each one,
    /// retain finish order, so reversing the whole list puts forward paths
    /// in propagation order. Keep the edge cursor in the frame: a handler
    /// with many clauses must not rescan them on return from every child.
    fn components(&self) -> (Vec<usize>, Vec<usize>) {
        const CLOSED: usize = usize::MAX;
        let mut discovery = vec![0; self.code.len()];
        let mut next = 1;
        discovery[0] = next;
        let mut frames = vec![(0, next, self.edges(0))];
        let mut finished = Vec::new();
        let mut order = Vec::new();
        let mut sizes = Vec::new();
        while let Some((i, low, edges)) = frames.last_mut() {
            if let Some((target, _)) = edges.next() {
                match discovery[target] {
                    0 => {
                        next += 1;
                        discovery[target] = next;
                        frames.push((target, next, self.edges(target)));
                    }
                    CLOSED => {}
                    seen => *low = (*low).min(seen),
                }
                continue;
            }
            let (i, low) = (*i, *low);
            #[cfg(test)]
            growth::record(|c| {
                c.nodes += 1;
                c.peak = c.peak.max(frames.len());
            });
            frames.pop();
            if low != discovery[i] {
                // The active stack is split between DFS frames and finished
                // descendants that still belong to an open component.
                finished.push(i);
                let (_, parent_low, _) = frames.last_mut().expect("non-root has a parent");
                *parent_low = (*parent_low).min(low);
                continue;
            }
            // Every still-open descendant belongs to this root. Earlier
            // siblings have smaller discovery numbers and stay pending.
            let start = order.len();
            let mut first = finished.len();
            while first > 0 && discovery[finished[first - 1]] > discovery[i] {
                first -= 1;
            }
            for j in finished.drain(first..) {
                discovery[j] = CLOSED;
                order.push(j);
            }
            discovery[i] = CLOSED;
            order.push(i);
            sizes.push(order.len() - start);
        }
        order.reverse();
        (order, sizes)
    }

    fn check_component(&self, component: &[usize], state: &mut [State]) -> Result<(), String> {
        // A simple path visits each backward target at most once. Each sweep
        // covers all forward paths and one more backward edge. By the time a
        // node runs in sweep F+1, all simple paths to it have been considered.
        // A later strict improvement requires a cycle of negative total delta.
        // Edges leaving the component always increase rank, so back_target
        // flags are local to one component and never need a chunk-wide reset.
        let mut feedback = 0;
        for &i in component {
            for (target, _) in self.edges(i) {
                if state[target].rank <= state[i].rank && !state[target].back_target {
                    state[target].back_target = true;
                    feedback += 1;
                }
            }
        }
        for sweep in 0..=feedback {
            #[cfg(test)]
            growth::record(|c| c.sweeps += 1);
            let mut repeat = false;
            for &i in component {
                let Some(depth) = state[i].depth else {
                    continue;
                };
                #[cfg(test)]
                growth::record(|c| c.transfers += 1);
                let inst = &self.code[i];
                let after = successor_depth(inst, depth)?;
                for (target, extra) in self.edges(i) {
                    let incoming = after.checked_add(extra).ok_or_else(|| {
                        format!(
                            "{:?} at offset {} overflows stack depth for handler clause entry",
                            inst.instr.op, inst.instr.offset
                        )
                    })?;
                    if state[target].depth.is_some_and(|old| old <= incoming) {
                        continue;
                    }
                    state[target].depth = Some(incoming);
                    if state[target].rank <= state[i].rank {
                        if sweep == feedback {
                            return Err(format!(
                                "{:?} at offset {} reveals a stack-draining cycle (depth decreases at offset {})",
                                inst.instr.op, inst.instr.offset, self.code[target].instr.offset
                            ));
                        }
                        repeat = true;
                    }
                }
            }
            if !repeat {
                break;
            }
        }
        Ok(())
    }
}

fn successor_depth(inst: &VerifiedInst, depth: usize) -> Result<usize, String> {
    for clause in inst.instr.operands.handler_clauses() {
        #[cfg(test)]
        growth::record(|c| c.clauses += 1);
        if let HandlerClause::Provider { slot, .. } = *clause
            && usize::from(slot) >= depth
        {
            return Err(format!(
                "{:?} at offset {} names provider closure slot {slot}, but the stack depth is {depth}",
                inst.instr.op, inst.instr.offset
            ));
        }
    }
    let (min_depth, delta) = match inst.stack {
        StackRule::Exact { min_depth, delta } => (min_depth, delta),
        StackRule::Terminal { min_depth } => (min_depth, 0),
    };
    if depth < min_depth {
        return Err(format!(
            "{:?} at offset {} requires stack depth >= {}, but verifier reached it with depth {}",
            inst.instr.op, inst.instr.offset, min_depth, depth
        ));
    }
    depth.checked_add_signed(delta).ok_or_else(|| {
        let reason = if delta < 0 {
            format!("underflows stack depth while applying verifier delta {delta}")
        } else {
            "overflows stack depth".to_owned()
        };
        format!(
            "{:?} at offset {} {reason}",
            inst.instr.op, inst.instr.offset
        )
    })
}
