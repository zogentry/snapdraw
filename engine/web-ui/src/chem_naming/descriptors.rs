use std::collections::BTreeMap;

use super::MolGraph;

fn atomic_mass(el: &str) -> f64 {
    match el {
        "H" => 1.008,
        "B" => 10.81,
        "C" => 12.011,
        "N" => 14.007,
        "O" => 15.999,
        "F" => 18.998,
        "Si" => 28.085,
        "P" => 30.974,
        "S" => 32.06,
        "Cl" => 35.45,
        "Br" => 79.904,
        "I" => 126.904,
        _ => 12.011,
    }
}

fn monoisotopic_mass(el: &str) -> f64 {
    match el {
        "H" => 1.007825032,
        "B" => 11.00930536,
        "C" => 12.000000,
        "N" => 14.003074005,
        "O" => 15.994914620,
        "F" => 18.998403163,
        "Si" => 27.976926535,
        "P" => 30.973761998,
        "S" => 31.972071174,
        "Cl" => 34.968852682,
        "Br" => 78.9183376,
        "I" => 126.9044719,
        _ => atomic_mass(el),
    }
}

pub(super) fn standard_valence(el: &str) -> i32 {
    match el {
        "H" | "F" | "Cl" | "Br" | "I" => 1,
        "O" | "S" => 2,
        "N" | "P" | "B" => 3,
        "C" | "Si" => 4,
        _ => 0,
    }
}

#[derive(Clone, Copy)]
struct AtomBondStats {
    h_count: u32,
    heavy_deg: usize,
    single_cnt: usize,
    double_cnt: usize,
    triple_cnt: usize,
    in_3ring: bool,
}

fn oxygen_tpsa_contrib(charge: i32, arom: bool, s: AtomBondStats) -> f64 {
    if charge < 0 {
        23.06
    } else if arom {
        13.14
    } else if s.in_3ring && s.single_cnt == 2 && s.h_count == 0 {
        12.53
    } else if s.double_cnt == 1 && s.heavy_deg == 1 && s.h_count == 0 {
        17.07
    } else if s.single_cnt == 1 && s.h_count >= 1 {
        20.23
    } else if s.single_cnt >= 2 && s.h_count == 0 {
        9.23
    } else if s.h_count >= 1 {
        20.23
    } else {
        9.23
    }
}

fn aromatic_nitrogen_tpsa(graph: &MolGraph, idx: usize, charge: i32, s: AtomBondStats) -> f64 {
    if charge > 0 && s.h_count >= 1 {
        14.14
    } else if charge > 0 {
        3.88
    } else if s.h_count >= 1 {
        15.79
    } else if s.heavy_deg >= 3 && graph.adj[idx].iter().all(|&(_, o)| o == 1) {
        4.93
    } else {
        12.89
    }
}

fn cationic_nitrogen_tpsa(graph: &MolGraph, idx: usize, h_count: u32) -> f64 {
    let o_neighbors = graph.adj[idx]
        .iter()
        .filter(|&&(nb, _)| graph.atoms[nb].element == "O")
        .count();
    if o_neighbors >= 2 {
        11.68
    } else if h_count >= 3 {
        27.64
    } else if h_count == 2 {
        16.61
    } else if h_count == 1 {
        4.44
    } else {
        0.0
    }
}

fn neutral_nitrogen_tpsa(s: AtomBondStats) -> f64 {
    if s.triple_cnt == 1 && s.heavy_deg == 1 && s.h_count == 0 {
        23.79
    } else if s.double_cnt >= 1 {
        if s.heavy_deg == 1 && s.h_count >= 1 {
            23.85
        } else if s.heavy_deg >= 2 && s.h_count == 0 {
            12.36
        } else {
            13.60
        }
    } else if s.in_3ring && s.h_count == 0 {
        3.01
    } else if s.in_3ring && s.h_count >= 1 {
        21.94
    } else {
        match s.h_count {
            0 => 3.24,
            1 => 12.03,
            _ => 26.02,
        }
    }
}

fn nitrogen_tpsa_contrib(graph: &MolGraph, idx: usize, charge: i32, s: AtomBondStats) -> f64 {
    if graph.aromatic[idx] {
        aromatic_nitrogen_tpsa(graph, idx, charge, s)
    } else if charge > 0 {
        cationic_nitrogen_tpsa(graph, idx, s.h_count)
    } else {
        neutral_nitrogen_tpsa(s)
    }
}

fn is_hetero_element(el: &str) -> bool {
    matches!(el, "N" | "O" | "S" | "P" | "F" | "Cl" | "Br" | "I")
}

