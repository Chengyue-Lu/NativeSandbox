//! Pixel frame pieces for the book, wooden fittings, enamel work area and pantry.
//! Draw in the existing layout's logical units so the pointer code and art agree.
use super::book::{caption, icon, site_name};
use super::*;
use kitchen::{Definition, Worksite};
type Color = [f32; 4];
const EDGE: Color = [0.032, 0.018, 0.014, 1.];
const OAK: Color = [0.295, 0.143, 0.062, 1.];
const DARK: Color = [0.123, 0.058, 0.032, 1.];
const BEAD: Color = [0.615, 0.369, 0.159, 1.];
const BRASS: Color = [0.87, 0.55, 0.174, 1.];
const GOLD: Color = [1., 0.82, 0.409, 1.];
const CREAM: Color = [0.97, 0.887, 0.682, 1.];
const JADE: Color = [0.039, 0.139, 0.124, 1.];
const DEEP: Color = [0.018, 0.072, 0.067, 1.];
const FOAM: Color = [0.719, 0.882, 0.77, 1.];
const CORK: Color = [0.688, 0.525, 0.31, 1.];
const PALE: Color = [0.632, 0.76, 0.689, 1.];
const IRON: Color = [0.25, 0.284, 0.284, 1.];

struct Surface<'a>(&'a Layout, &'a mut Canvas);

impl Surface<'_> {
    fn block(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        let [x, y, w, h] = self.0.rect(x, y, w, h);
        let (x0, y0, x1, y1) = (x.round(), y.round(), (x + w).round(), (y + h).round());
        self.1.rect(x0, y0, x1 - x0, y1 - y0, col);
    }
    fn stud(&mut self, x: f32, y: f32) {
        self.block(x - 1., y - 1., 7., 7., DARK);
        self.block(x, y, 5., 5., BRASS);
        self.block(x, y, 3., 2., GOLD);
        self.block(x + 2., y + 3., 3., 2., BEAD);
    }
    fn frame(&mut self, [x, y, w, h]: Rect, col: Color, metal: bool) {
        self.block(x + 4., y, w - 8., h, EDGE);
        self.block(x, y + 4., w, h - 8., EDGE);
        self.block(x + 2., y + 2., w - 4., h - 4., EDGE);
        self.block(
            x + 3.,
            y + 3.,
            w - 6.,
            h - 6.,
            if metal { IRON } else { DARK },
        );
        self.block(
            x + 4.,
            y + 4.,
            w - 8.,
            h - 11.,
            if metal { SLOT_FILL } else { OAK },
        );
        self.block(
            x + 5.,
            y + 4.,
            w - 10.,
            2.,
            if metal { SLOT_LIGHT } else { BEAD },
        );
        self.block(
            x + 5.,
            y + 6.,
            2.,
            h - 15.,
            if metal { BUTTON } else { BEAD },
        );
        self.block(x + 8., y + 9., w - 16., h - 18., EDGE);
        self.block(x + 10., y + 11., w - 20., h - 22., col);
        for dx in [4., w - 9.] {
            for dy in [5., h - 11.] {
                self.stud(x + dx, y + dy);
            }
        }
        if !metal {
            for i in 0..((w - 36.) / 53.) as usize {
                let u = x + 18. + i as f32 * 53.;
                self.block(u, y + 7., if i % 2 == 0 { 16. } else { 30. }, 1., DARK);
                self.block(u + 7., y + h - 7., 21., 1., BEAD);
            }
        }
    }
    fn handle(&mut self, x: f32, y: f32) {
        self.block(x, y, 26., 6., EDGE);
        self.block(x + 1., y, 24., 4., BRASS);
        self.block(x + 2., y, 22., 1., GOLD);
        self.block(x + 4., y + 2., 18., 3., DARK);
    }
    fn corner(&mut self, x: f32, y: f32) {
        self.block(x, y, 14., 2., BRASS);
        self.block(x, y, 2., 14., BRASS);
        self.block(x + 4., y + 4., 3., 3., BRASS);
    }
    fn plank(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.block(x, y, w, h, DARK);
        for i in 0..4 {
            let v = y + (h / 4.) * i as f32;
            self.block(
                x + 1.,
                v + 1.,
                w - 2.,
                h / 4. - 1.,
                if i % 2 == 0 {
                    [0.489, 0.269, 0.115, 1.]
                } else {
                    [0.414, 0.211, 0.079, 1.]
                },
            );
            self.block(x + 1., v + 1., w - 2., 2., BEAD);
            for j in 0..3 {
                let offset = ((13 * i + 17 * j) % 21) as f32;
                self.block(
                    x + 4. + j as f32 * (w / 3.) + offset,
                    v + 5. + (i % 2) as f32 * 2.,
                    w / 8.,
                    1.,
                    OAK,
                );
            }
        }
    }
}

