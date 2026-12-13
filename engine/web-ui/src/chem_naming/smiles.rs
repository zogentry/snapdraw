use super::MolGraph;

#[allow(clippy::too_many_arguments)]
fn dfs(
    u: usize,
    g: &MolGraph,
    visited: &mut [bool],
    order_in_dfs: &mut [usize],
    parent: &mut [usize],
    tree_children: &mut [Vec<(usize, u8)>],
    closures: &mut [Vec<(usize, u8)>],
    closure_id: &mut usize,
    step: &mut usize,
) {
    visited[u] = true;
    *step += 1;
    order_in_dfs[u] = *step;
    let mut nbs = g.adj[u].clone();
    nbs.sort_by_key(|&(v, _)| (g.adj[v].len(), v));
    for (v, ord) in nbs {
        if !visited[v] {
            parent[v] = u;
            tree_children[u].push((v, ord));
            dfs(
                v,
                g,
                visited,
                order_in_dfs,
                parent,
                tree_children,
                closures,
                closure_id,
                step,
            );
        } else if v != parent[u] && order_in_dfs[v] < order_in_dfs[u] {
            *closure_id += 1;
            let cid = *closure_id;
            closures[u].push((cid, ord));
            closures[v].push((cid, 0));
        }
    }
}

fn emit(
    u: usize,
    g: &MolGraph,
    tree_children: &[Vec<(usize, u8)>],
    closures: &[Vec<(usize, u8)>],
    out: &mut String,
) {
    let a = &g.atoms[u];
    let arom = g.aromatic[u];
    let sym = if arom && matches!(a.element.as_str(), "C" | "N" | "O" | "S" | "P") {
        a.element.to_lowercase()
    } else {
        a.element.clone()
    };
    let organic = matches!(
        a.element.as_str(),
        "B" | "C" | "N" | "O" | "P" | "S" | "F" | "Cl" | "Br" | "I"
    );
    let needs_brackets =
        !organic || a.charge != 0 || (arom && a.element == "N" && g.implicit_h[u] > 0);
    if needs_brackets {
        out.push('[');
        out.push_str(&sym);
        if g.implicit_h[u] == 1 {
            out.push('H');
        } else if g.implicit_h[u] > 1 {
            out.push('H');
            out.push_str(&g.implicit_h[u].to_string());
        }
        if a.charge > 0 {
            out.push('+');
            if a.charge > 1 {
                out.push_str(&a.charge.to_string());
            }
        } else if a.charge < 0 {
            out.push('-');
            if a.charge < -1 {
                out.push_str(&(-a.charge).to_string());
            }
        }
        out.push(']');
    } else {
        out.push_str(&sym);
    }
    for &(cid, ord) in &closures[u] {
        if ord == 2 && !arom {
            out.push('=');
        } else if ord == 3 {
            out.push('#');
        }
        if cid >= 10 {
            out.push('%');
        }
        out.push_str(&cid.to_string());
    }
    let children = &tree_children[u];
    for (idx, &(v, ord)) in children.iter().enumerate() {
        let is_last = idx + 1 == children.len();
        if !is_last {
            out.push('(');
        }
        if !(arom && g.aromatic[v]) {
            if ord == 2 {
                out.push('=');
            } else if ord == 3 {
                out.push('#');
            }
        }
        emit(v, g, tree_children, closures, out);
        if !is_last {
            out.push(')');
        }
    }
}

impl MolGraph {
    pub(super) fn to_smiles(&self) -> String {
        if self.atoms.is_empty() {
            return String::new();
        }
        // Start from a terminal heteroatom or terminal carbon if available for cleaner SMILES.
        let start = (0..self.atoms.len())
            .min_by_key(|&i| {
                let deg = self.adj[i].len();
                let is_c = if self.atoms[i].element == "C" { 1 } else { 0 };
                (deg, is_c, i)
            })
            .unwrap_or(0);

        // Precompute DFS tree and back-edges (ring closures).
        let n = self.atoms.len();
        let mut visited = vec![false; n];
        let mut order_in_dfs = vec![0usize; n];
        let mut parent = vec![usize::MAX; n];
        let mut tree_children: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
        let mut closures: Vec<Vec<(usize, u8)>> = vec![Vec::new(); n];
        let mut closure_id = 0usize;
        let mut step = 0usize;

        dfs(
            start,
            self,
            &mut visited,
            &mut order_in_dfs,
            &mut parent,
            &mut tree_children,
            &mut closures,
            &mut closure_id,
            &mut step,
        );

        let mut out = String::new();
        emit(start, self, &tree_children, &closures, &mut out);
        out
    }
}
