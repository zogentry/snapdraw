use std::collections::{HashSet, VecDeque};

use super::AtomInput;

pub(super) fn find_smallest_rings(n: usize, adj: &[Vec<(usize, u8)>]) -> Vec<Vec<usize>> {
    let mut unique: HashSet<Vec<usize>> = HashSet::new();
    let mut rings = Vec::new();
    for u in 0..n {
        for &(v, _) in &adj[u] {
            if u >= v {
                continue;
            }
            // BFS from u to v avoiding edge (u, v) to find shortest cycle through (u, v).
            let mut q = VecDeque::new();
            let mut prev = vec![usize::MAX; n];
            let mut dist = vec![usize::MAX; n];
            dist[u] = 0;
            q.push_back(u);
            while let Some(cur) = q.pop_front() {
                if cur == v || dist[cur] >= 8 {
                    continue;
                }
                for &(nb, _) in &adj[cur] {
                    if (cur == u && nb == v) || (cur == v && nb == u) {
                        continue;
                    }
                    if dist[nb] == usize::MAX {
                        dist[nb] = dist[cur] + 1;
                        prev[nb] = cur;
                        q.push_back(nb);
                    }
                }
            }
            if dist[v] != usize::MAX && dist[v] >= 2 {
                let mut cycle = vec![v];
                let mut cur = v;
                while cur != u {
                    cur = prev[cur];
                    cycle.push(cur);
                }
                let mut key = cycle.clone();
                key.sort_unstable();
                if unique.insert(key) {
                    rings.push(cycle);
                }
            }
        }
    }
    rings
}

pub(super) fn is_ring_aromatic(
    ring: &[usize],
    atoms: &[AtomInput],
    adj: &[Vec<(usize, u8)>],
    implicit_h: &[u32],
    known_aromatic: &[bool],
) -> bool {
    let len = ring.len();
    if len != 5 && len != 6 {
        return false;
    }
    let mut pi_electrons = 0u32;
    let ring_set: HashSet<usize> = ring.iter().copied().collect();
    for &u in ring {
        let el = atoms[u].element.as_str();
        let has_ring_double = adj[u]
            .iter()
            .any(|&(nb, ord)| ord == 2 && ring_set.contains(&nb));
        match el {
            "C" => {
                if has_ring_double || known_aromatic[u] {
                    pi_electrons += 1;
                } else {
                    return false;
                }
            }
            "N" => {
                if has_ring_double {
                    pi_electrons += 1;
                } else if implicit_h[u] >= 1 || adj[u].len() == 3 {
                    pi_electrons += 2;
                } else if known_aromatic[u] {
                    pi_electrons += 1;
                } else {
                    return false;
                }
            }
            "O" | "S" if !has_ring_double => pi_electrons += 2,
            _ => return false,
        }
    }
    // Hückel 4n+2 rule (6 pi electrons for 5- and 6-membered rings).
    pi_electrons == 6
}
