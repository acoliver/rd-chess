use std::collections::VecDeque;
use worldrunner::scene::viewer::{
    AudioService, AudioServiceError, AudioStatus, AudioUnavailable, ClipHandle, VoiceHandle,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoundCue {
    Move,
    Capture,
    Check,
    Castle,
    GameEnd,
}

#[derive(Default)]
pub(super) struct Sounds {
    clips: Option<[ClipHandle; 5]>,
    pending: VecDeque<SoundCue>,
    active: Vec<(VoiceHandle, SoundCue)>,
    initialized: bool,
    warning: Option<String>,
}

impl Sounds {
    pub(super) fn queue(&mut self, cue: SoundCue, enabled: bool) {
        if enabled {
            self.pending.push_back(cue);
        }
    }

    #[cfg(test)]
    pub(super) fn pending_cues(&self) -> impl Iterator<Item = SoundCue> + '_ {
        self.pending.iter().copied()
    }

    pub(super) fn playing(&self) -> &[(VoiceHandle, SoundCue)] {
        &self.active
    }

    pub(super) fn audio_finished(&mut self, voice: &VoiceHandle) {
        if let Some(index) = self.active.iter().position(|(active, _)| active == voice) {
            self.active.remove(index);
        }
    }

    /// The warning describes the device Sound asks for, so it is hidden while Sound is off.
    pub(super) fn status(&self, enabled: bool) -> Option<&str> {
        self.warning.as_deref().filter(|_| enabled)
    }

    pub(super) fn status_changed(&mut self, status: AudioStatus) {
        if let AudioStatus::Unavailable(reason) = status
            && reason != AudioUnavailable::NullDevice
            && self.warning.is_none()
        {
            self.warning = Some(format!("Sound unavailable: {reason:?}"));
        }
    }

    pub(super) fn update(&mut self, audio: &mut AudioService, enabled: bool) -> Result<(), String> {
        self.update_with(audio, enabled, |audio| {
            audio.start_device(AudioService::open_default_device)
        })
    }

    /// The device opens on the first update with Sound on, so a game with Sound off never touches it.
    fn update_with(
        &mut self,
        audio: &mut AudioService,
        enabled: bool,
        mut start_device: impl FnMut(&mut AudioService) -> Result<(), AudioServiceError>,
    ) -> Result<(), String> {
        if !enabled {
            self.pending.clear();
            return Ok(());
        }
        if !self.initialized {
            self.clips = Some(load_clips(audio)?);
            if let Err(error) = start_device(audio)
                && !matches!(
                    error,
                    AudioServiceError::Unavailable(AudioStatus::Unavailable(
                        AudioUnavailable::NullDevice
                    ))
                )
            {
                self.warning = Some(format!("Sound unavailable: {error}"));
            }
            self.initialized = true;
        }
        self.play_pending(audio)
    }

    pub(super) fn play_pending(&mut self, audio: &mut AudioService) -> Result<(), String> {
        if let Some(clips) = &self.clips {
            while let Some(cue) = self.pending.pop_front() {
                let clip = &clips[match cue {
                    SoundCue::Move => 0,
                    SoundCue::Capture => 1,
                    SoundCue::Check => 2,
                    SoundCue::Castle => 3,
                    SoundCue::GameEnd => 4,
                }];
                match audio.play(clip, 1.0) {
                    Ok(voice) => self.active.push((voice, cue)),
                    Err(AudioServiceError::Unavailable(status)) => {
                        if !matches!(
                            status,
                            AudioStatus::Unavailable(AudioUnavailable::NullDevice)
                        ) && self.warning.is_none()
                        {
                            self.warning = Some(format!("Sound unavailable: {status:?}"));
                        }
                    }
                    Err(error) => return Err(error.to_string()),
                }
            }
        }
        Ok(())
    }
}

