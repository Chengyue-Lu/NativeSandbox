//! The dry crest defines the construction line. The row beneath it seals the banks.
use crate::{
    BlockEdit, BlockPosition as Pos, BlockState, DenseSection, HorizontalFacing, World,
    content::{
        DAM_OUTLET, DAM_OUTLET_WEST, FluidKind, Item, ROUGH_MASONRY, WOODEN_DAM_GATE,
        WOODEN_DAM_GATE_WEST, is_solid,
    },
    guide::{Entry, Method, Part, Role},
};
type Terrain = World<DenseSection>;
pub const fn is_gate(s: BlockState) -> bool {
    matches!(s, WOODEN_DAM_GATE..=WOODEN_DAM_GATE_WEST)
}
pub const fn is_outlet(s: BlockState) -> bool {
    matches!(s, DAM_OUTLET..=DAM_OUTLET_WEST)
}
fn crest(s: BlockState) -> bool {
    s == ROUGH_MASONRY || is_gate(s) || is_outlet(s)
}
fn wet(w: &Terrain, p: Pos) -> bool {
    w.fluid_at(p).is_some_and(|f| f.kind() == FluidKind::Water)
}
fn bank(s: BlockState) -> bool {
    is_solid(s) && !crest(s) && !super::irrigation::is_network_cell(s)
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DamReading {
    pub width: u32,
    pub along_x: bool,
    pub faces: [u32; 2],
    pub side: usize,
    pub wetted: u32,
    pub depth: u32,
    pub supply: u32,
    pub pressure: u32,
    pub delivered: u32,
    pub issue: Option<&'static str>,
}
#[derive(Debug, Default)]
pub(super) struct Survey {
    pub reading: DamReading,
    pub ports: Vec<(Pos, [i32; 3])>,
}
struct Line {
    cells: Vec<Pos>,
    normal: [i32; 3],
    axis: [i32; 3],
}
fn line(w: &Terrain, at: Pos, axis: [i32; 3]) -> Line {
    let mut cells = Vec::new();
    for d in [-1, 1] {
        let mut p = at;
        while let Some(next) = p.checked_offset(axis.map(|v| v * d)) {
            if !w.block(next).is_some_and(crest) {
                break;
            }
            cells.push(next);
            p = next;
        }
        if d < 0 {
            cells.reverse();
            cells.push(at);
        }
    }
    Line {
        cells,
        axis,
        normal: [axis[2], 0, -axis[0]],
    }
}
fn alignment(w: &Terrain, at: Pos) -> Line {
    let x = line(w, at, [1, 0, 0]);
    let z = line(w, at, [0, 0, 1]);
    if x.cells.len() >= z.cells.len() { x } else { z }
}
pub(crate) fn fill(w: &Terrain, at: Pos, stock: u16) -> Result<Vec<BlockEdit>, &'static str> {
    if !w.block(at).is_some_and(crest) {
        return Err("对准坝顶填石");
    }
    let mut top = alignment(w, at);
    if !top.cells.iter().any(|p| w.block(*p).is_some_and(is_gate)) {
        return Err("先在坝顶装好坝芯");
    }
    top.cells
        .sort_by_key(|p| p.0[0].abs_diff(at.0[0]) + p.0[2].abs_diff(at.0[2]));
    let mut edits = Vec::new();
    let mut stop = "下方无可填的水格";
    for mut p in top.cells {
        while let Some(next) = p.checked_offset([0, -1, 0]) {
            p = next;
            let Some(s) = w.block(p) else {
                stop = "施工列未加载";
                break;
            };
            if s == ROUGH_MASONRY {
                continue;
            }
            if !wet(w, p) || w.terrain_block(p) != Some(crate::AIR) {
                if !bank(s) {
                    stop = "施工列有空洞或障碍";
                }
                break;
            }
            let edit = BlockEdit {
                position: p,
                state: ROUGH_MASONRY,
            };
            if !w.accepts_terrain_edit(edit) {
                stop = "施工列受阻";
                break;
            }
            edits.push(edit);
            if edits.len() == usize::from(stock) {
                return Ok(edits);
            }
        }
    }
    if edits.is_empty() {
        Err(stop)
    } else {
        Ok(edits)
    }
}
pub(super) fn survey(w: &Terrain, gate: Pos) -> Survey {
    let mut out = Survey::default();
    if let Err(reason) = out.scan(w, gate) {
        out.reading.issue = Some(reason);
    }
    out
}
impl Survey {
    fn scan(&mut self, w: &Terrain, gate: Pos) -> Result<(), &'static str> {
        let top = alignment(w, gate);
        let r = &mut self.reading;
        r.width = top.cells.len() as u32;
        r.along_x = top.axis[0] != 0;
        // An unfinished wall still has a complete, inspectable crest.
        for &p in &top.cells {
            if let Some(s) = w.block(p).filter(|&s| is_outlet(s)) {
                self.ports
                    .push((p, HorizontalFacing::ALL[(s - DAM_OUTLET) as usize].front()));
            }
        }
        let mut depths = [Vec::<u32>::new(), Vec::new()];
        let mut surface = [false; 2];
        let mut span = None;
        for &p in &top.cells {
            let s = w.block(p).ok_or("坝顶未加载")?;
            if is_gate(s) && p != gate {
                return Err("坝芯重复");
            }
            if p.checked_offset([0, 1, 0])
                .and_then(|q| w.block(q))
                .is_some_and(crest)
            {
                return Err("坝顶不齐");
            }
            for d in [-1, 1] {
                if p.checked_offset(top.normal.map(|a| a * d))
                    .is_some_and(|q| wet(w, q))
                {
                    return Err("坝顶浸水");
                }
            }
            let mut q = p.checked_offset([0, -1, 0]).ok_or("坝底越界")?;
            let first = q;
            let mut count = [0, 0];
            let mut n = 0;
            loop {
                let b = w.block(q).ok_or("坝底未加载")?;
                if b != ROUGH_MASONRY {
                    if !bank(b) {
                        return Err(if n == 0 {
                            "水面层未封"
                        } else {
                            "坝底缺口"
                        });
                    }
                    break;
                }
                n += 1;
                for (i, d) in [-1, 1].into_iter().enumerate() {
                    let side = q
                        .checked_offset(top.normal.map(|a| a * d))
                        .ok_or("坝面越界")?;
                    if wet(w, side) {
                        r.faces[i] += 1;
                        surface[i] |= n == 1;
                        if count[i] + 1 == n {
                            count[i] += 1;
                        }
                    }
                }
                q = q.checked_offset([0, -1, 0]).ok_or("坝底越界")?;
            }
            if n > 0 {
                span = Some((span.map_or(first, |(l, _)| l), first));
            }
            for i in 0..2 {
                depths[i].push(count[i]);
            }
        }
        let (l, h) = span.ok_or("缺少坝身")?;
        for (p, d, issue) in [(l, -1, "水面层左岸未封"), (h, 1, "水面层右岸未封")] {
            if !p
                .checked_offset(top.axis.map(|a| a * d))
                .and_then(|q| w.block(q))
                .is_some_and(bank)
            {
                return Err(issue);
            }
        }
        let deep = depths.map(|cols| {
            cols.windows(3)
                .map(|s| *s.iter().min().unwrap())
                .max()
                .unwrap_or(0)
        });
        r.side = usize::from((r.faces[1], deep[1]) > (r.faces[0], deep[0]));
        r.wetted = r.faces[r.side];
        r.depth = deep[r.side];
        if !surface[r.side] {
            return Err("水面须紧贴坝顶下层");
        }
        if r.wetted < 9 {
            return Err("迎水面积不足");
        }
        if r.depth < 2 {
            return Err("连续水深不足");
        }
        if self.ports.is_empty() {
            return Err("缺少坝顶出水口");
        }
        r.supply = r.wetted.saturating_mul(2);
        r.pressure = 2 + 2 * r.depth;
        Ok(())
    }
}
pub(super) fn guide_entries(entries: &mut Vec<Entry>) {
    use Item::*;
    for (title, items, note) in [
        (
            "沿河床筑坝",
            &[WoodenDamGate, DamOutlet, RoughMasonry, WoodenWaterPipe][..],
            "水面层接两岸，封底。坝顶高一格，两端可临空。只装一芯，出水口朝管道。单侧接水至少 9 格，连续三列深 2 格。每格供 2 份/秒，每层水深加 2P，基础 2P。",
        ),
        (
            "批量筑坝",
            &[MasonryBundle, WoodenDamGate, RoughMasonry][..],
            "用粗砌石捆点已装坝芯的顶排，逐列向下填水格。每捆 32 块，显示余量，只扣实放量。余石可拆回。",
        ),
        (
            "双路合流",
            &[WoodenWaterMerger, WoodenWaterPipe, WideWoodenWaterPipe][..],
            "左右进，正面出。双路合流取较低水压，关一路恢复另一路水压。出口接宽管最多 24 份/秒。",
        ),
        (
            "管路水压",
            &[
                WoodenWaterTank,
                WoodenWaterValve,
                WoodenWaterJunction,
                WoodenWaterwheel,
            ][..],
            "水箱出水 2P。上升一格减 1P，下降一格加 1P。管路前 16 格免费，此后每段 16 格减 1P。木管最高 12P，过轮减 2P，尾水可继续用。",
        ),
    ] {
        let mut e = Entry::from_rule(
            Method::Processing,
            title,
            "farmstead/dam.rs",
            items
                .iter()
                .map(|&i| Part::one(Role::Station, i, 0))
                .collect(),
        );
        e.note = note;
        entries.push(e);
    }
}
