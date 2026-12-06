//! Appearance selection for boards and piece sets, with theme assets bundled
//! into the binary. Geometry and texture decoding live elsewhere; this module
//! only maps a style to its stable id, label, and embedded asset bytes.
use std::str::FromStr;
use thiserror::Error;

/// Visual theme for the board and for the piece set. Classic is the historic
/// default and ships no external assets.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum AppearanceStyle {
    #[default]
    Classic,
    Walnut,
    Porcelain,
}
impl AppearanceStyle {
    pub const ALL: [Self; 3] = [Self::Classic, Self::Walnut, Self::Porcelain];

    /// Stable identifier used for persistence and parsing.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Walnut => "walnut",
            Self::Porcelain => "porcelain",
        }
    }
    /// Human-facing label shown to the player.
    pub fn player_label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Walnut => "Walnut",
            Self::Porcelain => "Porcelain",
        }
    }
    /// Embedded piece meshes in `PieceKind` order (pawn, rook, knight,
    /// bishop, queen, king), or `None` when the style has no bundled assets.
    pub(crate) fn piece_meshes(self) -> Option<[&'static [u8]; 6]> {
        let assets = self.assets()?;
        Some([
            assets[0], assets[1], assets[2], assets[3], assets[4], assets[5],
        ])
    }
    /// Embedded board atlas texture, or `None` for asset-less styles.
    pub(crate) fn board_atlas(self) -> Option<&'static [u8]> {
        self.assets().map(|assets| assets[6])
    }
    /// Embedded board frame texture, or `None` for asset-less styles.
    pub(crate) fn frame(self) -> Option<&'static [u8]> {
        self.assets().map(|assets| assets[7])
    }
    /// Embedded light-square texture, or `None` for asset-less styles.
    pub(crate) fn light_texture(self) -> Option<&'static [u8]> {
        self.assets().map(|assets| assets[8])
    }
    /// Embedded dark-square texture, or `None` for asset-less styles.
    pub(crate) fn dark_texture(self) -> Option<&'static [u8]> {
        self.assets().map(|assets| assets[9])
    }
    fn assets(self) -> Option<&'static [&'static [u8]; 10]> {
        match self {
            Self::Classic => None,
            Self::Walnut => Some(&WALNUT_ASSETS),
            Self::Porcelain => Some(&PORCELAIN_ASSETS),
        }
    }
}
impl FromStr for AppearanceStyle {
    type Err = AppearanceStyleError;
    fn from_str(id: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|style| style.id() == id)
            .ok_or_else(|| AppearanceStyleError::UnknownId(id.to_owned()))
    }
}

/// Board and piece theme selection. Defaults to the historic Classic look for
/// both parts, which callers may override independently.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Appearance {
    pub board: AppearanceStyle,
    pub pieces: AppearanceStyle,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum AppearanceStyleError {
    #[error("unknown appearance style '{0}'")]
    UnknownId(String),
}

/// Embedded assets in slot order (six piece meshes, then board atlas, frame,
/// light-square, and dark-square textures). Classic carries no bundled art.
const WALNUT_ASSETS: [&[u8]; 10] = [
    include_bytes!("../assets/themes/walnut/pieces/pawn.chm"),
    include_bytes!("../assets/themes/walnut/pieces/rook.chm"),
    include_bytes!("../assets/themes/walnut/pieces/knight.chm"),
    include_bytes!("../assets/themes/walnut/pieces/bishop.chm"),
    include_bytes!("../assets/themes/walnut/pieces/queen.chm"),
    include_bytes!("../assets/themes/walnut/pieces/king.chm"),
    include_bytes!("../assets/themes/walnut/board-atlas.png"),
    include_bytes!("../assets/themes/walnut/frame.png"),
    include_bytes!("../assets/themes/walnut/pieces/light.png"),
    include_bytes!("../assets/themes/walnut/pieces/dark.png"),
];

const PORCELAIN_ASSETS: [&[u8]; 10] = [
    include_bytes!("../assets/themes/porcelain/pieces/pawn.chm"),
    include_bytes!("../assets/themes/porcelain/pieces/rook.chm"),
    include_bytes!("../assets/themes/porcelain/pieces/knight.chm"),
    include_bytes!("../assets/themes/porcelain/pieces/bishop.chm"),
    include_bytes!("../assets/themes/porcelain/pieces/queen.chm"),
    include_bytes!("../assets/themes/porcelain/pieces/king.chm"),
    include_bytes!("../assets/themes/porcelain/board-atlas.png"),
    include_bytes!("../assets/themes/porcelain/frame.png"),
    include_bytes!("../assets/themes/porcelain/pieces/light.png"),
    include_bytes!("../assets/themes/porcelain/pieces/dark.png"),
];

#[cfg(test)]
mod tests {
    use super::{Appearance, AppearanceStyle};
    use std::str::FromStr;

    const STYLES: [AppearanceStyle; 3] = [
        AppearanceStyle::Classic,
        AppearanceStyle::Walnut,
        AppearanceStyle::Porcelain,
    ];

    #[test]
    fn style_id_roundtrips_through_from_str() {
        for style in STYLES {
            assert_eq!(AppearanceStyle::from_str(style.id()), Ok(style));
            assert_eq!(AppearanceStyle::default(), AppearanceStyle::Classic);
        }
        assert!(AppearanceStyle::from_str("marble").is_err());
    }

    #[test]
    fn bundled_assets_are_complete_and_paired() {
        for style in STYLES {
            let has_assets = style.piece_meshes().is_some();
            assert_eq!(
                has_assets,
                style.board_atlas().is_some()
                    && style.frame().is_some()
                    && style.light_texture().is_some()
                    && style.dark_texture().is_some(),
                "{style:?} mixes bundled and missing assets"
            );
            if let Some(meshes) = style.piece_meshes() {
                assert!(meshes.iter().all(|m| m.iter().any(|&b| b != 0)));
                assert!(style.board_atlas().unwrap().iter().any(|&b| b != 0));
                assert!(style.frame().unwrap().iter().any(|&b| b != 0));
                assert!(style.light_texture().unwrap().iter().any(|&b| b != 0));
                assert!(style.dark_texture().unwrap().iter().any(|&b| b != 0));
            }
        }
        assert_eq!(Appearance::default().board, AppearanceStyle::Classic);
        assert_eq!(Appearance::default().pieces, AppearanceStyle::Classic);
    }
}
