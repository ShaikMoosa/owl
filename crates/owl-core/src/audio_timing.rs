//! REC-05 pure audio channel normalization, mute and drift measurement.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioTrack {
    pub id: String,
    pub kind: AudioKind,
    pub sample_rate_hz: u32,
    pub start_media_ns: u64,
    pub samples: Vec<f32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioKind {
    Microphone,
    System,
}
impl AudioTrack {
    pub fn normalized_48k(&self, muted: bool) -> Vec<f32> {
        if muted {
            return vec![
                0.0;
                ((self.samples.len() as u64 * 48_000) / u64::from(self.sample_rate_hz.max(1)))
                    as usize
            ];
        }
        if self.sample_rate_hz == 48_000 {
            return self.samples.clone();
        }
        let len = ((self.samples.len() as u64 * 48_000) / u64::from(self.sample_rate_hz)) as usize;
        (0..len)
            .map(|i| {
                let pos = i as f64 * self.sample_rate_hz as f64 / 48_000.0;
                self.samples
                    .get((pos.round() as usize).min(self.samples.len().saturating_sub(1)))
                    .copied()
                    .unwrap_or(0.0)
            })
            .collect()
    }
    pub fn peak(&self) -> f32 {
        self.samples.iter().map(|s| s.abs()).fold(0.0, f32::max)
    }
    pub fn is_clipping(&self) -> bool {
        self.peak() > 1.0
    }
}
/// Drift between sample-based duration and media-clock duration in nanoseconds.
pub fn drift_ns(track: &AudioTrack) -> i128 {
    let expected =
        (track.samples.len() as i128 * 1_000_000_000) / track.sample_rate_hz.max(1) as i128;
    expected - track.start_media_ns as i128
}
/// Mix normalized tracks at start offsets, clipping only final mix to [-1,1].
pub fn mix_48k(tracks: &[AudioTrack], total_duration_ms: u64) -> Vec<f32> {
    let total = ((total_duration_ms * 48_000) / 1000) as usize;
    let mut out = vec![0.0f32; total];
    for track in tracks {
        let samples = track.normalized_48k(false);
        let start = ((track.start_media_ns * 48_000) / 1_000_000_000) as usize;
        for (i, s) in samples.iter().enumerate() {
            if let Some(dst) = out.get_mut(start + i) {
                *dst = (*dst + *s).clamp(-1.0, 1.0);
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_to_48k_muted_is_silent_and_peak_clipping_detected() {
        let t = AudioTrack {
            id: "mic".into(),
            kind: AudioKind::Microphone,
            sample_rate_hz: 24_000,
            start_media_ns: 0,
            samples: vec![0.5; 2400],
        };
        assert_eq!(t.normalized_48k(false).len(), 4800);
        assert!(t.normalized_48k(true).iter().all(|s| *s == 0.0));
        assert!(!t.is_clipping());
        assert!(
            AudioTrack {
                samples: vec![1.5],
                ..t.clone()
            }
            .is_clipping()
        );
    }
    #[test]
    fn drift_mix_aligns_start_offsets_bounded() {
        let mic = AudioTrack {
            id: "mic".into(),
            kind: AudioKind::Microphone,
            sample_rate_hz: 48_000,
            start_media_ns: 0,
            samples: vec![0.5; 480],
        };
        let sys = AudioTrack {
            id: "sys".into(),
            kind: AudioKind::System,
            sample_rate_hz: 48_000,
            start_media_ns: 5_000_000,
            samples: vec![-0.25; 480],
        };
        assert_eq!(drift_ns(&mic), 10_000_000);
        let mix = mix_48k(&[mic, sys], 20);
        assert_eq!(mix.len(), 960);
        assert_eq!(mix[0], 0.5);
        assert_eq!(mix[479], 0.25);
        assert_eq!(mix[480], -0.25);
        let clipped = mix_48k(
            &[
                AudioTrack {
                    samples: vec![1.0; 48],
                    ..AudioTrack {
                        id: "x".into(),
                        kind: AudioKind::Microphone,
                        sample_rate_hz: 48_000,
                        start_media_ns: 0,
                        samples: vec![],
                    }
                },
                AudioTrack {
                    samples: vec![1.0; 48],
                    ..AudioTrack {
                        id: "y".into(),
                        kind: AudioKind::System,
                        sample_rate_hz: 48_000,
                        start_media_ns: 0,
                        samples: vec![],
                    }
                },
            ],
            1,
        );
        assert_eq!(clipped[0], 1.0);
    }
}