fn load_clips(audio: &mut AudioService) -> Result<[ClipHandle; 5], String> {
    Ok([
        audio
            .load_wav(include_bytes!("../../assets/sounds/move.wav"))
            .map_err(|e| e.to_string())?,
        audio
            .load_wav(include_bytes!("../../assets/sounds/capture.wav"))
            .map_err(|e| e.to_string())?,
        audio
            .load_wav(include_bytes!("../../assets/sounds/check.wav"))
            .map_err(|e| e.to_string())?,
        audio
            .load_wav(include_bytes!("../../assets/sounds/castle.wav"))
            .map_err(|e| e.to_string())?,
        audio
            .load_wav(include_bytes!("../../assets/sounds/game_end.wav"))
            .map_err(|e| e.to_string())?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_device_is_reported_once_and_does_not_fail_playback_flow() {
        let mut audio = AudioService::default();
        let mut sounds = Sounds {
            clips: Some(load_clips(&mut audio).unwrap()),
            ..Sounds::default()
        };
        sounds.queue(SoundCue::Move, true);
        sounds.queue(SoundCue::Capture, true);

        sounds.play_pending(&mut audio).unwrap();

        assert_eq!(
            sounds.status(true),
            Some("Sound unavailable: Unavailable(NotStarted)")
        );
        assert_eq!(sounds.pending_cues().count(), 0);
    }

    const OPEN_FAILED: &str =
        "Sound unavailable: audio device is not available: Unavailable(OpenFailed)";

    fn must_not_start(_: &mut AudioService) -> Result<(), AudioServiceError> {
        panic!("the audio device must not start while Sound is off");
    }

    fn open_fails(_: &mut AudioService) -> Result<(), AudioServiceError> {
        Err(AudioServiceError::Unavailable(AudioStatus::Unavailable(
            AudioUnavailable::OpenFailed,
        )))
    }

    #[test]
    fn sound_off_never_starts_the_device_and_shows_no_warning() {
        let mut audio = AudioService::default();
        let mut sounds = Sounds::default();

        sounds
            .update_with(&mut audio, false, must_not_start)
            .unwrap();
        sounds
            .update_with(&mut audio, false, must_not_start)
            .unwrap();

        assert_eq!(sounds.status(false), None);
        assert_eq!(
            audio.status(),
            AudioStatus::Unavailable(AudioUnavailable::NotStarted)
        );
    }

    #[test]
    fn sound_turned_on_starts_the_device_once_and_a_failing_device_warns_once() {
        let mut audio = AudioService::default();
        let mut sounds = Sounds::default();
        sounds
            .update_with(&mut audio, false, must_not_start)
            .unwrap();

        let mut starts = 0;
        sounds
            .update_with(&mut audio, true, |audio| {
                starts += 1;
                open_fails(audio)
            })
            .unwrap();
        assert_eq!(starts, 1);
        assert_eq!(sounds.status(true), Some(OPEN_FAILED));

        sounds.queue(SoundCue::Move, true);
        sounds
            .update_with(&mut audio, true, |audio| {
                starts += 1;
                open_fails(audio)
            })
            .unwrap();
        assert_eq!(starts, 1);
        assert_eq!(sounds.status(true), Some(OPEN_FAILED));
        assert_eq!(sounds.pending_cues().count(), 0);
    }

    #[test]
    fn warning_is_hidden_while_sound_is_off_and_returns_with_the_same_text() {
        let mut audio = AudioService::default();
        let mut sounds = Sounds::default();
        sounds.update_with(&mut audio, true, open_fails).unwrap();

        sounds
            .update_with(&mut audio, false, must_not_start)
            .unwrap();
        assert_eq!(sounds.status(false), None);

        sounds.update_with(&mut audio, true, open_fails).unwrap();
        assert_eq!(sounds.status(true), Some(OPEN_FAILED));
    }

    #[test]
    fn null_device_start_is_silent() {
        let mut audio = AudioService::default();
        let mut sounds = Sounds::default();

        sounds
            .update_with(&mut audio, true, |_| {
                Err(AudioServiceError::Unavailable(AudioStatus::Unavailable(
                    AudioUnavailable::NullDevice,
                )))
            })
            .unwrap();

        assert_eq!(sounds.status(true), None);
    }
}
