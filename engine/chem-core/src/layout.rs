//! Deterministic 2D chemical structure coordinate generation, bond-length
//! normalization, and in-place 2D structure beautification (`Clean 2D`).
//!
//! Zero external dependencies; used by [`crate::import`] when decoding 0D
//! formats (SMILES / 0D MOL) and by `transform.cleanup`.

use crate::model::{AtomId, AtomNode, BondEdge, BondOrder, SceneSnapshot};
use crate::scene::DEFAULT_BOND_LENGTH;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::f64::consts::PI;

/// Canonical single bond length on the SnapDraw canvas (`27.0` world units).
pub const CANONICAL_BOND_LENGTH: f64 = DEFAULT_BOND_LENGTH;

#[derive(Clone, Copy)]
struct AdjEdge {
    to: usize,
    order: BondOrder,
}

fn component_indices(
    atom_count: usize,
    by_id: &HashMap<AtomId, usize>,
    bonds: &[BondEdge],
) -> Vec<Vec<usize>> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); atom_count];
    for b in bonds {
        if let (Some(&u), Some(&v)) = (by_id.get(&b.a), by_id.get(&b.b)) {
            if u != v {
                adj[u].push(v);
                adj[v].push(u);
            }
        }
    }
    let mut visited = vec![false; atom_count];
    let mut components = Vec::new();
    for start in 0..atom_count {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut comp = Vec::new();
        let mut q = VecDeque::new();
        q.push_back(start);
        while let Some(u) = q.pop_front() {
            comp.push(u);
            for &v in &adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    q.push_back(v);
                }
            }
        }
        comp.sort_unstable();
        components.push(comp);
    }
    components
}

/// Find small fundamental rings (`len` in `3..=8`) ordered along cycle traversal.
fn find_small_cycles(adj: &[Vec<AdjEdge>]) -> Vec<Vec<usize>> {
    let n = adj.len();
    let mut seen_sets: BTreeSet<Vec<usize>> = BTreeSet::new();
    let mut cycles: Vec<Vec<usize>> = Vec::new();

    for u in 0..n {
        for edge in &adj[u] {
            let v = edge.to;
            if u >= v {
                continue;
            }
            // Shortest path between u and v excluding direct edge (u, v)
            let mut prev: Vec<Option<usize>> = vec![None; n];
            let mut dist: Vec<usize> = vec![usize::MAX; n];
            let mut q = VecDeque::new();
            dist[u] = 0;
            q.push_back(u);
            while let Some(curr) = q.pop_front() {
                if curr == v || dist[curr] >= 7 {
                    continue;
                }
                for next_edge in &adj[curr] {
                    let nxt = next_edge.to;
                    if (curr == u && nxt == v) || (curr == v && nxt == u) {
                        continue;
                    }
                    if dist[nxt] == usize::MAX {
                        dist[nxt] = dist[curr] + 1;
                        prev[nxt] = Some(curr);
                        q.push_back(nxt);
                    }
                }
            }
            if dist[v] < 8 {
                let mut ring = Vec::new();
                let mut cur = Some(v);
                while let Some(node) = cur {
                    ring.push(node);
                    cur = prev[node];
                }
                if ring.len() >= 3 && ring.len() <= 8 && ring.last() == Some(&u) {
                    let mut canon = ring.clone();
                    canon.sort_unstable();
                    if seen_sets.insert(canon) {
                        cycles.push(ring);
                    }
                }
            }
        }
    }

    cycles.sort_by_key(|c| (c.len(), c.iter().copied().min().unwrap_or(0)));
    cycles
}

fn polygon_radius(sides: usize, bond_len: f64) -> f64 {
    let n = sides.max(3) as f64;
    bond_len / (2.0 * (PI / n).sin())
}

fn place_regular_polygon(
    coords: &mut [(f64, f64)],
    placed: &mut [bool],
    ring: &[usize],
    bond_len: f64,
) {
    let k = ring.len();
    let r = polygon_radius(k, bond_len);
    let step = (2.0 * PI) / (k as f64);
    let offset = -PI / 2.0 + if k.is_multiple_of(2) { step * 0.5 } else { 0.0 };
    for (i, &idx) in ring.iter().enumerate() {
        let ang = offset + (i as f64) * step;
        coords[idx] = (r * ang.cos(), r * ang.sin());
        placed[idx] = true;
    }
}

