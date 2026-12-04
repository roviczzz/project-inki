/// Fixed 10-variant label taxonomy matching Inki's original labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LabelId {
    Ui,
    Bug,
    Feature,
    Documentation,
    Refactor,
    Performance,
    Design,
    Security,
    Accessibility,
    Testing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelMeta {
    pub id: LabelId,
    pub wire_key: &'static str,
    pub name: &'static str,
    pub rgb: [u8; 3],
}

impl LabelId {
    pub const ALL: [Self; 10] = [
        Self::Ui,
        Self::Bug,
        Self::Feature,
        Self::Documentation,
        Self::Refactor,
        Self::Performance,
        Self::Design,
        Self::Security,
        Self::Accessibility,
        Self::Testing,
    ];

    pub const fn meta(self) -> LabelMeta {
        match self {
            Self::Ui => LabelMeta {
                id: self,
                wire_key: "ui",
                name: "UI Enhancement",
                rgb: [0xa2, 0xee, 0xef],
            },
            Self::Bug => LabelMeta {
                id: self,
                wire_key: "bug",
                name: "Bug",
                rgb: [0xd7, 0x3a, 0x4a],
            },
            Self::Feature => LabelMeta {
                id: self,
                wire_key: "feature",
                name: "Feature",
                rgb: [0x0e, 0x8a, 0x16],
            },
            Self::Documentation => LabelMeta {
                id: self,
                wire_key: "documentation",
                name: "Documentation",
                rgb: [0x53, 0x4c, 0xb3],
            },
            Self::Refactor => LabelMeta {
                id: self,
                wire_key: "refactor",
                name: "Refactor",
                rgb: [0xfc, 0xca, 0x42],
            },
            Self::Performance => LabelMeta {
                id: self,
                wire_key: "performance",
                name: "Performance",
                rgb: [0xfb, 0xca, 0x04],
            },
            Self::Design => LabelMeta {
                id: self,
                wire_key: "design",
                name: "Design",
                rgb: [0xd8, 0x76, 0xe3],
            },
            Self::Security => LabelMeta {
                id: self,
                wire_key: "security",
                name: "Security",
                rgb: [0x6a, 0x73, 0x7d],
            },
            Self::Accessibility => LabelMeta {
                id: self,
                wire_key: "accessibility",
                name: "Accessibility",
                rgb: [0x00, 0x52, 0xcc],
            },
            Self::Testing => LabelMeta {
                id: self,
                wire_key: "testing",
                name: "Testing",
                rgb: [0x00, 0x86, 0x72],
            },
        }
    }

    pub fn from_wire(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|l| l.meta().wire_key == raw)
    }
}
