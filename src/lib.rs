use serde::{Deserialize, Serialize};

// ── AcousticRoom ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcousticRoom {
    pub id: String,
    pub dimensions: (f64, f64, f64), // (width, depth, height) in meters
    pub absorption: f64,             // 0.0 = perfect reflection, 1.0 = perfect absorption
    pub temperature: f64,            // Celsius
}

impl AcousticRoom {
    pub fn speed_of_sound(&self) -> f64 {
        331.3 + 0.606 * self.temperature
    }

    pub fn volume(&self) -> f64 {
        self.dimensions.0 * self.dimensions.1 * self.dimensions.2
    }

    pub fn surface_area(&self) -> f64 {
        let (w, d, h) = self.dimensions;
        2.0 * (w * d + d * h + w * h)
    }

    /// An error unless the sizes are positive and finite, the absorption is in
    /// (0, 1] and the temperature gives a positive speed of sound.
    pub fn check(&self) -> Result<(), String> {
        let (w, d, h) = self.dimensions;
        let positive = |x: f64| x.is_finite() && x > 0.0;
        if ![w, d, h, self.volume(), self.surface_area()]
            .into_iter()
            .all(positive)
        {
            return Err(format!("room sizes {:?} are not usable", self.dimensions));
        }
        if !(self.absorption > 0.0 && self.absorption <= 1.0) {
            return Err(format!("absorption {} is not in (0, 1]", self.absorption));
        }
        if !positive(self.speed_of_sound()) {
            return Err(format!("temperature {} is not usable", self.temperature));
        }
        Ok(())
    }
}

// ── ModeType ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModeType {
    Axial,
    Tangential,
    Oblique,
}

// ── RoomMode ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomMode {
    pub frequency: f64,
    pub mode_type: ModeType,
    pub indices: (u32, u32, u32),
}

impl RoomMode {
    pub fn wavelength(&self, speed: f64) -> f64 {
        if self.frequency > 0.0 {
            speed / self.frequency
        } else {
            f64::INFINITY
        }
    }
}

// ── Reverb ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reverb {
    pub room: AcousticRoom,
}

impl Reverb {
    /// Sabine equation: RT60 = 0.161 * V / (absorption * S), air absorption
    /// ignored. NaN (not known) if [`AcousticRoom::check`] refuses the room.
    pub fn rt60(&self) -> f64 {
        if self.room.check().is_err() {
            return f64::NAN;
        }
        0.161 * self.room.volume() / (self.room.absorption * self.room.surface_area())
    }

    /// The decay model here is a single exponential, so this equals RT60.
    pub fn early_decay_time(&self) -> f64 {
        self.rt60()
    }

    /// Decay exponent at time `t`: the energy falls by 60 dB (a factor of 10^6) in RT60.
    fn decay_exponent(&self, t: f64) -> f64 {
        1e6_f64.ln() * t / self.rt60()
    }

    /// Early-to-late energy ratio in dB, split at 50 ms.
    pub fn clarity_c50(&self) -> f64 {
        10.0 * self.decay_exponent(0.05).exp_m1().log10()
    }

    /// Early-to-late energy ratio in dB, split at 80 ms.
    pub fn clarity_c80(&self) -> f64 {
        10.0 * self.decay_exponent(0.08).exp_m1().log10()
    }

    /// Fraction of the energy that arrives in the first 50 ms.
    pub fn definition_d50(&self) -> f64 {
        -(-self.decay_exponent(0.05)).exp_m1()
    }
}

/// The most modes, or mode candidates, that one call will work through.
pub const MAX_MODES: usize = 4_000_000;

// ── StandingWave ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StandingWave {
    pub room: AcousticRoom,
}

impl StandingWave {
    /// The first `n` axial modes of each of the three dimensions, sorted.
    pub fn axial_modes(&self, n: usize) -> Result<Vec<f64>, String> {
        self.first_modes(n, 1)
    }

    /// Two-dimensional modes with both indices in `1..=n`, sorted.
    pub fn tangential_modes(&self, n: usize) -> Result<Vec<f64>, String> {
        self.first_modes(n, 2)
    }

    /// Three-dimensional modes with all indices in `1..=n`, sorted.
    pub fn oblique_modes(&self, n: usize) -> Result<Vec<f64>, String> {
        self.first_modes(n, 3)
    }

