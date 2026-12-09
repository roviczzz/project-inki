use uuid::Uuid;

/// Non-empty identifier for a `Label`, preserving legacy wire keys (e.g. `"ui"`, `"bug"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LabelId(String);

impl LabelId {
    pub fn new_v4() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        (!trimmed.is_empty()).then(|| Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// User-editable tag definition owned by `Notebook`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub id: LabelId,
    pub name: String,
    pub rgb: [u8; 3],
}

/// Curated swatch palette for creating or editing tags.
pub const LABEL_COLOR_SWATCHES: [[u8; 3]; 10] = [
    [0xa2, 0xee, 0xef],
    [0xd7, 0x3a, 0x4a],
    [0x0e, 0x8a, 0x16],
    [0x53, 0x4c, 0xb3],
    [0xfc, 0xca, 0x42],
    [0xfb, 0xca, 0x04],
    [0xd8, 0x76, 0xe3],
    [0x6a, 0x73, 0x7d],
    [0x00, 0x52, 0xcc],
    [0x00, 0x86, 0x72],
];

/// Default 10-tag taxonomy matching Inki's original labels for first-time/legacy migration.
pub fn default_labels() -> Vec<Label> {
    [
        ("ui", "UI Enhancement", [0xa2, 0xee, 0xef]),
        ("bug", "Bug", [0xd7, 0x3a, 0x4a]),
        ("feature", "Feature", [0x0e, 0x8a, 0x16]),
        ("documentation", "Documentation", [0x53, 0x4c, 0xb3]),
        ("refactor", "Refactor", [0xfc, 0xca, 0x42]),
        ("performance", "Performance", [0xfb, 0xca, 0x04]),
        ("design", "Design", [0xd8, 0x76, 0xe3]),
        ("security", "Security", [0x6a, 0x73, 0x7d]),
        ("accessibility", "Accessibility", [0x00, 0x52, 0xcc]),
        ("testing", "Testing", [0x00, 0x86, 0x72]),
    ]
    .into_iter()
    .map(|(id, name, rgb)| Label {
        id: LabelId(id.to_string()),
        name: name.to_string(),
        rgb,
    })
    .collect()
}
