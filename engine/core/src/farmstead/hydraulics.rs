/// A source's acyclic distribution network. Parents precede their children;
/// each fitting carries its own flow limit and pressure trace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Node {
    pub parent: Option<usize>,
    pub limit: u32,
    pub elevation: i64,
    /// A through-device passes its flow but lowers the height available below it.
    pub drop: i64,
    /// For a wheel this is its preferred through-flow, not a consumptive demand.
    pub demand: u32,
}

#[derive(Debug)]
pub(super) struct FlowPlan {
    pub supplied: Vec<u32>,
    pub requested: Vec<u32>,
    pub reachable: Vec<bool>,
}

pub(super) fn reachability(nodes: &[Node], height: i64) -> Vec<bool> {
    let mut reachable = Vec::with_capacity(nodes.len());
    let mut head = Vec::with_capacity(nodes.len());
    for node in nodes {
        let available = node
            .parent
            .map_or(height, |parent| head[parent] - nodes[parent].drop);
        let can_reach =
            node.parent.is_none_or(|parent| reachable[parent]) && available >= node.elevation;
        head.push(available);
        reachable.push(can_reach);
    }
    reachable
}

#[cfg(test)]
fn distribute(nodes: &[Node], available: u32, height: i64) -> FlowPlan {
    allocate(nodes, available, reachability(nodes, height))
}
pub(super) fn allocate(nodes: &[Node], available: u32, reachable: Vec<bool>) -> FlowPlan {
    let mut requested = vec![0u32; nodes.len()];
    let mut supplied = vec![0u32; nodes.len()];

    if nodes.is_empty() {
        return FlowPlan {
            supplied,
            requested,
            reachable,
        };
    }
    let mut downstream = vec![Vec::new(); nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            downstream[parent].push(index);
        } else {
            debug_assert_eq!(index, 0);
        }
    }
    for (index, node) in nodes.iter().enumerate().rev() {
        if reachable[index] {
            let demand = downstream[index]
                .iter()
                .map(|&child| requested[child])
                .fold(0u32, u32::saturating_add);
            requested[index] = demand.max(node.demand).min(node.limit);
        }
    }
    supplied[0] = requested[0].min(available);
    for index in 0..nodes.len() {
        let children = &downstream[index];
        let total: u64 = children
            .iter()
            .map(|&child| u64::from(requested[child]))
            .sum();
        if total == 0 || supplied[index] == 0 {
            continue;
        }
        let budget = total.min(u64::from(supplied[index]));
        let mut prefix = 0;
        let mut previous = 0;
        for &child in children {
            prefix += u64::from(requested[child]);
            let cumulative = (u128::from(budget) * u128::from(prefix) / u128::from(total)) as u64;
            supplied[child] = (cumulative - previous) as u32;
            previous = cumulative;
        }
    }
    FlowPlan {
        supplied,
        requested,
        reachable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn node(
        parent: Option<usize>,
        limit: u32,
        elevation: i64,
        drop: i64,
        demand: u32,
    ) -> Node {
        Node {
            parent,
            limit,
            elevation,
            drop,
            demand,
        }
    }

    #[test]
    fn shared_main_is_capped_before_the_source_divides_and_tail_water_loses_height_only() {
        // Thousandths of one unit, so the design's 2.4 / 3.6 shares are exact.
        let graph = [
            node(None, 25000, 0, 0, 0),
            node(Some(0), 8000, 0, 0, 0),
            node(Some(1), 4000, 6, 0, 4000),
            node(Some(1), 6000, 6, 0, 6000),
            node(Some(0), 8000, 2, 2, 6000),
            node(Some(4), 4000, 5, 0, 4000),
            node(Some(4), 4000, 4, 0, 4000),
            node(Some(4), 8000, 6, 0, 8000),
        ];
        let plan = distribute(&graph, 12000, 7);
        assert_eq!(
            plan.requested,
            [16000, 8000, 4000, 6000, 8000, 4000, 4000, 0]
        );
        assert_eq!(
            plan.supplied,
            [12000, 6000, 2400, 3600, 6000, 3000, 3000, 0]
        );
        assert!(plan.reachable[2]);
        assert!(!plan.reachable[7]);
    }

    #[test]
    fn turning_off_a_branch_releases_its_demand_and_an_open_wheel_passes_only_what_it_receives() {
        let graph = [
            node(None, 20, 0, 0, 0),
            node(Some(0), 8, 2, 2, 6),
            node(Some(1), 4, 2, 0, 4),
            node(Some(1), 4, 2, 0, 0),
            node(Some(0), 6, 2, 0, 6),
        ];
        let short = distribute(&graph, 5, 4);
        assert_eq!(short.requested, [12, 6, 4, 0, 6]);
        assert_eq!(short.supplied, [5, 2, 2, 0, 3]);
        let adequate = distribute(&graph, 20, 4);
        assert_eq!(adequate.supplied, [12, 6, 4, 0, 6]);
    }
}
