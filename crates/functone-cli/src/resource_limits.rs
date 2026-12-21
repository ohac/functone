//! CLI execution budgets. These limits do not change Project semantics.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResourceProfile {
    Standard,
    Large,
    NativeAuthoring,
    NativeLongform,
}

impl ResourceProfile {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Large => "large",
            Self::NativeAuthoring => "native_authoring",
            Self::NativeLongform => "native_longform",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value {
            "standard" => Ok(Self::Standard),
            "large" => Ok(Self::Large),
            "native_authoring" if !cfg!(target_arch = "wasm32") => Ok(Self::NativeAuthoring),
            "native_authoring" => Err(
                "Resource Profile `native_authoring` is available only on native targets".into(),
            ),
            "native_longform" if !cfg!(target_arch = "wasm32") => Ok(Self::NativeLongform),
            "native_longform" => {
                Err("Resource Profile `native_longform` is available only on native targets".into())
            }
            _ => Err(format!(
                "unknown Resource Profile `{value}`; expected `standard`, `large`, `native_authoring`, or `native_longform`"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResourceLimits {
    pub(crate) profile: ResourceProfile,
    pub(crate) expanded_notes: u64,
    pub(crate) output_frames: u64,
    pub(crate) renderer_output_frames_sum: u64,
    pub(crate) cumulative_voice_graph_node_frames: u64,
    pub(crate) intermediate_channel_frames: u64,
    pub(crate) harmonic_stack_partial_frames: u64,
    pub(crate) formant_frames: u64,
    pub(crate) maximum_gate_polyphony: u64,
    explicit_overrides: [bool; 8],
}

impl ResourceLimits {
    pub(crate) const fn standard() -> Self {
        Self {
            profile: ResourceProfile::Standard,
            expanded_notes: 1_024,
            output_frames: 8_000_000,
            renderer_output_frames_sum: 16_000_000,
            cumulative_voice_graph_node_frames: 16_000_000,
            intermediate_channel_frames: 16_000_000,
            harmonic_stack_partial_frames: 32_000_000,
            formant_frames: 32_000_000,
            maximum_gate_polyphony: 64,
            explicit_overrides: [false; 8],
        }
    }

    pub(crate) const fn large() -> Self {
        Self {
            profile: ResourceProfile::Large,
            expanded_notes: 8_192,
            output_frames: 32_000_000,
            renderer_output_frames_sum: 128_000_000,
            cumulative_voice_graph_node_frames: 128_000_000,
            intermediate_channel_frames: 128_000_000,
            harmonic_stack_partial_frames: 256_000_000,
            formant_frames: 256_000_000,
            maximum_gate_polyphony: 128,
            explicit_overrides: [false; 8],
        }
    }

    /// Explicit Native authoring budget calibrated for the measured ~3-minute
    /// T03-derived and ~5.3-minute repetitive Jazz workloads. Only the
    /// cumulative channel-frame admission ceiling differs from `large`.
    pub(crate) const fn native_authoring() -> Self {
        let mut limits = Self::large();
        limits.profile = ResourceProfile::NativeAuthoring;
        limits.intermediate_channel_frames = 512_000_000;
        limits
    }

    pub(crate) const fn native_longform() -> Self {
        Self {
            profile: ResourceProfile::NativeLongform,
            expanded_notes: 32_768,
            output_frames: 48_000_000,
            renderer_output_frames_sum: 256_000_000,
            cumulative_voice_graph_node_frames: 256_000_000,
            intermediate_channel_frames: 512_000_000,
            harmonic_stack_partial_frames: 512_000_000,
            formant_frames: 512_000_000,
            maximum_gate_polyphony: 128,
            explicit_overrides: [false; 8],
        }
    }

    pub(crate) fn set_override(&mut self, key: &str, value: u64) -> Result<(), String> {
        let (target, maximum, unit, index) = match key {
            "expanded_notes" => (&mut self.expanded_notes, 32_768, "notes", 0),
            "output_frames" => (&mut self.output_frames, 48_000_000, "frames", 1),
            "renderer_output_frames_sum" => (
                &mut self.renderer_output_frames_sum,
                256_000_000,
                "frames",
                2,
            ),
            "cumulative_voice_graph_node_frames" => (
                &mut self.cumulative_voice_graph_node_frames,
                256_000_000,
                "node_frames",
                3,
            ),
            "intermediate_channel_frames" => (
                &mut self.intermediate_channel_frames,
                if matches!(
                    self.profile,
                    ResourceProfile::NativeAuthoring | ResourceProfile::NativeLongform
                ) {
                    512_000_000
                } else {
                    128_000_000
                },
                "channel_frames",
                4,
            ),
            "harmonic_stack_partial_frames" => (
                &mut self.harmonic_stack_partial_frames,
                512_000_000,
                "partial_frames",
                5,
            ),
            "formant_frames" => (&mut self.formant_frames, 512_000_000, "formant_frames", 6),
            "maximum_gate_polyphony" => (&mut self.maximum_gate_polyphony, 256, "voices", 7),
            _ => {
                return Err(format!(
                    "unknown or fixed Resource limit `{key}`; configurable keys are expanded_notes, output_frames, renderer_output_frames_sum, cumulative_voice_graph_node_frames, intermediate_channel_frames, harmonic_stack_partial_frames, formant_frames, maximum_gate_polyphony"
                ));
            }
        };
        if value > maximum {
            return Err(format!(
                "Resource limit `{key}` value {value} {unit} exceeds the implementation safety ceiling {maximum} {unit}"
            ));
        }
        *target = value;
        self.explicit_overrides[index] = true;
        Ok(())
    }

    pub(crate) fn is_explicitly_overridden(self, key: &str) -> bool {
        match key {
            "expanded_notes" => self.explicit_overrides[0],
            "output_frames" => self.explicit_overrides[1],
            "renderer_output_frames_sum" => self.explicit_overrides[2],
            "cumulative_voice_graph_node_frames" => self.explicit_overrides[3],
            "intermediate_channel_frames" => self.explicit_overrides[4],
            "harmonic_stack_partial_frames" => self.explicit_overrides[5],
            "formant_frames" => self.explicit_overrides[6],
            "maximum_gate_polyphony" => self.explicit_overrides[7],
            _ => false,
        }
    }

    pub(crate) fn entries(self) -> [(&'static str, u64, &'static str, bool); 8] {
        [
            ("expanded_notes", self.expanded_notes, "notes", true),
            ("output_frames", self.output_frames, "frames", true),
            (
                "renderer_output_frames_sum",
                self.renderer_output_frames_sum,
                "frames",
                true,
            ),
            (
                "cumulative_voice_graph_node_frames",
                self.cumulative_voice_graph_node_frames,
                "node_frames",
                true,
            ),
            (
                "intermediate_channel_frames",
                self.intermediate_channel_frames,
                "channel_frames",
                true,
            ),
            (
                "harmonic_stack_partial_frames",
                self.harmonic_stack_partial_frames,
                "partial_frames",
                true,
            ),
            (
                "formant_frames",
                self.formant_frames,
                "formant_frames",
                true,
            ),
            (
                "maximum_gate_polyphony",
                self.maximum_gate_polyphony,
                "voices",
                true,
            ),
        ]
    }
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self::standard()
    }
}

#[cfg(test)]
mod tests {
    use super::{ResourceLimits, ResourceProfile};

    #[test]
    fn native_authoring_is_explicit_and_only_raises_intermediate_frames() {
        let large = ResourceLimits::large();
        let native = ResourceLimits::native_authoring();
        assert_eq!(native.profile, ResourceProfile::NativeAuthoring);
        assert_eq!(native.intermediate_channel_frames, 512_000_000);
        assert_eq!(
            native.entries().map(|(_, value, _, _)| value),
            [
                large.expanded_notes,
                large.output_frames,
                large.renderer_output_frames_sum,
                large.cumulative_voice_graph_node_frames,
                512_000_000,
                large.harmonic_stack_partial_frames,
                large.formant_frames,
                large.maximum_gate_polyphony,
            ]
        );
    }

    #[test]
    fn native_authoring_override_ceiling_is_finite_and_existing_profiles_unchanged() {
        let mut native = ResourceLimits::native_authoring();
        assert!(
            native
                .set_override("intermediate_channel_frames", 512_000_001)
                .is_err()
        );
        assert!(
            native
                .set_override("intermediate_channel_frames", 512_000_000)
                .is_ok()
        );
        let mut large = ResourceLimits::large();
        assert!(
            large
                .set_override("intermediate_channel_frames", 128_000_001)
                .is_err()
        );
    }

    #[test]
    fn native_authoring_profile_name_is_not_parseable_on_wasm_targets() {
        let parsed = ResourceProfile::parse("native_authoring");
        if cfg!(target_arch = "wasm32") {
            assert!(parsed.is_err());
        } else {
            assert_eq!(parsed.unwrap(), ResourceProfile::NativeAuthoring);
        }
    }

    #[test]
    fn native_longform_has_finite_requested_limits_and_is_independent() {
        let longform = ResourceLimits::native_longform();
        assert_eq!(longform.profile, ResourceProfile::NativeLongform);
        assert_eq!(
            longform.entries().map(|entry| entry.1),
            [
                32_768,
                48_000_000,
                256_000_000,
                256_000_000,
                512_000_000,
                512_000_000,
                512_000_000,
                128,
            ]
        );
        assert_eq!(ResourceLimits::standard().output_frames, 8_000_000);
        assert_eq!(ResourceLimits::large().output_frames, 32_000_000);
        assert_eq!(ResourceLimits::native_authoring().output_frames, 32_000_000);
    }

    #[test]
    fn native_longform_is_native_only_and_override_is_bounded() {
        let parsed = ResourceProfile::parse("native_longform");
        if cfg!(target_arch = "wasm32") {
            assert!(parsed.is_err());
        } else {
            assert_eq!(parsed.unwrap(), ResourceProfile::NativeLongform);
        }
        let mut limits = ResourceLimits::native_longform();
        assert!(
            limits
                .set_override("intermediate_channel_frames", 512_000_001)
                .is_err()
        );
        assert!(
            limits
                .set_override("intermediate_channel_frames", 512_000_000)
                .is_ok()
        );
    }
}
