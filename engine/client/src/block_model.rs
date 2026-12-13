use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
pub(crate) struct BlockModel {
    pub elements: Vec<ModelElement>,
}

#[derive(serde::Deserialize)]
pub(crate) struct ModelElement {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub faces: BTreeMap<String, ModelFace>,
    pub rotation: Option<ModelRotation>,
}

#[derive(serde::Deserialize)]
pub(crate) struct ModelRotation {
    pub angle: f32,
    pub axis: char,
    pub origin: [f32; 3],
}

#[derive(serde::Deserialize)]
pub(crate) struct ModelFace {
    pub uv: [f32; 4],
    pub texture: String,
    #[serde(default)]
    pub rotation: u16,
}

/// Locate an axis-aligned face in the occupied cell on its solid side.
pub(crate) fn formed_face_cell(min: [f32; 3], max: [f32; 3], normal: [i32; 3]) -> Option<[i32; 3]> {
    const EPSILON: f32 = 0.0001;
    let mut cell = [0; 3];
    for axis in 0..3 {
        let (lo, hi) = (min[axis], max[axis]);
        if normal[axis] != 0 {
            cell[axis] = (lo - normal[axis] as f32 * EPSILON).floor() as i32;
        } else {
            let enter = (lo + EPSILON).floor() as i32;
            let exit = (hi - EPSILON).floor() as i32;
            if enter != exit || hi <= lo {
                return None;
            }
            cell[axis] = enter;
        }
    }
    Some(cell)
}

impl BlockModel {
    pub(crate) fn formed_cells(&self) -> Option<Vec<[i32; 3]>> {
        let mut cells = Vec::new();
        for element in &self.elements {
            if element.rotation.is_some() {
                return None;
            }
            for (direction, face) in &element.faces {
                let (axis, sign) = match direction.as_str() {
                    "east" => (0, 1),
                    "west" => (0, -1),
                    "up" => (1, 1),
                    "down" => (1, -1),
                    "south" => (2, 1),
                    "north" => (2, -1),
                    _ => return None,
                };
                if face.texture != "#main" || face.uv.iter().any(|u| !(0.0..=16.0).contains(u)) {
                    return None;
                }
                let mut lo = element.from.map(|p| p / 16.0);
                let mut hi = element.to.map(|p| p / 16.0);
                let surface = if sign == 1 { hi[axis] } else { lo[axis] };
                lo[axis] = surface;
                hi[axis] = surface;
                let mut normal = [0; 3];
                normal[axis] = sign;
                cells.push(formed_face_cell(lo, hi, normal)?);
            }
        }
        Some(cells)
    }

    pub(crate) fn is_drawable(&self) -> bool {
        !self.elements.is_empty()
            && self.elements.iter().all(|element| {
                element
                    .from
                    .iter()
                    .zip(element.to)
                    .all(|(&from, to)| from <= to)
                    && element.rotation.as_ref().is_none_or(|r| {
                        matches!(r.axis, 'x' | 'y' | 'z')
                            && r.angle.is_finite()
                            && r.origin.iter().all(|x| x.is_finite())
                    })
                    && !element.faces.is_empty()
                    && element.faces.iter().all(|(direction, face)| {
                        matches!(
                            direction.as_str(),
                            "up" | "down" | "east" | "west" | "north" | "south"
                        ) && face.rotation <= 270
                            && face.rotation.is_multiple_of(90)
                            && face.uv.iter().all(|x| x.is_finite())
                            && !face.texture.trim().is_empty()
                    })
            })
    }
}
