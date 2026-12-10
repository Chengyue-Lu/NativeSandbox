use crate::{
    AIR, BlockState, CropKind, Game, RayHit,
    content::{self, HOPPER, Stack},
    crop_stage_for_block,
};

pub enum InspectionKind {
    Block,
    Crop {
        kind: CropKind,
        stage: u8,
        wild: bool,
    },
    Bed,
    Kiln,
    Camp(&'static str),
    CharcoalPit,
}

pub enum InspectionDetail {
    Text(String),
    Ratio {
        label: &'static str,
        current: u32,
        maximum: u32,
    },
    Progress {
        label: Option<&'static str>,
        fraction: f32,
    },
    Duration {
        label: &'static str,
        seconds: u16,
    },
    Temperature(f32),
    Items {
        slots: Vec<Option<Stack>>,
        furnace_roles: bool,
    },
}

pub struct BlockInspection {
    pub state: BlockState,
    pub kind: InspectionKind,
    pub details: Vec<InspectionDetail>,
}

impl BlockInspection {
    pub(crate) fn temperature(&mut self, celsius: f32) {
        self.details.push(InspectionDetail::Temperature(celsius));
    }

    pub(crate) fn text(&mut self, text: impl Into<String>) {
        self.details.push(InspectionDetail::Text(text.into()));
    }

    pub(crate) fn progress(&mut self, label: Option<&'static str>, fraction: Option<f32>) {
        if let Some(fraction) = fraction {
            self.details
                .push(InspectionDetail::Progress { label, fraction });
        }
    }

    pub(crate) fn items(
        &mut self,
        stacks: impl IntoIterator<Item = Option<Stack>>,
        furnace_roles: bool,
    ) {
        let slots = stacks
            .into_iter()
            .filter(|stack| furnace_roles || stack.is_some())
            .collect::<Vec<_>>();
        if !slots.is_empty() {
            self.details.push(InspectionDetail::Items {
                slots,
                furnace_roles,
            });
        }
    }
}

pub fn inspect_block(game: &Game, hit: RayHit, expanded: bool) -> Option<BlockInspection> {
    let at = hit.block;
    let state = game.world().block(at)?;
    if state == AIR {
        return None;
    }
    let mode = game.survival();
    let crop = crop_stage_for_block(state);
    let is_kiln = content::kiln_core(state).is_some();
    let kiln = mode
        .filter(|_| is_kiln)
        .and_then(|mode| mode.kiln_at(at, game.world()));
    let camp = mode.and_then(|mode| mode.campfire(at));
    let kind = if is_kiln {
        InspectionKind::Kiln
    } else if let Some(camp) = &camp {
        InspectionKind::Camp(camp.title)
    } else if let Some((kind, stage)) = crop {
        InspectionKind::Crop {
            kind,
            stage: mode.and_then(|mode| mode.crop_stage(at)).unwrap_or(stage),
            wild: crate::is_wild_crop(state),
        }
    } else if content::straw_bed(state).is_some() {
        InspectionKind::Bed
    } else if content::is_charcoal_pit(state) {
        InspectionKind::CharcoalPit
    } else {
        InspectionKind::Block
    };
    let mut view = BlockInspection {
        state,
        kind,
        details: Vec::new(),
    };
    if matches!(view.kind, InspectionKind::Kiln)
        && let Some(mode) = mode
    {
        match mode.kiln_formation(at, game.world()) {
            crate::kiln::KilnFormation::Incomplete(current) => {
                view.details.push(InspectionDetail::Ratio {
                    label: "Structure incomplete",
                    current,
                    maximum: (crate::kiln::SHELL_BLOCKS + 1) as u32,
                })
            }
            crate::kiln::KilnFormation::Blocked => view.text("Kiln mouth blocked"),
            crate::kiln::KilnFormation::Formed => {
                view.text("Structure complete");
                if let Some(kiln) = &kiln {
                    view.text(kiln.status);
                }
            }
        }
    }
    if !expanded {
        return Some(view);
    }

    match view.kind {
        InspectionKind::Crop { wild: true, .. } => view.text("Seed source"),
        InspectionKind::Crop { stage, .. } => {
            let growth = mode
                .and_then(|mode| mode.crop_growth_at(at))
                .unwrap_or(f32::from(stage) / 7.0);
            if growth >= 1.0 {
                view.text("Mature");
                view.progress(None, Some(1.0));
            } else {
                view.progress(Some("Growth"), Some(growth));
            }
        }
        InspectionKind::Bed => view.text("Right-click to rest"),
        _ => {}
    }
    if let Some(level) = content::farmland_moisture(state) {
        view.details.push(InspectionDetail::Ratio {
            label: "Moisture",
            current: u32::from(level),
            maximum: 7,
        });
    }
    if let Some(kiln) = kiln {
        kiln.describe(&mut view);
    }
    if let Some(camp) = camp {
        camp.describe(&mut view);
    }
    if let Some(mode) = mode {
        if let Some(pit) = mode.charcoal_pit(at, game.world()) {
            pit.describe(&mut view);
        }
        if let Some(gate) = crate::fence::Gate::at(state) {
            view.text(if gate.open {
                "Right-click to close"
            } else {
                "Right-click to open"
            });
        }
        if content::is_cutting_board(state) {
            if let Some(raw) = content::cutting_board_input(state) {
                view.text("Hold right-click with a stone knife");
                view.items([Some(Stack::new(raw, 1))], false);
            } else {
                view.text("Place whole fish or bone-in mutton");
            }
        }
        if let Some(direction) = content::waymarker_direction(state) {
            view.text(direction);
        }
        if state == content::STONE_MORTAR {
            if let Some(job) = mode.workbench(at) {
                view.text(if job.output.is_some() {
                    "Flour ready"
                } else {
                    "Grinding"
                });
                view.progress(
                    None,
                    (job.remaining != 0)
                        .then(|| f32::from(job.elapsed) / f32::from(job.duration())),
                );
                view.items([job.output], false);
            } else {
                view.text("Right-click to grind wheat");
            }
        }
        if let Some(water) = mode.jar_water(at) {
            if water.is_empty() {
                view.text("Empty jar");
            }
            view.items([water.stack()], false);
        }
        view.progress(Some("Drying"), mode.drying_ware_progress(at));
        if let Some(furnace) = mode.furnace(at) {
            let smelting = mode.smelting_rules();
            view.text(furnace.condition(smelting));
            view.progress(None, furnace.progress_fraction(smelting));
            view.items(furnace.slots(), true);
        } else if let Some(bin) = mode.output_bin(at) {
            if bin.slots().iter().all(Option::is_none) {
                view.text("Empty");
            }
            view.items(bin.slots().iter().copied(), false);
        } else if state == HOPPER
            && let Ok(index) = mode
                .hoppers()
                .binary_search_by_key(&at, |hopper| hopper.position)
        {
            let slots = mode.hoppers()[index].slots();
            if slots.iter().all(Option::is_none) {
                view.text("Empty");
            }
            view.items(slots.iter().copied(), false);
        }
    }
    if !view
        .details
        .iter()
        .any(|field| matches!(field, InspectionDetail::Temperature(_)))
        && let Some(temperature) = game.tagged_temperature_at(at)
    {
        view.temperature(f32::from(temperature));
    }
    Some(view)
}