fn has_carbonyl_o(graph: &MolGraph, idx: usize) -> bool {
    graph.adj[idx]
        .iter()
        .any(|&(nb, ord)| ord == 2 && graph.atoms[nb].element == "O")
}

fn aromatic_carbon_clogp(
    graph: &MolGraph,
    idx: usize,
    h_count: u32,
    hetero_nbs: &[(usize, u8)],
) -> f64 {
    let h_term = f64::from(h_count) * 0.1230;
    if h_count > 0 {
        0.1581 + h_term
    } else if hetero_nbs.is_empty() {
        let arom_nbs = graph.adj[idx]
            .iter()
            .filter(|&&(nb, _)| graph.aromatic[nb])
            .count();
        if arom_nbs >= 3 {
            0.2955
        } else {
            0.2640
        }
    } else if hetero_nbs.iter().any(|&(nb, _)| {
        matches!(
            graph.atoms[nb].element.as_str(),
            "O" | "Cl" | "Br" | "I" | "F" | "S"
        )
    }) {
        0.5437
    } else {
        0.1360
    }
}

fn carbon_clogp_contrib(
    graph: &MolGraph,
    idx: usize,
    s: AtomBondStats,
    hetero_nbs: &[(usize, u8)],
) -> f64 {
    if graph.aromatic[idx] {
        return aromatic_carbon_clogp(graph, idx, s.h_count, hetero_nbs);
    }
    let h_term = f64::from(s.h_count) * 0.1230;
    if s.triple_cnt > 0 {
        0.0017 + h_term
    } else if s.double_cnt > 0 {
        let base = if hetero_nbs.iter().any(|&(_, ord)| ord == 2) {
            let single_hetero = hetero_nbs.iter().any(|&(_, ord)| ord == 1);
            if single_hetero {
                -0.0300
            } else {
                0.1360
            }
        } else if hetero_nbs.is_empty() {
            if s.h_count > 0 {
                0.1551
            } else {
                0.2640
            }
        } else {
            0.0813
        };
        base + h_term
    } else if hetero_nbs.is_empty() {
        let base = if s.h_count >= 2 {
            0.1441
        } else if s.h_count == 1 {
            -0.2035
        } else {
            -0.2051
        };
        base + h_term
    } else {
        -0.2051 + h_term
    }
}

fn hydrogen_clogp_contrib(graph: &MolGraph, idx: usize) -> f64 {
    let Some(&(nb, _)) = graph.adj[idx].first() else {
        return 0.0;
    };
    match graph.atoms[nb].element.as_str() {
        "O" => {
            let acid_o = graph.adj[nb]
                .iter()
                .any(|&(c_nb, _)| has_carbonyl_o(graph, c_nb));
            if acid_o {
                0.2980
            } else {
                -0.2677
            }
        }
        "N" => 0.2142,
        "C" => 0.1230,
        _ => 0.0,
    }
}

fn oxygen_clogp_contrib(
    graph: &MolGraph,
    idx: usize,
    charge: i32,
    s: AtomBondStats,
    attached_carbonyl: bool,
) -> f64 {
    let implicit_h_term = if attached_carbonyl {
        f64::from(graph.implicit_h[idx]) * 0.2980
    } else {
        f64::from(graph.implicit_h[idx]) * -0.2677
    };
    let base = if charge < 0 {
        -0.7000
    } else if graph.aromatic[idx] {
        0.1552
    } else if s.double_cnt == 1 && s.heavy_deg == 1 {
        -0.3910
    } else if s.h_count >= 1 {
        -0.2893
    } else {
        -0.4195
    };
    base + implicit_h_term
}

fn nitrogen_clogp_contrib(graph: &MolGraph, idx: usize, charge: i32, s: AtomBondStats) -> f64 {
    let implicit_h_term = f64::from(graph.implicit_h[idx]) * 0.2142;
    let base = if s.triple_cnt == 1 {
        -0.5666
    } else if charge > 0 {
        -0.1000
    } else if graph.aromatic[idx] {
        if s.h_count >= 1 || (s.heavy_deg >= 3 && graph.adj[idx].iter().all(|&(_, o)| o == 1)) {
            -0.4458
        } else {
            -0.3239
        }
    } else {
        -0.3187
    };
    base + implicit_h_term
}

fn halogen_or_chalcogen_clogp(el: &str) -> f64 {
    match el {
        "F" => 0.4118,
        "Cl" => 0.6895,
        "Br" => 0.8456,
        "I" => 0.8885,
        "S" => 0.6482,
        "P" => 0.8612,
        _ => 0.0,
    }
}