    fn frequency(&self, nx: usize, ny: usize, nz: usize) -> f64 {
        let (lx, ly, lz) = self.room.dimensions;
        self.room.speed_of_sound() / 2.0
            * ((nx as f64 / lx).powi(2) + (ny as f64 / ly).powi(2) + (nz as f64 / lz).powi(2))
                .sqrt()
    }

    /// Modes with exactly `used` non-zero indices, each in `1..=n`.
    fn first_modes(&self, n: usize, used: u32) -> Result<Vec<f64>, String> {
        self.room.check()?;
        let count = n
            .checked_pow(used)
            .and_then(|c| c.checked_mul(if used == 3 { 1 } else { 3 }));
        if !matches!(count, Some(c) if c <= MAX_MODES) {
            return Err(format!("more than {MAX_MODES} modes asked for"));
        }
        let mut modes = Vec::new();
        for axes in 1u8..8 {
            if axes.count_ones() != used {
                continue;
            }
            let top = |bit: u8| if axes & bit != 0 { (1, n) } else { (0, 0) };
            let ((x0, x1), (y0, y1), (z0, z1)) = (top(1), top(2), top(4));
            for nx in x0..=x1 {
                for ny in y0..=y1 {
                    for nz in z0..=z1 {
                        modes.push(self.frequency(nx, ny, nz));
                    }
                }
            }
        }
        modes.sort_by(f64::total_cmp);
        Ok(modes)
    }

    /// Every mode at or below `max_freq` Hz, sorted and classified. An error if
    /// finding them would take more than [`MAX_MODES`] candidates.
    pub fn all_modes(&self, max_freq: f64) -> Result<Vec<RoomMode>, String> {
        self.room.check()?;
        if !(max_freq.is_finite() && max_freq >= 0.0) {
            return Err(format!("maximum frequency {max_freq} is not usable"));
        }
        let c = self.room.speed_of_sound();
        let (lx, ly, lz) = self.room.dimensions;
        // Each axis has its own highest index; a longer side has more.
        let top = [lx, ly, lz].map(|l| (max_freq * 2.0 * l / c).floor() + 1.0);
        if top.iter().map(|t| t + 1.0).product::<f64>() > MAX_MODES as f64 {
            return Err(format!(
                "modes up to {max_freq} Hz need more than {MAX_MODES} candidates"
            ));
        }
        let [mx, my, mz] = top.map(|t| t as usize);
        let mut modes = Vec::new();
        for nx in 0..=mx {
            for ny in 0..=my {
                for nz in 0..=mz {
                    let nonzero = (nx > 0) as u8 + (ny > 0) as u8 + (nz > 0) as u8;
                    let mode_type = match nonzero {
                        0 => continue,
                        1 => ModeType::Axial,
                        2 => ModeType::Tangential,
                        _ => ModeType::Oblique,
                    };
                    let f = self.frequency(nx, ny, nz);
                    if f <= max_freq {
                        modes.push(RoomMode {
                            frequency: f,
                            mode_type,
                            indices: (nx as u32, ny as u32, nz as u32),
                        });
                    }
                }
            }
        }
        modes.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
        Ok(modes)
    }

    /// Modes per Hz at a given frequency (approximate)
    pub fn mode_density(&self, freq: f64) -> f64 {
        let v = self.room.volume();
        let c = self.room.speed_of_sound();
        if freq <= 0.0 {
            return 0.0;
        }
        // dN/df ≈ 4πV f² / c³
        4.0 * std::f64::consts::PI * v * freq.powi(2) / c.powi(3)
    }

    /// Schroeder frequency: crossover from discrete to statistical behavior
    pub fn schroeder_frequency(&self) -> f64 {
        let rt60 = Reverb {
            room: self.room.clone(),
        }
        .rt60();
        let v = self.room.volume();
        2000.0 * (rt60 / v).sqrt()
    }
}

// ── ResonanceProfile ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResonanceProfile {
    pub modes: Vec<RoomMode>,
    pub rt60: f64,
    pub schroeder_freq: f64,
}

impl ResonanceProfile {
    /// Simulate frequency response (simplified: boost near modes)
    pub fn frequency_response(&self, freqs: &[f64]) -> Vec<f64> {
        freqs
            .iter()
            .map(|&f| {
                let mut response = 0.0;
                for mode in &self.modes {
                    let diff = f - mode.frequency;
                    let bandwidth = 5.0; // Hz
                    response += 1.0 / (1.0 + (diff / bandwidth).powi(2));
                }
                response
            })
            .collect()
    }