fn attach_fused_ring(
    coords: &mut [(f64, f64)],
    placed: &mut [bool],
    ring: &[usize],
    bond_len: f64,
) -> bool {
    let k = ring.len();
    // Look for two consecutive ring vertices that are already placed
    let mut shared_pair: Option<(usize, usize)> = None;
    for pos in 0..k {
        let u = ring[pos];
        let v = ring[(pos + 1) % k];
        if placed[u] && placed[v] {
            shared_pair = Some((pos, (pos + 1) % k));
            break;
        }
    }
    let Some((pos_a, pos_b)) = shared_pair else {
        return false;
    };

    let pa = coords[ring[pos_a]];
    let pb = coords[ring[pos_b]];
    let mx = 0.5 * (pa.0 + pb.0);
    let my = 0.5 * (pa.1 + pb.1);
    let dx = pb.0 - pa.0;
    let dy = pb.1 - pa.1;
    let edge_len = dx.hypot(dy).max(1e-6);
    let n1 = (-dy / edge_len, dx / edge_len);
    let n2 = (dy / edge_len, -dx / edge_len);

    // Push outward away from placed centroid of adjacent vertices
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    let mut cnt = 0usize;
    for (i, &is_placed) in placed.iter().enumerate() {
        if is_placed && !ring.contains(&i) {
            sum_x += coords[i].0;
            sum_y += coords[i].1;
            cnt += 1;
        }
    }
    let out_norm = if cnt > 0 {
        let cx = sum_x / cnt as f64;
        let cy = sum_y / cnt as f64;
        let dot1 = n1.0 * (mx - cx) + n1.1 * (my - cy);
        let dot2 = n2.0 * (mx - cx) + n2.1 * (my - cy);
        if dot1 >= dot2 {
            n1
        } else {
            n2
        }
    } else {
        n1
    };

    let eff_len = edge_len.max(bond_len * 0.7);
    let r = polygon_radius(k, eff_len);
    let apothem = eff_len / (2.0 * (PI / k as f64).tan());
    let center = (mx + out_norm.0 * apothem, my + out_norm.1 * apothem);

    let ang_a = (pa.1 - center.1).atan2(pa.0 - center.0);
    let ang_b = (pb.1 - center.1).atan2(pb.0 - center.0);
    let mut diff = ang_b - ang_a;
    while diff <= -PI {
        diff += 2.0 * PI;
    }
    while diff > PI {
        diff -= 2.0 * PI;
    }
    let sign = if diff >= 0.0 { 1.0 } else { -1.0 };
    let step = sign * (2.0 * PI / k as f64);

    for step_idx in 1..k {
        let ring_pos = (pos_a + step_idx) % k;
        let atom_idx = ring[ring_pos];
        if !placed[atom_idx] {
            let ang = ang_a + (step_idx as f64) * step;
            coords[atom_idx] = (center.0 + r * ang.cos(), center.1 + r * ang.sin());
            placed[atom_idx] = true;
        }
    }
    true
}

fn attach_spiro_ring(
    coords: &mut [(f64, f64)],
    placed: &mut [bool],
    adj: &[Vec<AdjEdge>],
    ring: &[usize],
    bond_len: f64,
) -> bool {
    let k = ring.len();
    let Some((anchor_pos, &anchor)) = ring.iter().enumerate().find(|(_, &idx)| placed[idx]) else {
        return false;
    };
    if ring.iter().filter(|&&idx| placed[idx]).count() != 1 {
        return false;
    }

    let p = coords[anchor];
    let mut vx = 0.0;
    let mut vy = 0.0;
    let mut cnt = 0usize;
    for edge in &adj[anchor] {
        if placed[edge.to] {
            vx += p.0 - coords[edge.to].0;
            vy += p.1 - coords[edge.to].1;
            cnt += 1;
        }
    }
    let out_ang = if cnt > 0 && vx.hypot(vy) > 1e-4 {
        vy.atan2(vx)
    } else {
        0.0
    };
    let r = polygon_radius(k, bond_len);
    let center = (p.0 + r * out_ang.cos(), p.1 + r * out_ang.sin());
    let start_ang = (p.1 - center.1).atan2(p.0 - center.0);
    let step = (2.0 * PI) / (k as f64);
    for offset in 1..k {
        let atom_idx = ring[(anchor_pos + offset) % k];
        if !placed[atom_idx] {
            let ang = start_ang + (offset as f64) * step;
            coords[atom_idx] = (center.0 + r * ang.cos(), center.1 + r * ang.sin());
            placed[atom_idx] = true;
        }
    }
    true
}