impl MolGraph {
    pub(super) fn formula_and_mw(&self) -> (String, f64) {
        let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
        let mut mw = 0.0;
        let mut total_h = 0u32;
        for (i, a) in self.atoms.iter().enumerate() {
            *counts.entry(a.element.as_str()).or_insert(0) += 1;
            mw += atomic_mass(&a.element);
            total_h += self.implicit_h[i];
        }
        if total_h > 0 {
            *counts.entry("H").or_insert(0) += total_h;
            mw += total_h as f64 * atomic_mass("H");
        }
        let mut out = String::new();
        if let Some(&c) = counts.get("C") {
            out.push('C');
            if c > 1 {
                out.push_str(&c.to_string());
            }
            if let Some(&h) = counts.get("H") {
                out.push('H');
                if h > 1 {
                    out.push_str(&h.to_string());
                }
            }
            for (el, &cnt) in &counts {
                if *el == "C" || *el == "H" {
                    continue;
                }
                out.push_str(el);
                if cnt > 1 {
                    out.push_str(&cnt.to_string());
                }
            }
        } else {
            for (el, &cnt) in &counts {
                out.push_str(el);
                if cnt > 1 {
                    out.push_str(&cnt.to_string());
                }
            }
        }
        (out, (mw * 10000.0).round() / 10000.0)
    }

    pub(super) fn exact_mass(&self) -> f64 {
        let mut mass = 0.0;
        let mut implicit_h_total = 0u32;
        for (i, a) in self.atoms.iter().enumerate() {
            mass += monoisotopic_mass(&a.element);
            implicit_h_total += self.implicit_h[i];
        }
        mass += f64::from(implicit_h_total) * monoisotopic_mass("H");
        (mass * 1_000_000.0).round() / 1_000_000.0
    }

    fn atom_bond_stats(&self, i: usize) -> AtomBondStats {
        let mut h_count = self.implicit_h[i];
        let mut heavy_deg = 0usize;
        let mut single_cnt = 0usize;
        let mut double_cnt = 0usize;
        let mut triple_cnt = 0usize;
        for &(nb, ord) in &self.adj[i] {
            if self.atoms[nb].element == "H" {
                h_count += 1;
            } else {
                heavy_deg += 1;
                match ord {
                    1 => single_cnt += 1,
                    2 => double_cnt += 1,
                    3 => triple_cnt += 1,
                    _ => {}
                }
            }
        }
        let in_3ring = self.rings.iter().any(|r| r.len() == 3 && r.contains(&i));
        AtomBondStats {
            h_count,
            heavy_deg,
            single_cnt,
            double_cnt,
            triple_cnt,
            in_3ring,
        }
    }

    /// Topological Polar Surface Area via Ertl, Rohde & Selzer (2000) N/O fragment rules.
    pub(super) fn ertl_tpsa(&self) -> f64 {
        let mut total: f64 = 0.0;
        for (i, a) in self.atoms.iter().enumerate() {
            let stats = self.atom_bond_stats(i);
            total += match a.element.as_str() {
                "O" => oxygen_tpsa_contrib(a.charge, self.aromatic[i], stats),
                "N" => nitrogen_tpsa_contrib(self, i, a.charge, stats),
                _ => 0.0,
            };
        }
        (total * 100.0).round() / 100.0
    }

    /// Wildman & Crippen (1999) atom-fragment cLogP estimator.
    pub(super) fn wildman_crippen_clogp(&self) -> f64 {
        let mut total = 0.0;
        for (i, a) in self.atoms.iter().enumerate() {
            let stats = self.atom_bond_stats(i);
            let hetero_nbs: Vec<(usize, u8)> = self.adj[i]
                .iter()
                .copied()
                .filter(|&(nb, _)| is_hetero_element(&self.atoms[nb].element))
                .collect();
            let attached_carbonyl = self.adj[i].iter().any(|&(nb, ord)| {
                ord == 1 && self.atoms[nb].element == "C" && has_carbonyl_o(self, nb)
            });

            total += match a.element.as_str() {
                "C" => carbon_clogp_contrib(self, i, stats, &hetero_nbs),
                "H" => hydrogen_clogp_contrib(self, i),
                "O" => oxygen_clogp_contrib(self, i, a.charge, stats, attached_carbonyl),
                "N" => nitrogen_clogp_contrib(self, i, a.charge, stats),
                other => halogen_or_chalcogen_clogp(other),
            };
        }
        (total * 100.0).round() / 100.0
    }
}