pub(super) fn casework(l: &Layout, c: &mut Canvas, has_cabinet: bool, notice: Option<&str>) {
    let mut s = Surface(l, c);
    // A shallow rail connects the selected recipe to the physical devices.
    s.frame([284., 11., 603., 59.], JADE, false);
    s.corner(299., 26.);
    s.frame([284., 70., 603., 73.], DARK, false);
    s.frame([284., 145., 375., 253.], PALE, false);
    s.block(295., 157., 353., 23., JADE);
    s.block(295., 180., 353., 2., DEEP);
    s.frame([284., 414., 375., 196.], [0.593, 0.63, 0.615, 1.], true);
    s.block(300., 551., 344., 1., IRON);
    s.block(300., 552., 344., 1., SLOT_LIGHT);
    // The rack, drawer and crockery can be read separately even without a cabinet.
    s.frame([665., 142., 222., 107.], CORK, false);
    s.frame(
        [665., 249., 222., if has_cabinet { 282. } else { 119. }],
        PAPER,
        false,
    );
    let vy = if has_cabinet { 532. } else { 370. };
    s.frame([665., vy, 222., 79.], PAPER, false);
    s.handle(764., 252.);
    if has_cabinet {
        s.block(680., 344., 190., 2., BEAD);
        s.handle(764., 343.);
    }
    if let Some(t) = notice.filter(|s| !s.is_empty()) {
        s.block(297., 615., 575., 25., EDGE);
        s.block(300., 618., 569., 19., DEEP);
        caption(c, l.rect(309., 617., 554., 21.), t, CREAM, 1., false);
    }
}

pub(super) fn challenge_shelf(l: &Layout, c: &mut Canvas, start: f32, width: f32) {
    let mut s = Surface(l, c);
    s.frame([start - 14., 375., width + 28., 47.], JADE, false);
    s.block(start - 3., 381., width + 6., 35., DEEP);
}
pub(super) fn surface(l: &Layout, c: &mut Canvas, site: Option<kitchen::Fixture>, tick: u64) {
    use kitchen::Fixture::*;
    match site {
        Some(Board) => board(
            l,
            c,
            BoardView {
                needed: None,
                lane: 0,
                piece: None,
                available: None,
                style: None,
                expected: None,
                ready: false,
                blocked: false,
                rhythm: None,
            },
        ),
        Some(Stew | Grill | Oven) => {
            let target = if site == Some(Grill) {
                Worksite::Pan
            } else if site == Some(Oven) {
                Worksite::Oven
            } else {
                Worksite::Stew
            };
            hearth(
                l,
                c,
                target,
                &HeatView {
                    lane: 0,
                    active: vec![],
                    available: vec![],
                    required: vec![],
                    waiting_for_load: false,
                    blocked: false,
                    heat: None,
                },
                tick,
            );
        }
        _ => {
            let mut s = Surface(l, c);
            s.plank(308., 193., 170., 137.);
            if site == Some(Rolling) {
                s.block(323., 204., 140., 8., DARK);
                s.block(338., 199., 110., 18., EDGE);
                s.block(340., 201., 106., 14., BEAD);
                s.block(340., 202., 106., 3., BRASS);
            } else {
                s.block(317., 200., 152., 121., DARK);
                s.block(320., 203., 146., 115., JADE);
                s.block(322., 205., 142., 3., FOAM);
                if site == Some(Bowl) {
                    s.plate(324., 222., 138., 71.);
                }
            }
        }
    }
}
pub(super) fn header(l: &Layout, c: &mut Canvas, def: Definition, count: u8, mode: Option<Mode>) {
    icon(c, l.rect(310., 23., 34., 34.), def.product);
    let title = name(def.product);
    caption(c, l.rect(353., 24., 190., 33.), title, CREAM, 1.40, false);
    let t = match mode {
        Some(Mode::Challenge) => "完美挑战".to_owned(),
        Some(Mode::Replica) => "自动制作".to_owned(),
        _ => format!("{count} 份"),
    };
    caption(c, l.rect(540., 25., 205., 31.), &t, FOAM, 1.05, false);
}

