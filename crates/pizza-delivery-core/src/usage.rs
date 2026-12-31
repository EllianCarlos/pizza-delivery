use serde::{Deserialize, Serialize};

/// How far the token counts of a [`Usage`] can be trusted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UsageQuality {
    /// The agent reported them.
    Reported,
    /// Added up from partial output, because the run never reported a total.
    Estimated,
    #[default]
    Unknown,
}

/// What one agent run spent. A `None` count is unknown, never zero.
///
/// `input_tokens` is all input: fresh, cache write and cache read together.
/// `output_tokens` is all output, of which `reasoning_tokens` is a part.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct Usage {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub cost_microusd: Option<u64>,
    #[serde(default)]
    pub wall_ms: Option<u64>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub candidate_position: Option<u32>,
    #[serde(default)]
    pub fresh_input_tokens: Option<u64>,
    #[serde(default)]
    pub cache_write_tokens: Option<u64>,
    #[serde(default)]
    pub cache_read_tokens: Option<u64>,
    #[serde(default)]
    pub reasoning_tokens: Option<u64>,
    #[serde(default)]
    pub quality: UsageQuality,
}

/// Token counts as one CLI splits them. `output` includes `reasoning`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub fresh: u64,
    pub cache_write: Option<u64>,
    pub cache_read: Option<u64>,
    pub output: u64,
    pub reasoning: Option<u64>,
}

impl Usage {
    pub fn counted(counts: Counts, quality: UsageQuality) -> Usage {
        let cached = counts.cache_write.unwrap_or(0) + counts.cache_read.unwrap_or(0);
        Usage {
            fresh_input_tokens: Some(counts.fresh),
            cache_write_tokens: counts.cache_write,
            cache_read_tokens: counts.cache_read,
            input_tokens: Some(counts.fresh + cached),
            output_tokens: Some(counts.output),
            reasoning_tokens: counts.reasoning,
            quality,
            ..Usage::default()
        }
    }

    /// Input and output together, when both are known.
    pub fn total_tokens(&self) -> Option<u64> {
        self.input_tokens
            .zip(self.output_tokens)
            .map(|(i, o)| i.saturating_add(o))
    }

    /// The tokens that count toward a token cap and its estimates: fresh input,
    /// cache write and output, never cache reads.
    pub fn uncached_tokens(&self) -> Option<u64> {
        self.total_tokens()
            .map(|t| t.saturating_sub(self.cache_read_tokens.unwrap_or(0)))
    }
}
