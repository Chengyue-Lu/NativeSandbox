use super::*;
#[derive(Default)]
pub(super) struct Claims {
    pub soils: BTreeSet<BlockPosition>,
    pub roots: BTreeSet<BlockPosition>,
    pub terminals: BTreeSet<BlockPosition>,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Trace {
    pub p: u32,
    pub missing: u32,
    pub len: u32,
    pub capacity: u32,
}
impl Trace {
    fn extend(mut self, dy: i32, limit: u32, pipe: bool, required: u32) -> Self {
        if self.missing > 0 {
            return self;
        }
        let loss = pipe && self.len != 0 && self.len % 16 == 0;
        self.len += u32::from(pipe);
        let p = i64::from(self.p) - i64::from(dy) - i64::from(loss);
        self.p = p.clamp(0, 12) as u32;
        self.missing = (i64::from(required) - p).max(0) as u32;
        self.capacity = if self.missing == 0 {
            self.capacity.min(limit)
        } else {
            0
        };
        self
    }
}
type Feed = (usize, usize);
pub(super) struct Job {
    pub tree: Arc<PipeNetwork>,
    pub nodes: Vec<Node>,
    pub source: Source,
    pub trace: Vec<Trace>,
    pub grounds: BTreeMap<usize, (Vec<BlockPosition>, Vec<BlockPosition>)>,
    pub roots: BTreeMap<usize, Vec<BlockPosition>>,
    feeds: Vec<Feed>,
}
impl Job {
    fn new(
        tree: Arc<PipeNetwork>,
        source: Source,
        len: u32,
        feeds: Vec<Feed>,
        world: &World<DenseSection>,
    ) -> Self {
        let mut trace = vec![Trace {
            p: source.pressure.min(12),
            len,
            capacity: source.limit,
            missing: 0,
        }];
        for (node, port) in tree.nodes.iter().zip(&tree.ports).skip(1) {
            let parent = node.parent.unwrap();
            let prev = tree.ports[parent].cells[0];
            let at = port.cells[0];
            let mut incoming = trace[parent];
            if tree.ports[parent].wheel.is_some() {
                incoming.p = incoming.p.saturating_sub(2);
            }
            let pipe = port.wheel.is_none()
                && port.outlet.is_none()
                && !world.block(at).is_some_and(dam::is_outlet);
            let required = if pipe || world.block(at).is_some_and(dam::is_outlet) {
                0
            } else if port.wheel.is_some()
                || port.outlet.is_some_and(|o| o.kind == OutletKind::Sprinkler)
            {
                2
            } else {
                1
            };
            trace.push(incoming.extend(at.0[1] - prev.0[1], node.limit, pipe, required));
        }
        Self {
            nodes: tree.nodes.clone(),
            tree,
            source,
            trace,
            grounds: BTreeMap::new(),
            roots: BTreeMap::new(),
            feeds,
        }
    }
    fn solve(&self, available: u32) -> super::super::hydraulics::FlowPlan {
        allocate(
            &self.nodes,
            available,
            self.trace.iter().map(|t| t.capacity > 0).collect(),
        )
    }
}
impl Irrigation {
    // Each merger terminates its two input trees. Unresolved cyclic inputs never
    // become sources. A dam's outlets remain children of ONE budget node.
    pub(super) fn route_water(
        &mut self,
        world: &World<DenseSection>,
        sources: Vec<(Source, Arc<PipeNetwork>)>,
        troughs: &mut Troughs,
        mixes: &mut Mixing,
        delivered: &mut Delivery,
    ) {
        let mut jobs: Vec<Job> = sources
            .into_iter()
            .map(|(s, t)| Job::new(t, s, 0, vec![], world))
            .collect();
        let mut pending = BTreeMap::new();
        let mut inputs: BTreeMap<BlockPosition, Vec<(BlockPosition, usize)>> = BTreeMap::new();
        let mut known = BTreeMap::new();
        let mut queue = VecDeque::new();
        for (id, j) in jobs.iter().enumerate() {
            known.insert(j.source.at, id);
            queue.push_back((j.source.at, j.tree.clone()));
        }
        while let Some((src, tree)) = queue.pop_front() {
            for (i, port) in tree.ports.iter().enumerate().skip(1) {
                let at = port.cells[0];
                let Some(face) = world.block(at).and_then(merger) else {
                    continue;
                };
                let list = inputs.entry(at).or_default();
                if list.is_empty() {
                    let out = self.circuit(world, at, [(at, face.front())]);
                    pending.insert(at, out.clone());
                    queue.push_back((at, out));
                }
                list.push((src, i));
            }
        }
        while let Some(at) = pending
            .keys()
            .copied()
            .find(|k| inputs[k].iter().all(|(s, _)| known.contains_key(s)))
        {
            let tree = pending.remove(&at).unwrap();
            let feeds: Vec<_> = inputs[&at]
                .iter()
                .map(|&(s, i)| (known[&s], i))
                .filter(|&(j, i)| jobs[j].trace[i].capacity > 0)
                .collect();
            let mut source = Source {
                at,
                pressure: 12,
                continuous: false,
                limit: 0,
            };
            let mut len = 0;
            for &(j, i) in &feeds {
                let t = jobs[j].trace[i];
                source.pressure = source.pressure.min(t.p);
                len = len.max(t.len);
                source.continuous |= jobs[j].source.continuous;
                source.limit = (source.limit + t.capacity).min(WIDE_LIMIT);
            }
            if feeds.is_empty() {
                source.pressure = 0;
            }
            known.insert(at, jobs.len());
            jobs.push(Job::new(tree, source, len, feeds, world));
        }
        let mut claims = Claims::default();
        for job in &mut jobs {
            self.prepare(world, job, troughs, mixes, delivered, &mut claims);
        }
        // Reserve exactly the downstream request, split by live inlet capacities.
        for k in (0..jobs.len()).rev() {
            if jobs[k].feeds.is_empty() {
                continue;
            }
            let need = jobs[k].solve(jobs[k].source.limit).supplied[0];
            let total: u32 = jobs[k]
                .feeds
                .iter()
                .map(|&(j, i)| jobs[j].trace[i].capacity)
                .sum();
            let (before, after) = jobs.split_at_mut(k);
            let (mut prefix, mut prior) = (0, 0);
            for &(j, i) in &after[0].feeds {
                prefix += before[j].trace[i].capacity;
                let cumulative = prefix * need / total;
                before[j].nodes[i].demand = cumulative - prior;
                prior = cumulative;
            }
        }
        // Reconcile against real deliveries. A dry or constricted upstream run
        // cannot contribute its theoretical capacity or withdraw another tank's water.
        let mut flows: Vec<Vec<u32>> = Vec::new();
        for mut job in jobs {
            let available = if job.feeds.is_empty() {
                job.source.limit
            } else {
                job.feeds
                    .iter()
                    .map(|&(j, i)| flows[j][i])
                    .sum::<u32>()
                    .min(WIDE_LIMIT)
            };
            let plan = job.solve(available);
            flows.push(plan.supplied.clone());
            self.deliver(world, &mut job, plan, troughs, mixes, delivered);
        }
    }
}
