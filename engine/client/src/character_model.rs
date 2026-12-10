#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct CharacterFace {
    pub joint: usize,
    pub points: [[f32; 3]; 4],
    pub normal: [f32; 3],
    pub uv: [[f32; 2]; 4],
    pub tile: u32,
}

#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct CharacterModel {
    pub id: String,
    pub name: String,
    pub pivots: [[f32; 3]; 6],
    pub faces: Vec<CharacterFace>,
}
