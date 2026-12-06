use crate::appearance::{Appearance, AppearanceStyle};
use worldrunner::world::worldrunner_save::{SettingValue, Settings};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameSettings {
    pub level: u8,
    pub side: usize,
    pub markers: bool,
    pub overhead: bool,
    pub sound: bool,
    pub appearance: Appearance,
}
impl Default for GameSettings {
    fn default() -> Self {
        Self {
            level: 1,
            side: 0,
            markers: true,
            overhead: false,
            sound: true,
            appearance: Appearance::default(),
        }
    }
}
impl GameSettings {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !(1..=8).contains(&self.level) || self.side > 2 {
            return Err("invalid default computer level or side".into());
        }
        Ok(())
    }
    pub(super) fn encode(self) -> Settings {
        Settings::from([
            ("version".into(), SettingValue::Integer(1)),
            ("level".into(), SettingValue::Integer(i64::from(self.level))),
            (
                "side".into(),
                SettingValue::Integer(i64::try_from(self.side).expect("three sides")),
            ),
            ("markers".into(), SettingValue::Bool(self.markers)),
            ("sound".into(), SettingValue::Bool(self.sound)),
            (
                "board".into(),
                SettingValue::String(self.appearance.board.id().into()),
            ),
            (
                "pieces".into(),
                SettingValue::String(self.appearance.pieces.id().into()),
            ),
            (
                "camera".into(),
                SettingValue::String(if self.overhead { "overhead" } else { "hero" }.into()),
            ),
        ])
    }
    pub(super) fn decode(values: &Settings) -> Result<Self, String> {
        let invalid = || "invalid chess settings".to_owned();
        let Some(SettingValue::Integer(1)) = values.get("version") else {
            return Err(invalid());
        };
        let Some(SettingValue::Integer(level)) = values.get("level") else {
            return Err(invalid());
        };
        let Some(SettingValue::Integer(side)) = values.get("side") else {
            return Err(invalid());
        };
        let Some(SettingValue::Bool(markers)) = values.get("markers") else {
            return Err(invalid());
        };
        let Some(SettingValue::String(camera)) = values.get("camera") else {
            return Err(invalid());
        };
        let sound = match values.get("sound") {
            None => true,
            Some(SettingValue::Bool(sound)) => *sound,
            Some(_) => return Err(invalid()),
        };
        let style = |key| match values.get(key) {
            None => Ok(AppearanceStyle::default()),
            Some(SettingValue::String(id)) => id.parse().map_err(|_| invalid()),
            Some(_) => Err(invalid()),
        };
        let optional_keys = ["sound", "board", "pieces"]
            .into_iter()
            .filter(|key| values.contains_key(*key))
            .count();
        if values.len() != 5 + optional_keys || !["hero", "overhead"].contains(&camera.as_str()) {
            return Err(invalid());
        }
        let settings = Self {
            level: u8::try_from(*level).map_err(|_| invalid())?,
            side: usize::try_from(*side).map_err(|_| invalid())?,
            markers: *markers,
            overhead: camera == "overhead",
            sound,
            appearance: Appearance {
                board: style("board")?,
                pieces: style("pieces")?,
            },
        };
        settings.validate()?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_setting_round_trips_and_old_five_key_document_defaults_on() {
        let settings = GameSettings {
            sound: false,
            appearance: Appearance {
                board: crate::appearance::AppearanceStyle::Walnut,
                pieces: crate::appearance::AppearanceStyle::Porcelain,
            },
            ..GameSettings::default()
        };
        assert_eq!(GameSettings::decode(&settings.encode()).unwrap(), settings);

        let old = Settings::from([
            ("version".into(), SettingValue::Integer(1)),
            ("level".into(), SettingValue::Integer(3)),
            ("side".into(), SettingValue::Integer(2)),
            ("markers".into(), SettingValue::Bool(false)),
            ("camera".into(), SettingValue::String("overhead".into())),
        ]);
        assert_eq!(
            GameSettings::decode(&old).unwrap(),
            GameSettings {
                level: 3,
                side: 2,
                markers: false,
                overhead: true,
                sound: true,
                appearance: Appearance::default(),
            }
        );
    }

    #[test]
    fn window_acceptance_fixture_is_the_sound_off_document() {
        let fixture: &[u8] = include_bytes!("../../../assets/settings/window-sound-off.rds");

        let read = tempfile::tempdir().unwrap();
        std::fs::write(read.path().join("settings.rds"), fixture).unwrap();
        let settings = crate::retained::persistence::Storage::open(read.path().to_path_buf())
            .settings()
            .unwrap();
        assert!(!settings.sound);
    }
}