fn min_distance_to_placed(
    cand: (f64, f64),
    skip_idx: usize,
    coords: &[(f64, f64)],
    placed: &[bool],
) -> f64 {
    let mut best = f64::INFINITY;
    for (idx, &is_placed) in placed.iter().enumerate() {
        if is_placed && idx != skip_idx {
            let d = (coords[idx].0 - cand.0).hypot(coords[idx].1 - cand.1);
            if d < best {
                best = d;
            }
        }
    }
    best
}

fn build_component_adjacency(
    comp: &[usize],
    global_by_id: &HashMap<AtomId, usize>,
    bonds: &[BondEdge],
) -> Vec<Vec<AdjEdge>> {
    let n = comp.len();
    let mut local_idx_of_global = HashMap::with_capacity(n);
    for (li, &gi) in comp.iter().enumerate() {
        local_idx_of_global.insert(gi, li);
    }

    let mut adj: Vec<Vec<AdjEdge>> = vec![Vec::new(); n];
    for b in bonds {
        if let (Some(&gu), Some(&gv)) = (global_by_id.get(&b.a), global_by_id.get(&b.b)) {
            if let (Some(&u), Some(&v)) =
                (local_idx_of_global.get(&gu), local_idx_of_global.get(&gv))
            {
                if u != v {
                    adj[u].push(AdjEdge {
                        to: v,
                        order: b.order,
                    });
                    adj[v].push(AdjEdge {
                        to: u,
                        order: b.order,
                    });
                }
            }
        }
    }
    for nbrs in &mut adj {
        nbrs.sort_by_key(|e| e.to);
    }
    adj
}

fn attach_remaining_rings(
    adj: &[Vec<AdjEdge>],
    cycles: &[Vec<usize>],
    coords: &mut [(f64, f64)],
    placed: &mut [bool],
) {
    let mut remaining: Vec<&Vec<usize>> = cycles.iter().collect();
    let mut progress = true;
    while progress && !remaining.is_empty() {
        progress = false;
        let mut still = Vec::new();
        for ring in remaining {
            if ring.iter().all(|&idx| placed[idx]) {
                continue;
            }
            if attach_fused_ring(coords, placed, ring, CANONICAL_BOND_LENGTH)
                || attach_spiro_ring(coords, placed, adj, ring, CANONICAL_BOND_LENGTH)
            {
                progress = true;
            } else {
                still.push(ring);
            }
        }
        remaining = still;
    }
}

fn seed_component_backbone(adj: &[Vec<AdjEdge>], coords: &mut [(f64, f64)], placed: &mut [bool]) {
    let cycles = find_small_cycles(adj);
    if let Some(first_ring) = cycles.first() {
        place_regular_polygon(coords, placed, first_ring, CANONICAL_BOND_LENGTH);
        attach_remaining_rings(adj, &cycles[1..], coords, placed);
        return;
    }

    // Purely acyclic component: seed root and first neighbor cleanly for horizontal zig-zag
    let root = 0usize;
    coords[root] = (0.0, 0.0);
    placed[root] = true;
    if let Some(first) = adj[root].first() {
        let init_angle =
            if first.order == BondOrder::Triple || adj[root].len() == 4 || adj[first.to].len() == 4
            {
                0.0
            } else {
                -PI / 6.0
            };
        coords[first.to] = (
            CANONICAL_BOND_LENGTH * init_angle.cos(),
            CANONICAL_BOND_LENGTH * init_angle.sin(),
        );
        placed[first.to] = true;
    }
}