    pub fn is_dead(&self) -> bool {
        self.rt60 < 0.3
    }

    pub fn is_live(&self) -> bool {
        self.rt60 > 2.0
    }

    pub fn is_balanced(&self) -> bool {
        self.rt60 > 0.8 && self.rt60 < 1.5
    }

    /// Frequencies where modes cluster too close (within threshold Hz)
    pub fn problem_frequencies(&self, threshold: f64) -> Vec<f64> {
        let mut problems = Vec::new();
        let sorted: Vec<&RoomMode> = {
            let mut m: Vec<&RoomMode> = self.modes.iter().collect();
            m.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
            m
        };
        for window in sorted.windows(2) {
            if (window[1].frequency - window[0].frequency).abs() < threshold {
                problems.push((window[0].frequency + window[1].frequency) / 2.0);
            }
        }
        problems.dedup_by(|a, b| (*a - *b).abs() < threshold);
        problems
    }
}

// ── SignalPath ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalPath {
    pub source: (f64, f64, f64),
    pub listener: (f64, f64, f64),
}

impl SignalPath {
    pub fn direct_distance(&self) -> f64 {
        let dx = self.listener.0 - self.source.0;
        let dy = self.listener.1 - self.source.1;
        let dz = self.listener.2 - self.source.2;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// Shortest first reflection over the 6 walls. NaN (not known) if the room
    /// is refused or the source or listener is outside it.
    pub fn first_reflection_distance(&self, room: &AcousticRoom) -> f64 {
        let inside = |p: (f64, f64, f64)| {
            let (w, d, h) = room.dimensions;
            (0.0..=w).contains(&p.0) && (0.0..=d).contains(&p.1) && (0.0..=h).contains(&p.2)
        };
        if room.check().is_err() || !inside(self.source) || !inside(self.listener) {
            return f64::NAN;
        }
        let (sx, sy, sz) = self.source;
        let (lx, ly, lz) = self.listener;
        let (w, d, h) = room.dimensions;
        // Image source method: reflect source across each wall
        let images = [
            (-sx, sy, sz),          // left wall x=0
            (2.0 * w - sx, sy, sz), // right wall x=w
            (sx, -sy, sz),          // front wall y=0
            (sx, 2.0 * d - sy, sz), // back wall y=d
            (sx, sy, -sz),          // floor z=0
            (sx, sy, 2.0 * h - sz), // ceiling z=h
        ];
        images
            .iter()
            .map(|&(ix, iy, iz)| {
                let dx = lx - ix;
                let dy = ly - iy;
                let dz = lz - iz;
                (dx * dx + dy * dy + dz * dz).sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    }

    pub fn delay_ms(&self, distance: f64, speed: f64) -> f64 {
        if speed <= 0.0 {
            return f64::INFINITY;
        }
        distance / speed * 1000.0
    }

    /// Inverse square law attenuation (relative to 1m reference).
    /// NaN (not known) for a distance that is not positive.
    pub fn attenuation(&self, distance: f64) -> f64 {
        if distance <= 0.0 {
            return f64::NAN;
        }
        1.0 / (distance * distance)
    }
}

// ── ImpulseResponse ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpulseResponse {
    pub samples: Vec<f64>,
    pub sample_rate: f64,
}

impl ImpulseResponse {
    pub fn direct_sound_idx(&self) -> usize {
        self.samples
            .iter()
            .position(|&s| s.abs() > 1e-10)
            .unwrap_or(self.samples.len())
    }

    pub fn energy(&self) -> f64 {
        self.samples.iter().map(|s| s * s).sum()
    }

    /// DFT magnitudes divided by the length, bins `0..=n/2`; bin `k` is
    /// `k * sample_rate / n` Hz. Takes time proportional to n squared.
    pub fn frequency_spectrum(&self) -> Vec<f64> {
        let n = self.samples.len();
        if n == 0 {
            return Vec::new();
        }
        let mut spectrum = Vec::with_capacity(n / 2 + 1);
        for k in 0..=n / 2 {
            let mut re = 0.0;
            let mut im = 0.0;
            for (t, s) in self.samples.iter().enumerate() {
                let angle = -2.0 * std::f64::consts::PI * k as f64 * t as f64 / n as f64;
                re += s * angle.cos();
                im += s * angle.sin();
            }
            spectrum.push((re * re + im * im).sqrt() / n as f64);
        }
        spectrum
    }

    /// Whether every sample before index `emitted_at`, when the source started,
    /// is silent. False if the recording is shorter than that.
    pub fn is_causal(&self, emitted_at: usize) -> bool {
        self.samples
            .get(..emitted_at)
            .is_some_and(|early| early.iter().all(|s| s.abs() <= 1e-10))
    }
}

// ── AcousticAnalysis ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcousticAnalysis {
    pub room_id: String,
    pub rt60: f64,
    pub mode_count: usize,
    pub schroeder_freq: f64,
    pub is_dead: bool,
    pub is_live: bool,
    pub is_balanced: bool,
    pub problem_frequencies: Vec<f64>,
}

impl AcousticAnalysis {
    pub fn summary(&self) -> String {
        let character = if self.is_dead {
            "dead (dry)"
        } else if self.is_live {
            "live (reverberant)"
        } else if self.is_balanced {
            "balanced"
        } else {
            "moderate"
        };
        format!(
            "Room \"{}\": RT60={:.3}s, {} modes below Schröder freq ({:.1} Hz), character: {}. {} problem frequencies detected.",
            self.room_id,
            self.rt60,
            self.mode_count,
            self.schroeder_freq,
            character,
            self.problem_frequencies.len()
        )
    }
}

// ── AcousticDiff ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcousticDiff {
    pub rt60_diff: f64,
    pub mode_count_diff: i32,
    /// The larger of the two mode counts.
    pub mode_count_max: usize,
    pub volume_ratio: f64,
}

