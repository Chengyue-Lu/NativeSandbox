//! Live, read-only water ledger. Opening it never pauses a hydraulic pulse.
use super::*;
use engine_core::{BlockPosition, content, farmstead::dam};
const W: f32 = 312.;
const H: f32 = 220.;
const ROWS: usize = 4;
const SEA: [f32; 4] = [0.38, 0.87, 0.84, 1.];
const FAINT: [f32; 4] = [0.70, 0.78, 0.84, 1.];
const AMBER: [f32; 4] = [1., 0.78, 0.41, 1.];
pub fn accepts(b: BlockState) -> bool {
    b == content::WOODEN_WATER_TANK || dam::is_gate(b)
}
fn layout((w, h): (u32, u32)) -> (f32, f32, f32) {
    let (w, h) = (w as f32, h as f32);
    let s = overlay_scale(w)
        .min((w - 12.) / W)
        .min((h - 12.) / H)
        .max(0.1);
    ((w - W * s) * 0.5, (h - H * s) * 0.5, s)
}
pub fn close_at(size: (u32, u32), p: PhysicalPosition<f64>) -> bool {
    let (x, y, s) = layout(size);
    (W - 25. ..W - 4.).contains(&((p.x as f32 - x) / s))
        && (4. ..24.).contains(&((p.y as f32 - y) / s))
}
#[derive(Clone, Copy)]
pub struct Panel {
    at: BlockPosition,
    first: usize,
}
impl Panel {
    pub fn new(at: BlockPosition) -> Self {
        Self { at, first: 0 }
    }
    pub fn valid(self, g: &Game) -> bool {
        g.survival().is_some_and(|m| m.is_alive()) && g.world().block(self.at).is_some_and(accepts)
    }
    pub fn scroll(&mut self, g: &Game, v: f32) {
        let n = g.survival().map_or(0, |m| m.dam_outlets(self.at).len());
        self.first = self
            .first
            .saturating_add_signed(if v < 0. { 1 } else { -1 })
            .min(n.saturating_sub(ROWS));
    }
    pub fn draw(
        self,
        size: (u32, u32),
        g: &Game,
        cursor: Option<PhysicalPosition<f64>>,
    ) -> Vec<HudVertex> {
        let Some(m) = g.survival() else {
            return vec![];
        };
        let (x, y, s) = layout(size);
        let mut c = Canvas {
            size: [size.0 as f32, size.1 as f32],
            scale: s,
            vertices: Vec::new(),
        };
        let at = self.at;
        let b = g.world().block(at).unwrap_or(0);
        let tank = b == content::WOODEN_WATER_TANK;
        let px = |u: f32| x + u * s;
        let py = |v: f32| y + v * s;
        c.guide_panel(
            [x, y, W * s, H * s],
            guide_theme::PANEL,
            chrome::PANEL_GRAIN,
        );
        c.rect(px(4.), py(4.), (W - 8.) * s, 22. * s, [0.1, 0.25, 0.32, 1.]);
        c.block_icon([px(9.), py(6.), 18. * s], b);
        c.text(
            px(33.),
            py(9.),
            if tank { "木蓄水箱" } else { "木闸石坝" },
            TEXT,
        );
        let [a, h, z] = at.0;
        c.text(px(146.), py(9.), &format!("X {a}   Y {h}   Z {z}"), FAINT);
        c.text(
            px(W - 18.),
            py(9.),
            "×",
            if cursor.is_some_and(|p| close_at(size, p)) {
                AMBER
            } else {
                TEXT
            },
        );
        let metric = |c: &mut Canvas, i: f32, name: &str, n: String| {
            let left = px(11. + i * 98.);
            c.rect(left, py(34.), 94. * s, 37. * s, [0.077, 0.13, 0.18, 1.]);
            c.text(left + 7. * s, py(38.), name, FAINT);
            c.text(left + 7. * s, py(54.), &n, SEA);
        };
        let bar = |c: &mut Canvas, v: u32, total: u32| {
            c.rect(px(11.), py(78.), 290. * s, 5. * s, [0.075, 0.11, 0.15, 1.]);
            let width = 290. * s * (v as f32 / total.max(1) as f32).min(1.);
            if width > 0. {
                c.rect(px(11.), py(78.), width, 5. * s, ACTIVE);
            }
        };
        if let Some((amount, max, live)) = m.irrigation_tank(at) {
            let out = m.pipe_flow(at).map_or(0, |f| f.received);
            metric(&mut c, 0., "存水", format!("{amount} / {max}"));
            metric(&mut c, 1., "本秒补入", format!("{} 份", m.tank_fill(at)));
            metric(&mut c, 2., "本秒送出", format!("{out} 份"));
            bar(&mut c, amount.into(), max.into());
            c.text(
                px(13.),
                py(93.),
                if live {
                    "木渠来水正常"
                } else if amount == 0 {
                    "空箱 · 无来水"
                } else {
                    "来水中断 · 使用存水"
                },
                if live { SEA } else { AMBER },
            );
            c.text(px(186.), py(93.), "额定出口压力  2P", ACTIVE);
            let rows = [
                ([1, 0, 0], "东"),
                ([-1, 0, 0], "西"),
                ([0, 1, 0], "上"),
                ([0, -1, 0], "下"),
                ([0, 0, 1], "南"),
                ([0, 0, -1], "北"),
            ];
            for (i, (d, name)) in rows.into_iter().enumerate() {
                let left = px(11. + (i % 2) as f32 * 147.);
                let row = py(116. + (i / 2) as f32 * 28.);
                c.rect(left, row, 143. * s, 24. * s, [0.12, 0.18, 0.23, 1.]);
                c.text(left + 7. * s, row + 6. * s, name, FAINT);
                let info = at
                    .checked_offset(d)
                    .and_then(|q| m.pipe_flow(q))
                    .filter(|f| f.length == 1)
                    .map(|f| format!("{} 份/秒   {}P", f.received, f.pressure))
                    .unwrap_or_else(|| "—".into());
                c.text(left + 32. * s, row + 6. * s, &info, TEXT);
            }
        } else if let Some(r) = m.dam_reading(at) {
            let ports = m.dam_outlets(at);
            metric(
                &mut c,
                0.,
                "实供 / 上限",
                format!("{} / {}", r.delivered, r.supply),
            );
            metric(
                &mut c,
                1.,
                "可用余量",
                format!("{} 份/秒", r.supply.saturating_sub(r.delivered)),
            );
            metric(&mut c, 2., "出口压力", format!("{}P", r.pressure));
            bar(&mut c, r.delivered, r.supply);
            let names = if r.along_x {
                ["南", "北"]
            } else {
                ["西", "东"]
            };
            let summary = if r.wetted == 0 {
                format!("坝顶宽 {} 格    等待有效迎水面", r.width)
            } else {
                format!(
                    "{}面 {}    {}面 {}    采用{}面    连续水深 {} 格",
                    names[0], r.faces[0], names[1], r.faces[1], names[r.side], r.depth
                )
            };
            c.text(px(12.), py(90.), &summary, FAINT);
            c.text(
                px(12.),
                py(108.),
                r.issue.unwrap_or("坝体已封闭"),
                if r.issue.is_some() { AMBER } else { SEA },
            );
            c.text(
                px(191.),
                py(108.),
                &format!("出水口  {} 个", ports.len()),
                TEXT,
            );
            let first = self.first.min(ports.len().saturating_sub(ROWS));
            for (i, &p) in ports.iter().skip(first).take(ROWS).enumerate() {
                let row = py(125. + i as f32 * 18.);
                c.rect(px(11.), row, 290. * s, 16. * s, [0.085, 0.135, 0.19, 1.]);
                let face = g
                    .world()
                    .block(p)
                    .map(|b| ["北", "东", "南", "西"][(b - content::DAM_OUTLET) as usize])
                    .unwrap_or("—");
                c.text(
                    px(17.),
                    row + 2. * s,
                    &format!(
                        "#{}    X {}   Z {}   朝{face}",
                        first + i + 1,
                        p.0[0],
                        p.0[2]
                    ),
                    TEXT,
                );
                let rate = m.pipe_flow(p).map_or(0, |f| f.received);
                c.text(
                    px(191.),
                    row + 2. * s,
                    &format!("{rate} 份/秒"),
                    if rate > 0 { SEA } else { FAINT },
                );
            }
            if ports.len() > ROWS {
                c.text(px(12.), py(201.), "滚轮查看更多出水口", FAINT);
            }
        } else {
            c.text(px(15.), py(90.), "正在检查水路", FAINT);
        }
        c.text(px(247.), py(201.), "Esc 关闭", FAINT);
        c.vertices
    }
}