fn choose_single_parent_angle(
    u: usize,
    in_ang: f64,
    in_order: BondOrder,
    nbr_order: BondOrder,
    parity: i32,
    coords: &[(f64, f64)],
    placed: &[bool],
) -> f64 {
    let is_linear = in_order == BondOrder::Triple
        || nbr_order == BondOrder::Triple
        || (in_order == BondOrder::Double && nbr_order == BondOrder::Double);
    if is_linear {
        return in_ang + PI;
    }
    let c1 = in_ang + 2.0 * PI / 3.0;
    let c2 = in_ang - 2.0 * PI / 3.0;
    let pref = if parity >= 0 { [c1, c2] } else { [c2, c1] };
    let candidates = [
        pref[0],
        pref[1],
        in_ang + PI,
        in_ang + PI / 2.0,
        in_ang - PI / 2.0,
    ];
    let mut best_ang = candidates[0];
    let mut best_score = f64::NEG_INFINITY;
    for (ci, &ang) in candidates.iter().enumerate() {
        let cand = (
            coords[u].0 + CANONICAL_BOND_LENGTH * ang.cos(),
            coords[u].1 + CANONICAL_BOND_LENGTH * ang.sin(),
        );
        let min_d = min_distance_to_placed(cand, u, coords, placed);
        let clear_d = min_d.min(CANONICAL_BOND_LENGTH * 1.15);
        // Slight preference for alternating horizontal zig-zag when both clear
        let zig_bonus = match ci {
            0 => 2.0,
            1 => 1.0,
            _ => 0.0,
        };
        let score = clear_d + zig_bonus;
        if score > best_score {
            best_score = score;
            best_ang = ang;
        }
    }
    best_ang
}

fn choose_multi_parent_angle(
    u: usize,
    existing_angles: &[(f64, BondOrder)],
    coords: &[(f64, f64)],
    placed: &[bool],
) -> f64 {
    // Pick largest angular gap + fine-grained offsets around full circle
    let mut candidates = Vec::new();
    for i in 0..existing_angles.len() {
        let a1 = existing_angles[i].0;
        let mut a2 = existing_angles[(i + 1) % existing_angles.len()].0;
        if a2 <= a1 {
            a2 += 2.0 * PI;
        }
        candidates.push(0.5 * (a1 + a2));
    }
    for k in 0..12 {
        candidates.push((k as f64) * (PI / 6.0));
    }
    let mut best_ang = candidates[0];
    let mut best_score = f64::NEG_INFINITY;
    for &ang in &candidates {
        let cand = (
            coords[u].0 + CANONICAL_BOND_LENGTH * ang.cos(),
            coords[u].1 + CANONICAL_BOND_LENGTH * ang.sin(),
        );
        let min_d = min_distance_to_placed(cand, u, coords, placed);
        if min_d > best_score {
            best_score = min_d;
            best_ang = ang;
        }
    }
    best_ang
}

fn choose_substituent_angle(
    u: usize,
    nbr_order: BondOrder,
    parity: i32,
    neighbors: &[AdjEdge],
    coords: &[(f64, f64)],
    placed: &[bool],
) -> f64 {
    let mut existing_angles: Vec<(f64, BondOrder)> = neighbors
        .iter()
        .filter(|e| placed[e.to])
        .map(|e| {
            let dx = coords[e.to].0 - coords[u].0;
            let dy = coords[e.to].1 - coords[u].1;
            (dy.atan2(dx), e.order)
        })
        .collect();
    existing_angles.sort_by(|a, b| a.0.total_cmp(&b.0));

    match existing_angles.len() {
        0 => -PI / 6.0,
        1 => {
            let (in_ang, in_order) = existing_angles[0];
            choose_single_parent_angle(u, in_ang, in_order, nbr_order, parity, coords, placed)
        }
        _ => choose_multi_parent_angle(u, &existing_angles, coords, placed),
    }
}

