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
/// Signed start drift in nanoseconds from the expected media-clock timestamp.
pub fn drift_ns(track: &AudioTrack, expected_start_media_ns: u64) -> i128 {
    track.start_media_ns as i128 - expected_start_media_ns as i128
}
/// Mix normalized tracks at start offsets, clipping only final mix to [-1,1].
pub fn mix_48k(tracks: &[AudioTrack], total_duration_ms: u64) -> Result<Vec<f32>, &'static str> {
    let total_u128 = u128::from(total_duration_ms) * 48_000 / 1000;
    if total_u128 > 48_000 * 600 {
        return Err("mix duration exceeds the 10 minute memory bound");
    }
    let total = total_u128 as usize;
    let mut out = vec![0.0f32; total];
    for track in tracks {
        let samples = track.normalized_48k(false);
        let start_u128 = u128::from(track.start_media_ns) * 48_000 / 1_000_000_000;
        let Ok(start) = usize::try_from(start_u128) else {
            continue;
        };
        for (i, s) in samples.iter().enumerate() {
            if let Some(dst) = out.get_mut(start + i) {
                *dst += *s;
            }
        }
    }
    for sample in &mut out {
        *sample = sample.clamp(-1.0, 1.0);
    }
    Ok(out)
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
        assert_eq!(drift_ns(&mic, 0), 0);
        assert_eq!(drift_ns(&sys, 5_000_000), 0);
        assert_eq!(drift_ns(&mic, 1_000_000), -1_000_000);
        let mix = mix_48k(&[mic, sys], 20).unwrap();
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
        )
        .unwrap();
        assert_eq!(clipped[0], 1.0);
    }
    #[test]
    fn mixing_is_order_independent_and_clamps_only_after_all_tracks() {
        let track = |id: &str, sample: f32| AudioTrack {
            id: id.into(),
            kind: AudioKind::Microphone,
            sample_rate_hz: 48_000,
            start_media_ns: 0,
            samples: vec![sample; 48],
        };
        let a = track("a", -0.8);
        let b = track("b", 1.0);
        let first = mix_48k(&[a.clone(), b.clone(), a.clone()], 1).unwrap();
        let second = mix_48k(&[a.clone(), a.clone(), b], 1).unwrap();
        assert_eq!(first, second);
        assert!((first[0] - (-0.6)).abs() < 1e-6);
        assert!(mix_48k(&[a], u64::MAX).is_err());
    }
}
