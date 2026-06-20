/// Snapshot of engine state at a given tick.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TickSnapshot {
    pub tick: u64,
    pub frame_count: usize,
    pub total_evaluations: usize,
    pub total_conflicts: usize,
    pub profile_count: usize,
    pub dominant_subsystem: Option<u8>,
    pub dominant_octant: Option<u8>,
    pub depth_store_len: usize,
    pub avg_depths: [u32; 8],
    pub emergent_pending: usize,
    pub emergent_approved: usize,
    /// Number of experience traces in the Arbiter
    pub experience_traces: usize,
    /// Number of tension traces (low-coherence unresolved patterns)
    pub tension_traces: usize,
    // V6 fields
    pub activity_fill: usize,
    pub dominant_persistence: f32,
    pub entropy_gradient: f32,
    pub oscillation_score: f32,
    pub cascade_score: f32,
    pub activity_signatures: Vec<String>,
    pub meta_active_count: usize,
    pub meta_dominant: Option<String>,
    pub composite_suspects: Vec<String>,
    pub fatigue_count: usize,
    /// Average shell_similarity across active FrameWeaver candidates.
    pub avg_shell_similarity: f32,
    /// Active dilemmas in DilemmaStore (DilemmaDetector V2.0).
    #[serde(default)]
    pub dilemma_active: usize,
    /// Resolved dilemmas accumulated since run start.
    #[serde(default)]
    pub dilemma_resolved: usize,
    /// Frame anchors in raw EXPERIENCE domain (domain 109) with TOKEN_FLAG_FRAME_ANCHOR.
    /// Counts STATE_ACTIVE + STATE_SLEEPING — не фильтрует по state.
    /// Диагностика: если >0 но depth_store_len=0, анкеры есть но NeuralAdvisor их не видит.
    #[serde(default)]
    pub frames_in_experience: usize,
    /// Frame anchors with STATE_ACTIVE в домене 109 (те что NeuralAdvisor должен видеть).
    #[serde(default)]
    pub frames_active_in_experience: usize,
}

/// Event recorded when a text is injected, with routing diagnostics.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InjectionEvent {
    pub tick: u64,
    pub entry_id: String,
    pub expected_subsystem: Option<String>,
    pub detected_subsystem: Option<u8>,
    /// Coherence score from routing (None if routing didn't occur)
    pub coherence: Option<f32>,
    /// Whether a reflex was hit (fast path)
    pub reflex_hit: bool,
    /// Number of multi-pass iterations
    pub passes: u8,
    /// Cumulative experience traces at injection time
    pub experience_traces_at_injection: usize,
    /// Per-text detected subsystem (max energy delta before→after injection).
    /// None if no subsystem refs are loaded or energy didn't change.
    pub per_text_detected: Option<String>,
}