fn place_tetrahedral_substituents(
    u: usize,
    adj: &[Vec<AdjEdge>],
    unplaced_nbrs: &[AdjEdge],
    coords: &mut [(f64, f64)],
    placed: &mut [bool],
    queue: &mut VecDeque<(usize, i32)>,
    parity: i32,
) -> bool {
    if adj[u].len() != 4 {
        return false;
    }
    let mut existing: Vec<f64> = adj[u]
        .iter()
        .filter(|e| placed[e.to])
        .map(|e| (coords[e.to].1 - coords[u].1).atan2(coords[e.to].0 - coords[u].0))
        .collect();
    existing.sort_by(f64::total_cmp);

    if existing.len() == 1 && unplaced_nbrs.len() == 3 {
        let in_ang = existing[0];
        let mut ordered = unplaced_nbrs.to_vec();
        // Put the main single-bonded continuation (highest degree, single bond) straight ahead
        // and place double-bonded oxygens (e.g. -SO3-, -SO2R, -PO3^2-) perpendicular (+/-90 deg).
        let straight_idx = ordered
            .iter()
            .enumerate()
            .max_by_key(|(_, e)| {
                let is_single = i32::from(e.order == BondOrder::Single);
                let deg = adj[e.to].len() as i32;
                (is_single, deg)
            })
            .map_or(0, |(idx, _)| idx);
        let straight = ordered.remove(straight_idx);
        let assignments = [
            (straight, in_ang + PI),
            (ordered[0], in_ang - PI / 2.0),
            (ordered[1], in_ang + PI / 2.0),
        ];
        for (nbr, ang) in assignments {
            coords[nbr.to] = (
                coords[u].0 + CANONICAL_BOND_LENGTH * ang.cos(),
                coords[u].1 + CANONICAL_BOND_LENGTH * ang.sin(),
            );
            placed[nbr.to] = true;
            queue.push_back((nbr.to, -parity));
        }
        return true;
    }

    if existing.len() == 2 && unplaced_nbrs.len() == 2 {
        let gap1 = existing[1] - existing[0];
        let gap2 = 2.0 * PI - gap1;
        let (mid, big_gap) = if gap2 >= gap1 {
            (existing[1] + 0.5 * gap2, gap2)
        } else {
            (existing[0] + 0.5 * gap1, gap1)
        };
        let spread = (big_gap * 0.28).min(PI / 4.0);
        for (nbr, ang) in [
            (unplaced_nbrs[0], mid - spread),
            (unplaced_nbrs[1], mid + spread),
        ] {
            coords[nbr.to] = (
                coords[u].0 + CANONICAL_BOND_LENGTH * ang.cos(),
                coords[u].1 + CANONICAL_BOND_LENGTH * ang.sin(),
            );
            placed[nbr.to] = true;
            queue.push_back((nbr.to, -parity));
        }
        return true;
    }

    false
}

fn place_remaining_substituents(
    adj: &[Vec<AdjEdge>],
    coords: &mut [(f64, f64)],
    placed: &mut [bool],
) {
    let n = placed.len();
    let mut queue: VecDeque<(usize, i32)> = VecDeque::new();
    for (i, &is_placed) in placed.iter().enumerate().take(n) {
        if is_placed {
            queue.push_back((i, 1));
        }
    }

    while let Some((u, parity)) = queue.pop_front() {
        let unplaced_nbrs: Vec<AdjEdge> =
            adj[u].iter().copied().filter(|e| !placed[e.to]).collect();
        if !place_tetrahedral_substituents(
            u,
            adj,
            &unplaced_nbrs,
            coords,
            placed,
            &mut queue,
            parity,
        ) {
            for nbr in unplaced_nbrs {
                let chosen_angle =
                    choose_substituent_angle(u, nbr.order, parity, &adj[u], coords, placed);
                coords[nbr.to] = (
                    coords[u].0 + CANONICAL_BOND_LENGTH * chosen_angle.cos(),
                    coords[u].1 + CANONICAL_BOND_LENGTH * chosen_angle.sin(),
                );
                placed[nbr.to] = true;
                queue.push_back((nbr.to, -parity));
            }
        }

        if queue.is_empty() {
            if let Some(next_unplaced) = placed.iter().position(|&p| !p) {
                coords[next_unplaced] = (0.0, 0.0);
                placed[next_unplaced] = true;
                queue.push_back((next_unplaced, 1));
            }
        }
    }
}

