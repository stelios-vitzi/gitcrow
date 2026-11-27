//! Topology lanes for the history graph. Rows are laid out top-down in `--topo-order`.
//! Each lane carries a stable colour from the moment it opens, and whether it belongs to
//! the selected commit's lineage (selected commit plus every loaded ancestor), so the
//! renderer can fade everything else, as in the mockup.
use super::theme::LANE_COLORS;
use crate::model::Commit;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub from: u16,
    pub to: u16,
    /// Starts at the commit node (mid-row) rather than the top of the row.
    pub from_node: bool,
    pub color: u16,
    pub lit: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub lane: u16,
    pub color: u16,
    /// A child above continues into this node: (lit, colour).
    pub incoming: Option<(bool, u16)>,
    pub edges: Vec<Edge>,
    pub lit: bool,
}

#[derive(Clone)]
struct Lane<'a> {
    oid: &'a str,
    color: u16,
    lit: bool,
}

pub struct Graph {
    pub rows: Vec<Row>,
    pub lanes: usize,
}

pub fn layout(commits: &[Commit], selected: Option<usize>) -> Graph {
    let lineage = lineage(commits, selected);
    let mut lanes: Vec<Lane> = Vec::new();
    let mut palette = Palette::default();
    let mut max_lanes = 1;
    let mut rows = Vec::with_capacity(commits.len());
    for (i, commit) in commits.iter().enumerate() {
        let lit = lineage.as_ref().is_none_or(|l| l[i]);
        let (lane, incoming) = match lanes.iter().position(|l| l.oid == commit.oid) {
            Some(p) => (p, Some((lanes[p].lit || lineage.is_none(), lanes[p].color))),
            None => {
                let color = palette.take(&lanes);
                lanes.push(Lane {
                    oid: &commit.oid,
                    color,
                    lit: false,
                });
                (lanes.len() - 1, None)
            }
        };
        let color = lanes[lane].color;
        let before = lanes.clone();
        let mut next = lanes;
        next.remove(lane);
        for (k, parent) in commit.parents.iter().enumerate() {
            if let Some(existing) = next.iter_mut().find(|l| l.oid == parent) {
                existing.lit |= lit;
            } else {
                let lane_color = if k == 0 { color } else { palette.take(&next) };
                let at = (lane + k).min(next.len());
                next.insert(
                    at,
                    Lane {
                        oid: parent,
                        color: lane_color,
                        lit,
                    },
                );
            }
        }
        let mut edges = Vec::new();
        for (from, entry) in before.iter().enumerate() {
            if entry.oid == commit.oid {
                for parent in &commit.parents {
                    if let Some(to) = next.iter().position(|l| l.oid == parent) {
                        edges.push(Edge {
                            from: from as u16,
                            to: to as u16,
                            from_node: true,
                            color: next[to].color,
                            lit: lit || lineage.is_none(),
                        });
                    }
                }
            } else if let Some(to) = next.iter().position(|l| l.oid == entry.oid) {
                edges.push(Edge {
                    from: from as u16,
                    to: to as u16,
                    from_node: false,
                    color: entry.color,
                    lit: entry.lit || lineage.is_none(),
                });
            }
        }
        max_lanes = max_lanes.max(before.len()).max(next.len());
        lanes = next;
        rows.push(Row {
            lane: lane as u16,
            color,
            incoming,
            edges,
            lit: lit || lineage.is_none(),
        });
    }
    Graph { rows, lanes: max_lanes }
}

/// Hands out branch colours: never one an open lane is already using (while any are
/// free), and otherwise the one unused for longest, so colours spread evenly.
#[derive(Default)]
struct Palette {
    last_used: [usize; LANE_COLORS],
    clock: usize,
}

impl Palette {
    fn take(&mut self, open: &[Lane]) -> u16 {
        let busy = |c: usize| open.iter().any(|l| l.color as usize == c);
        let pick = (0..LANE_COLORS)
            .filter(|&c| !busy(c))
            .min_by_key(|&c| self.last_used[c])
            .unwrap_or_else(|| (0..LANE_COLORS).min_by_key(|&c| self.last_used[c]).unwrap_or(0));
        self.clock += 1;
        self.last_used[pick] = self.clock;
        pick as u16
    }
}

/// Selected commit and all of its loaded ancestors.
fn lineage(commits: &[Commit], selected: Option<usize>) -> Option<Vec<bool>> {
    let selected = selected.filter(|&s| s < commits.len())?;
    let index: HashMap<&str, usize> = commits.iter().enumerate().map(|(i, c)| (c.oid.as_str(), i)).collect();
    let mut seen = vec![false; commits.len()];
    let mut stack = vec![selected];
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        stack.extend(commits[i].parents.iter().filter_map(|p| index.get(p.as_str()).copied()));
    }
    Some(seen)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn commit(oid: &str, parents: &[&str]) -> Commit {
        Commit {
            oid: oid.into(),
            parents: parents.iter().map(|p| (*p).into()).collect(),
            subject: String::new(),
            author: String::new(),
            email: String::new(),
            date: String::new(),
            refs: String::new(),
        }
    }
    #[test]
    fn merge_opens_and_closes_a_side_lane() {
        // m merges b into a; both descend from r.
        let commits = [
            commit("m", &["a", "b"]),
            commit("b", &["r"]),
            commit("a", &["r"]),
            commit("r", &[]),
        ];
        let g = layout(&commits, None);
        assert_eq!(g.lanes, 2);
        assert_eq!(g.rows[0].edges.len(), 2);
        assert_eq!(g.rows[1].lane, 1);
        assert_ne!(g.rows[1].color, g.rows[0].color);
        assert_eq!(g.rows[3].lane, 0);
        assert!(g.rows[3].incoming.is_some());
    }
    #[test]
    fn open_lanes_never_share_a_colour() {
        // Octopus merge: four lanes open at once, plus a later unrelated tip.
        let commits = [
            commit("m", &["a", "b", "c", "d"]),
            commit("a", &["r"]),
            commit("b", &["r"]),
            commit("c", &["r"]),
            commit("d", &["r"]),
            commit("r", &[]),
        ];
        let g = layout(&commits, None);
        let mut colours: Vec<u16> = g.rows[1..5].iter().map(|r| r.color).collect();
        colours.sort_unstable();
        colours.dedup();
        assert_eq!(colours.len(), 4);
    }
    #[test]
    fn lineage_fades_unrelated_branches() {
        let commits = [
            commit("m", &["a", "b"]),
            commit("b", &["r"]),
            commit("a", &["r"]),
            commit("r", &[]),
        ];
        let g = layout(&commits, Some(2));
        assert!(!g.rows[0].lit && !g.rows[1].lit);
        assert!(g.rows[2].lit && g.rows[3].lit);
        // The a→r rail is lit; the b→r rail passing row "a" is not.
        let through = g.rows[2].edges.iter().find(|e| !e.from_node).unwrap();
        assert!(!through.lit);
    }
}