pub(super) fn title(l: &Layout, c: &mut Canvas, t: &str) {
    caption(c, l.rect(311., 157., 175., 23.), t, CREAM, 1., false)
}

pub(super) fn banner(l: &Layout, c: &mut Canvas) {
    let mut s = Surface(l, c);
    s.frame([32., 78., 230., 476.], PAPER, false);
    s.block(52., 88., 30., 26., [0.38, 0.097, 0.047, 1.]);
    s.block(52., 114., 10., 4., [0.38, 0.097, 0.047, 1.]);
    s.block(72., 114., 10., 4., [0.38, 0.097, 0.047, 1.]);
    s.stud(230., 99.);
}

pub(super) fn tab(l: &Layout, c: &mut Canvas, r: Rect, on: bool) {
    let [x, y, w, h] = r;
    l.bevel(
        c,
        r,
        if on { JADE } else { [0.725, 0.621, 0.444, 1.] },
        false,
    );
    if l.over(r) {
        c.slot_hover_front(r);
    }
    if on {
        c.rect(x + 1., y + h - 4. * l.s, w - 2., 3. * l.s, BRASS)
    }
}

pub(super) fn input(l: &Layout) -> Rect {
    l.rect(442., 211., 58., 58.)
}

fn big_icon(c: &mut Canvas, r: Rect, item: Item) {
    let saved = c.scale;
    c.scale = (r[2].min(r[3]) / 32.).max(c.scale);
    icon(c, r, item);
    c.scale = saved;
}
fn fill_mark(l: &Layout, c: &mut Canvas, x: f32, y: f32, ok: bool) {
    let mut s = Surface(l, c);
    s.block(x, y, 15., 15., EDGE);
    s.block(x + 1., y + 1., 13., 13., if ok { JADE } else { DARK });
    s.block(x + 4., y + 7., 7., 2., GOLD);
    if ok {
        s.block(x + 7., y + 4., 2., 8., GOLD)
    }
}
fn center_text(l: &Layout, c: &mut Canvas, y: f32, value: &str, colour: Color, factor: f32) {
    let old = c.scale;
    c.scale *= factor;
    let [x, y, w, _] = l.rect(308., y, 326., 22.);
    let t = c.fit_catalog_text(value, w);
    c.text(x + (w - c.text_width(&t)) * 0.5, y + 3., &t, colour);
    c.scale = old;
}
/// A physical cutting board. Only the inset in the middle accepts a stack.
pub(super) fn board(l: &Layout, c: &mut Canvas, view: BoardView) {
    let mut s = Surface(l, c);
    s.block(316., 198., 177., 106., DEEP);
    s.block(319., 194., 171., 108., DARK);
    s.plank(321., 196., 167., 101.);
    // Flush metal grip and a dark shadow under the cleaver.
    s.block(323., 229., 10., 37., DARK);
    s.block(325., 232., 6., 31., PALE);
    s.block(436., 213., 32., 52., OAK);
    s.block(452., 264., 13., 25., OAK);
    s.block(433., 208., 32., 53., DEEP);
    s.block(436., 211., 26., 47., SLOT_FILL);
    s.block(436., 211., 4., 47., WHITE);
    s.block(441., 211., 4., 47., SLOT_LIGHT);
    s.block(445., 211., 17., 5., IRON);
    s.block(454., 214., 4., 4., DEEP);
    s.block(450., 258., 14., 28., EDGE);
    s.block(452., 261., 10., 23., DARK);
    s.stud(454., 263.);
    s.stud(454., 276.);
    let r = cut_slot(l);
    l.bevel(c, r, if view.ready { JADE } else { DARK }, true);
    if l.over(r) {
        c.slot_hover_front(r);
    }
    if let Some(piece) = view.piece.or(view.available) {
        big_icon(c, l.rect(356., 220., 52., 52.), piece.item);
        if view.ready || view.piece.is_none() {
            fill_mark(l, c, 398., 262., view.piece.is_none());
        }
    }
}
pub(super) fn practice_board(l: &Layout, c: &mut Canvas, style: CutStyle) {
    board(
        l,
        c,
        BoardView {
            needed: None,
            lane: 0,
            piece: Some(Stack::new(Item::Carrot, 1)),
            available: None,
            style: Some(style),
            expected: Some(style),
            ready: false,
            blocked: false,
            rhythm: None,
        },
    );
}
pub(super) fn cutting_line(
    l: &Layout,
    c: &mut Canvas,
    r: kitchen::CutRhythm,
    now: u64,
    controls: Bindings,
    progress: u8,
) {
    let total = CutStyle::DURATION_MS as f32;
    let elapsed = now.saturating_sub(r.start_ms) as f32;
    let beats = r.style.beats();
    let x = |time: f32| 321. + time.min(total) * 304. / total;
    let mut s = Surface(l, c);
    s.block(317., 325., 312., 39., DEEP);
    s.block(321., 329., 304., 31., JADE);
    for (i, ms) in beats.iter().enumerate() {
        let left = if i == 0 {
            0.
        } else {
            (ms + beats[i - 1]) as f32 * 0.5
        };
        let right = beats.get(i + 1).map_or(total, |n| (ms + n) as f32 * 0.5);
        let t = *ms as f32;
        let a = x(left.max(t - 1000.));
        let b = x(right.min(t + 1000.));
        s.block(a, 331., b - a - 1., 27., [0.105, 0.297, 0.444, 1.]);
        let done = i < r.hits as usize;
        let color = if done && r.gold_mask & (1 << i) == 0 {
            SLOT_LIGHT
        } else {
            BRASS
        };
        s.block(x(t - 500.), 334., x(t + 500.) - x(t - 500.), 21., color);
        s.block(x(t) - 1., 331., 2., 27., DARK);
        if done {
            for (j, h) in [0., 2., 4., 2., 0., -2., -4.].into_iter().enumerate() {
                s.block(x(t) - 7. + j as f32 * 2., 342. + h, 3., 4., DEEP);
            }
        }
    }
    s.block(x(elapsed) - 3., 322., 6., 46., EDGE);
    s.block(x(elapsed) - 1., 322., 2., 46., WHITE);
    s.block(x(elapsed) - 5., 319., 10., 5., WHITE);
    let label = if r.assisted {
        "熟练切配".to_string()
    } else {
        format!("{} ／ {} 拍", r.hits, beats.len())
    };
    caption(
        c,
        l.rect(515., 195., 116., 28.),
        r.style.label(),
        INK,
        1.27,
        false,
    );
    caption(c, l.rect(515., 224., 116., 23.), &label, DEEP, 1., false);
    caption(
        c,
        l.rect(480., 157., 151., 23.),
        &format!("切配  {progress}/3"),
        CREAM,
        1.,
        true,
    );
    if r.next_ms().is_some() {
        l.button(
            c,
            l.cut_hit(),
            &format!("落刀  {}", controls.caption(Control::ChefCut)),
            true,
        );
    } else {
        caption(
            c,
            l.cut_hit(),
            &format!("剩余 {:.1} 秒", (total - elapsed).max(0.) / 1000.),
            INK,
            1.,
            false,
        );
    }
    center_text(
        l,
        c,
        304.,
        if r.assisted {
            "熟练切配中"
        } else {
            "蓝色命中    金色完美"
        },
        DEEP,
        0.92,
    );
}
fn flame(s: &mut Surface, x: f32, y: f32, h: f32) {
    let fire = [0.85, 0.118, 0.022, 1.];
    s.block(x - 6., y - 7., 13., 7., fire);
    s.block(x - 3., y - h, 8., h, fire);
    s.block(x - 6., y - h + 4., 5., (h - 5.).max(1.), BRASS);
    s.block(x - 3., y - h * 0.6, 7., h * 0.6, BRASS);
    s.block(x - 2., y - 6., 4., 6., GOLD);
}
/// Each silhouette follows the device handling the current lane. Fuel and
/// steam appear only after the kitchen clock reports an active heat setting.
pub(super) fn hearth(l: &Layout, c: &mut Canvas, site: Worksite, heat: &HeatView, tick: u64) {
    let mut s = Surface(l, c);
    let lit = heat.heat.is_some();
    let oven = site == Worksite::Oven;
    let pan = site == Worksite::Pan;
    let steam = site == Worksite::Steam;
    let metal = [0.065, 0.082, 0.098, 1.];
    let brick = [0.39, 0.107, 0.045, 1.];
    s.block(312., 189., 190., 115., DEEP);
    s.block(315., 192., 184., 109., JADE);
    s.block(315., 290., 184., 11., DARK);
    s.block(319., 292., 176., 2., OAK);
    s.block(337., 263., 140., 36., EDGE);
    for i in 0..3 {
        for x in [340., 447.] {
            let y = 266. + i as f32 * 10.;
            s.block(x, y, 27., 8., brick);
            s.block(x, y, 27., 2., BEAD);
            s.block(x + if i == 1 { 7. } else { 17. }, y, 2., 8., DARK);
        }
    }
    if lit {
        let base = match heat.heat {
            Some(Beat::HeatLow) => 9.,
            Some(Beat::HeatHigh) => 19.,
            _ => 14.,
        };
        s.block(368., 291., 78., 4., brick);
        for i in 0..5 {
            let flicker = ((tick / 4 + 3 * i) % 5) as f32 * 2.;
            flame(&mut s, 376. + i as f32 * 15., 293., base + flicker);
        }
    }
    s.block(327., 261., 160., 7., metal);
    s.block(330., 263., 154., 2., IRON);
    if oven {
        s.block(329., 197., 156., 66., EDGE);
        s.block(333., 200., 148., 60., brick);
        for i in 0..5 {
            s.block(335. + 29. * i as f32, 202., 26., 5., BEAD);
        }
        s.block(340., 210., 134., 47., EDGE);
        s.block(343., 213., 128., 39., if lit { OAK } else { DARK });
    } else {
        let rim = if pan { 246. } else { 213. };
        if steam {
            s.plank(345., rim, 124., 260. - rim);
        } else {
            s.block(345., rim, 124., 259. - rim, EDGE);
            s.block(349., rim, 116., 255. - rim, metal);
            s.block(355., rim, 6., 255. - rim, IRON);
            s.block(364., rim, 3., 255. - rim, SLOT_FILL);
        }
        s.block(338., rim, 138., 6., EDGE);
        s.block(340., rim, 134., 3., if steam { BRASS } else { SLOT_FILL });
        for x in [326., 469.] {
            s.block(x, rim + 4., 20., 7., EDGE);
            s.block(x + 2., rim + 4., 15., 3., BEAD);
        }
        if lit {
            for i in 0..3 {
                let x = 376. + i as f32 * 29.;
                let y = 207. - ((tick / 4 + i * 2) % 4) as f32 * 2.;
                s.block(x, y, 4., 6., SLOT_LIGHT);
                s.block(x + 3., y - 4., 4., 5., FOAM);
            }
        }
    }
    let mut items: Vec<(Item, u16)> = Vec::new();
    for stack in &heat.active {
        if let Some(entry) = items.iter_mut().find(|(item, _)| *item == stack.item) {
            entry.1 += stack.count;
        } else {
            items.push((stack.item, stack.count));
        }
    }
    if items.is_empty() {
        return;
    }
    let n = items.len().min(8);
    let w = if n <= 3 {
        32.
    } else if n == 4 {
        26.
    } else {
        18.
    };
    let cols = if n > 4 { 4 } else { n };
    let first = 407. - cols as f32 * (w + 2.) * 0.5;
    let top = if pan {
        244. - w
    } else if n > 4 {
        214.
    } else {
        236. - w * 0.5
    };
    for (i, v) in items.iter().take(n).enumerate() {
        let x = first + (i % cols) as f32 * (w + 2.);
        let y = top + (i / cols) as f32 * (w + 1.);
        s.block(x, y, w, w, if lit { CORK } else { SLOT_FILL });
        icon(s.1, l.rect(x + 1., y + 1., w - 2., w - 2.), v.0);
        if v.1 > 1 {
            s.block(x + w - 12., y + w - 12., 12., 12., DEEP);
            caption(
                s.1,
                l.rect(x + w - 12., y + w - 12., 10., 12.),
                &v.1.to_string(),
                WHITE,
                0.90,
                true,
            );
        }
    }
}
pub(super) fn tray(l: &Layout, c: &mut Canvas, items: &[Stack]) {
    let n = items.len().min(8);
    for (i, v) in items.iter().take(n).enumerate() {
        let w = if n > 4 { 24. } else { 29. };
        let x = 574. - (n.min(4) as f32 * (w + 2.)) * 0.5 + (i % 4) as f32 * (w + 2.);
        let y = 193. + (i / 4) as f32 * (w + 1.);
        l.stack(c, l.rect(x, y, w, w), Some(*v), false);
    }
}
pub(super) fn empty_rack(l: &Layout, c: &mut Canvas) {
    let mut s = Surface(l, c);
    s.block(682., 181., 187., 50., DARK);
    s.block(684., 183., 183., 46., JADE);
    s.block(684., 183., 37., 46., PAPER);
    s.block(688., 225., 28., 2., BEAD);
    icon(c, l.rect(688., 189., 30., 30.), Item::KitchenSpiceRack);
    caption(
        c,
        l.rect(736., 191., 123., 28.),
        "未接调料架",
        CREAM,
        1.,
        false,
    );
}