fn recenter_component_atoms(
    comp: &[usize],
    coords: &[(f64, f64)],
    global_atoms: &mut [AtomNode],
    target_cx: f64,
    target_cy: f64,
) {
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in coords {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let dx = target_cx - 0.5 * (min_x + max_x);
    let dy = target_cy - 0.5 * (min_y + max_y);
    for (li, &gi) in comp.iter().enumerate() {
        global_atoms[gi].x = coords[li].0 + dx;
        global_atoms[gi].y = coords[li].1 + dy;
    }
}

fn layout_single_component(
    comp: &[usize],
    global_atoms: &mut [AtomNode],
    global_by_id: &HashMap<AtomId, usize>,
    bonds: &[BondEdge],
    target_cx: f64,
    target_cy: f64,
) {
    let n = comp.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        global_atoms[comp[0]].x = target_cx;
        global_atoms[comp[0]].y = target_cy;
        return;
    }

    let adj = build_component_adjacency(comp, global_by_id, bonds);
    let mut coords = vec![(0.0, 0.0); n];
    let mut placed = vec![false; n];
    seed_component_backbone(&adj, &mut coords, &mut placed);
    place_remaining_substituents(&adj, &mut coords, &mut placed);
    recenter_component_atoms(comp, &coords, global_atoms, target_cx, target_cy);
}