impl AcousticDiff {
    /// RT60 within 0.3 s and mode counts within 20 % of the larger one.
    pub fn is_similar(&self) -> bool {
        self.rt60_diff.abs() < 0.3
            && self.mode_count_diff.unsigned_abs() as f64 <= 0.2 * self.mode_count_max as f64
    }
}

// ── RoomAcousticsEngine ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomAcousticsEngine {
    pub room: AcousticRoom,
    pub reverb: Reverb,
    pub standing: StandingWave,
}

impl RoomAcousticsEngine {
    pub fn new(room: AcousticRoom) -> Self {
        let reverb = Reverb { room: room.clone() };
        let standing = StandingWave { room: room.clone() };
        Self {
            room,
            reverb,
            standing,
        }
    }

    /// Analyse the room. `mode_count` counts the modes up to the Schroeder
    /// frequency; problem frequencies are searched up to that or 100 Hz,
    /// whichever is higher.
    pub fn full_analysis(&self) -> Result<AcousticAnalysis, String> {
        self.room.check()?;
        let reverb = Reverb {
            room: self.room.clone(),
        };
        let standing = StandingWave {
            room: self.room.clone(),
        };
        let rt60 = reverb.rt60();
        let schroeder = standing.schroeder_frequency();
        let modes = standing.all_modes(schroeder.max(100.0))?;
        let mode_count = modes.iter().filter(|m| m.frequency <= schroeder).count();
        let profile = ResonanceProfile {
            modes,
            rt60,
            schroeder_freq: schroeder,
        };
        Ok(AcousticAnalysis {
            room_id: self.room.id.clone(),
            rt60,
            mode_count,
            schroeder_freq: schroeder,
            is_dead: profile.is_dead(),
            is_live: profile.is_live(),
            is_balanced: profile.is_balanced(),
            problem_frequencies: profile.problem_frequencies(10.0),
        })
    }

    /// Compare two rooms, counting modes up to 500 Hz.
    pub fn compare(&self, other: &RoomAcousticsEngine) -> Result<AcousticDiff, String> {
        let self_modes = self.standing.all_modes(500.0)?.len();
        let other_modes = other.standing.all_modes(500.0)?.len();
        Ok(AcousticDiff {
            rt60_diff: self.reverb.rt60() - other.reverb.rt60(),
            mode_count_diff: self_modes as i32 - other_modes as i32,
            mode_count_max: self_modes.max(other_modes),
            volume_ratio: self.room.volume() / other.room.volume(),
        })
    }
}

// main is in src/main.rs