pub(super) fn handoff(l: &Layout, c: &mut Canvas, site: Worksite, title: &str) {
    let mut s = Surface(l, c);
    s.plank(326., 204., 292., 70.);
    l.bevel(c, input(l), CORK, false);
    big_icon(c, l.rect(445., 214., 52., 52.), site.item());
    center_text(l, c, 288., site_name(site), INK, 1.16);
    center_text(l, c, 316., title, DEEP, 1.);
}

pub(super) fn prep(l: &Layout, c: &mut Canvas, item: Item) {
    let mut s = Surface(l, c);
    s.frame([200., 65., 640., 540.], PALE, false);
    s.frame([844., 150., 181., 410.], IRON, true);
    s.block(855., 162., 159., 36., JADE);
    caption(
        c,
        l.rect(857., 163., 155., 33.),
        "背包 · 点选投料",
        WHITE,
        1.,
        true,
    );
    caption(
        c,
        l.rect(857., 523., 155., 25.),
        "Shift 放入多份",
        INK,
        0.98,
        true,
    );
    let mut s = Surface(l, c);
    s.block(211., 77., 618., 42., JADE);
    s.block(211., 490., 618., 51., PAPER);
    s.block(211., 541., 618., 49., DARK);
    icon(c, l.rect(221., 80., 33., 33.), item);
}
pub(super) fn lessons(l: &Layout, c: &mut Canvas) {
    let mut s = Surface(l, c);
    s.plank(314., 191., 316., 178.);
    use kitchen::Fixture;
    for (i, f) in [
        Fixture::Board,
        Fixture::Grill,
        Fixture::Stew,
        Fixture::Rolling,
    ]
    .into_iter()
    .enumerate()
    {
        icon(c, l.rect(325., 196. + i as f32 * 45., 32., 32.), f.item());
    }
}
/// Keep unoccupied space on the rail clear of fake device tabs.
pub(super) fn rail(l: &Layout, c: &mut Canvas, n: usize) {
    if n > 8 {
        return;
    }
    let mut s = Surface(l, c);
    let start = 306. + 58. * n as f32;
    s.block(start, 91., 861. - start, 6., EDGE);
    s.block(start + 1., 91., 859. - start, 2., BEAD);
    for x in [start + 1., 851.] {
        s.stud(x, 91.);
    }
    // Dried herbs tied to the end of the rail, outside the interactive tabs.
    for i in 0..3 {
        let x = 794. + i as f32 * 21.;
        s.block(x, 92., 3., 18., BRASS);
        s.block(x - 3., 103., 9., 4., OAK);
        for j in 0..3 {
            let u = x - 6. + j as f32 * 6.;
            let v = 107. + ((i + j) % 2) as f32 * 4.;
            let color = if i == 1 {
                [0.66, 0.098, 0.026, 1.]
            } else {
                [0.14, 0.30, 0.09, 1.]
            };
            s.block(u, v, 5., 14., color);
            s.block(
                u + 1.,
                v + 2.,
                2.,
                6.,
                if i == 1 {
                    BRASS
                } else {
                    [0.411, 0.59, 0.18, 1.]
                },
            );
            s.block(u + 2., v + 14., 3., 3., color);
        }
    }
}
pub(super) fn mise(l: &Layout, c: &mut Canvas, room: &kitchen::Room) {
    let mut s = Surface(l, c);
    let count = room.reserved_items().count().min(4);
    let start = 629. - count as f32 * 30.;
    s.block(start - 3., 190., count as f32 * 30. + 4., 33., DARK);
    for (i, v) in room.reserved_items().take(count).enumerate() {
        let x = start + i as f32 * 30.;
        s.block(x, 193., 28., 27., CORK);
        icon(s.1, l.rect(x + 1., 194., 26., 25.), v.item);
    }
}
impl Surface<'_> {
    fn plate(&mut self, x: f32, y: f32, w: f32, h: f32) {
        for (d, c) in [
            (0., DEEP),
            (3., SLOT_FILL),
            (5., WHITE),
            (11., CORK),
            (13., CREAM),
        ] {
            self.block(x + 12. + d, y + d, w - 24. - 2. * d, h - 2. * d, c);
            self.block(
                x + 6. + d,
                y + 5. + d,
                w - 12. - 2. * d,
                h - 10. - 2. * d,
                c,
            );
            self.block(x + d, y + 11. + d, w - 2. * d, h - 22. - 2. * d, c);
        }
    }
}
pub(super) fn platter(l: &Layout, c: &mut Canvas) {
    let mut s = Surface(l, c);
    s.plank(321., 230., 306., 87.);
    s.plate(331., 237., 286., 73.);
    for i in 0..3 {
        let x = 382. + i as f32 * 92.;
        let r = l.rect(x - 37., 262., 74., 24.);
        s.block(x - 37., 263., 74., 23., if l.over(r) { JADE } else { CORK });
        s.block(
            x - 35.,
            265.,
            70.,
            19.,
            if l.over(r) { FOAM } else { PAPER },
        );
        s.block(x - 21., 268., 42., 12., BRASS);
        s.block(x - 18., 270., 36., 8., GOLD);
    }
}
pub(super) fn served(l: &Layout, c: &mut Canvas, item: Item) {
    let mut s = Surface(l, c);
    s.plank(322., 201., 299., 111.);
    s.plate(371., 210., 201., 90.);
    big_icon(c, l.rect(433., 218., 76., 76.), item);
    let r = l.rect(426., 210., 92., 90.);
    if l.over(r) {
        c.slot_hover_front(r);
    }
}