/// Generate clean 2D coordinates for all connected components in `atoms` & `bonds`,
/// packing multiple components side-by-side and centering at `(center_x, center_y)`.
pub fn layout_2d_graph(atoms: &mut [AtomNode], bonds: &[BondEdge], center_x: f64, center_y: f64) {
    if atoms.is_empty() {
        return;
    }
    let by_id: HashMap<AtomId, usize> = atoms.iter().enumerate().map(|(i, a)| (a.id, i)).collect();
    let components = component_indices(atoms.len(), &by_id, bonds);
    let mut cursor_x = 0.0;
    let gap = CANONICAL_BOND_LENGTH * 2.0;

    for comp in &components {
        layout_single_component(comp, atoms, &by_id, bonds, 0.0, 0.0);
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for &gi in comp {
            min_x = min_x.min(atoms[gi].x);
            max_x = max_x.max(atoms[gi].x);
        }
        let shift = cursor_x - min_x;
        for &gi in comp {
            atoms[gi].x += shift;
        }
        let width = (max_x - min_x).max(0.0);
        cursor_x += width + gap;
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for a in atoms.iter() {
        min_x = min_x.min(a.x);
        max_x = max_x.max(a.x);
        min_y = min_y.min(a.y);
        max_y = max_y.max(a.y);
    }
    let dx = center_x - 0.5 * (min_x + max_x);
    let dy = center_y - 0.5 * (min_y + max_y);
    for a in atoms.iter_mut() {
        a.x += dx;
        a.y += dy;
    }
}

/// Normalize external 2D coordinates (optionally flipping Y-up -> canvas Y-down),
/// scaling the median bond length to [`CANONICAL_BOND_LENGTH`], and centering on `(center_x, center_y)`.
/// Falls back to [`layout_2d_graph`] when coordinates are 0D / all coincident.
pub fn normalize_scene_scale(
    atoms: &mut [AtomNode],
    bonds: &[BondEdge],
    flip_y: bool,
    center_x: f64,
    center_y: f64,
) {
    if atoms.is_empty() {
        return;
    }
    let by_id: HashMap<AtomId, usize> = atoms.iter().enumerate().map(|(i, a)| (a.id, i)).collect();

    if flip_y {
        for a in atoms.iter_mut() {
            if a.y.is_finite() {
                a.y = -a.y;
            }
        }
    }

    let mut lengths: Vec<f64> = bonds
        .iter()
        .filter_map(|b| {
            let (&iu, &iv) = (by_id.get(&b.a)?, by_id.get(&b.b)?);
            let d = (atoms[iv].x - atoms[iu].x).hypot(atoms[iv].y - atoms[iu].y);
            (d.is_finite() && d > 1e-4).then_some(d)
        })
        .collect();

    let has_distinct_positions = if !lengths.is_empty() {
        true
    } else if atoms.len() >= 2 {
        let p0 = (atoms[0].x, atoms[0].y);
        atoms
            .iter()
            .skip(1)
            .any(|a| a.x.is_finite() && a.y.is_finite() && (a.x - p0.0).hypot(a.y - p0.1) > 1e-4)
    } else {
        atoms[0].x.is_finite() && atoms[0].y.is_finite()
    };

    if !has_distinct_positions || (!bonds.is_empty() && lengths.is_empty()) {
        layout_2d_graph(atoms, bonds, center_x, center_y);
        return;
    }

    if !lengths.is_empty() {
        lengths.sort_by(f64::total_cmp);
        let median = lengths[lengths.len() / 2];
        let scale = (CANONICAL_BOND_LENGTH / median).clamp(0.05, 500.0);
        for a in atoms.iter_mut() {
            a.x *= scale;
            a.y *= scale;
        }
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for a in atoms.iter() {
        min_x = min_x.min(a.x);
        max_x = max_x.max(a.x);
        min_y = min_y.min(a.y);
        max_y = max_y.max(a.y);
    }
    if min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite() {
        let dx = center_x - 0.5 * (min_x + max_x);
        let dy = center_y - 0.5 * (min_y + max_y);
        for a in atoms.iter_mut() {
            a.x += dx;
            a.y += dy;
        }
    }
}

/// Re-layout either components touched by `selected_atom_ids` (if non-empty) or
/// every connected component in `scene`, keeping each cleaned component centered
/// on its original centroid and using `CANONICAL_BOND_LENGTH` (`27.0` px).
#[must_use]
pub fn clean_scene_2d(
    scene: &SceneSnapshot,
    selected_atom_ids: Option<&HashSet<AtomId>>,
) -> SceneSnapshot {
    clean_scene_2d_with_bond_length(scene, selected_atom_ids, CANONICAL_BOND_LENGTH)
}

/// Re-layout either components touched by `selected_atom_ids` (if non-empty) or
/// every connected component in `scene` with an explicit target single-bond length.
#[must_use]
pub fn clean_scene_2d_with_bond_length(
    scene: &SceneSnapshot,
    selected_atom_ids: Option<&HashSet<AtomId>>,
    bond_length_px: f64,
) -> SceneSnapshot {
    let mut out = scene.clone();
    if out.atoms.is_empty() {
        return out;
    }
    let target_len = if bond_length_px.is_finite() && bond_length_px > 1.0 {
        bond_length_px.clamp(15.0, 40.0)
    } else {
        CANONICAL_BOND_LENGTH
    };
    let scale = target_len / CANONICAL_BOND_LENGTH;
    let by_id: HashMap<AtomId, usize> = out
        .atoms
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id, i))
        .collect();
    let components = component_indices(out.atoms.len(), &by_id, &out.bonds);
    let sel_filter = selected_atom_ids.filter(|s| !s.is_empty());

    for comp in components {
        if let Some(sel) = sel_filter {
            if !comp.iter().any(|&gi| sel.contains(&out.atoms[gi].id)) {
                continue;
            }
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &gi in &comp {
            min_x = min_x.min(out.atoms[gi].x);
            max_x = max_x.max(out.atoms[gi].x);
            min_y = min_y.min(out.atoms[gi].y);
            max_y = max_y.max(out.atoms[gi].y);
        }
        let cx = if min_x.is_finite() && max_x.is_finite() {
            0.5 * (min_x + max_x)
        } else {
            320.0
        };
        let cy = if min_y.is_finite() && max_y.is_finite() {
            0.5 * (min_y + max_y)
        } else {
            220.0
        };
        layout_single_component(&comp, &mut out.atoms, &by_id, &out.bonds, cx, cy);
        if (scale - 1.0).abs() > 1e-6 && comp.len() > 1 {
            for &gi in &comp {
                out.atoms[gi].x = cx + (out.atoms[gi].x - cx) * scale;
                out.atoms[gi].y = cy + (out.atoms[gi].y - cy) * scale;
            }
        }
    }
    out
}
