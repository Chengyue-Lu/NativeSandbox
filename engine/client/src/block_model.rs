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

impl BlockModel {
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