pub(super) fn part(
    l: &Layout,
    c: &mut Canvas,
    r: Rect,
    part: kitchen::PreparationView,
    discard: bool,
    on_site: bool,
) {
    l.bevel(c, r, if discard { DARK } else { JADE }, true);
    let [x, y, w, h] = r;
    icon(c, [x + 2. * l.s, y, w * 0.77, h * 0.78], part.item);
    let tag = match part.state {
        kitchen::PreparationState::Cut(CutStyle::Slice) => "片",
        kitchen::PreparationState::Cut(CutStyle::Shred) => "丝",
        kitchen::PreparationState::Cut(CutStyle::Dice) => "丁",
        kitchen::PreparationState::Sheet => "皮",
        kitchen::PreparationState::ChickenShreds => "丝",
        kitchen::PreparationState::MeatFilling => "馅",
        kitchen::PreparationState::SushiVinegar => "醋",
        kitchen::PreparationState::PlainEgg => "净",
        kitchen::PreparationState::BeatenEgg => "调",
        _ => "备",
    };
    caption(
        c,
        [x, y + h - 15. * l.s, w - 2. * l.s, 14. * l.s],
        tag,
        GOLD,
        0.92,
        true,
    );
    if l.over(r) || discard {
        let heading = if let kitchen::PreparationState::Cut(c) = part.state {
            format!("{} · {}", name(part.item), c.label())
        } else {
            part.state.label().into()
        };
        let hint = if !part.local {
            "请接回原厨房"
        } else if on_site {
            "从厨台投料格点选取回"
        } else if discard {
            "再次 Shift 点击清理"
        } else {
            "点击投料，Shift 点击清理"
        };
        let mut s = Surface(l, c);
        s.block(297., 615., 575., 25., EDGE);
        s.block(300., 618., 569., 19., DEEP);
        caption(
            c,
            l.rect(309., 617., 554., 21.),
            &format!(
                "{heading}   鲜度 {}%    {hint}",
                100u8.saturating_sub(part.spoilage)
            ),
            CREAM,
            1.,
            false,
        );
    }
}

pub(super) fn ingredients(l: &Layout, c: &mut Canvas, items: &[Stack]) {
    let n = items.len().min(8);
    for (i, v) in items.iter().take(8).enumerate() {
        let x = 472. - (n as f32 * 29.) / 2. + i as f32 * 29.;
        icon(c, l.rect(x, 211., 26., 26.), v.item)
    }
}
pub(super) fn portion(l: &Layout, c: &mut Canvas, items: &[Stack], title: &str) {
    let mut s = Surface(l, c);
    s.plank(327., 198., 290., 78.);
    s.plate(353., 202., 237., 67.);
    ingredients(l, c, items);
    center_text(l, c, 284., title, INK, 1.23);
}
