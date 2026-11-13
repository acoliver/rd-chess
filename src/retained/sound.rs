use std::collections::VecDeque;
use worldrunner::scene::viewer::{
    AudioService, AudioServiceError, AudioStatus, AudioUnavailable, ClipHandle, RetainedHost,
    VoiceHandle,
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

    pub(super) fn status(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    pub(super) fn status_changed(&mut self, status: AudioStatus) {
        if let AudioStatus::Unavailable(reason) = status
            && reason != AudioUnavailable::NullDevice
            && self.warning.is_none()
        {
            self.warning = Some(format!("Sound unavailable: {reason:?}"));
        }
    }

    pub(super) fn update(&mut self, host: &mut RetainedHost) -> Result<(), String> {
        if !self.initialized {
            self.clips = Some(load_clips(host.audio())?);
            let audio = host.audio();
            if let Err(error) = audio.start_device()
                && !matches!(
                    audio.status(),
                    AudioStatus::Unavailable(AudioUnavailable::NullDevice)
                )
            {
                self.warning = Some(format!("Sound unavailable: {error}"));
            }
            self.initialized = true;
        }
        self.play_pending(host.audio())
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
            sounds.status(),
            Some("Sound unavailable: Unavailable(NotStarted)")
        );
        assert_eq!(sounds.pending_cues().count(), 0);
    }
}
