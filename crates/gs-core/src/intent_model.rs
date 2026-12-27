//! Session-split L2-regularized logistic regression classifier for gesture intent.

use crate::intent::{IntentFeatures, IntentLabel, IntentSample};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// Locally trained L2-regularized logistic regression classifier for gesture vs scroll intent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntentModel {
    /// Feature schema version (`1`).
    pub feature_version: i32,
    /// Finger counts meeting training & validation thresholds.
    pub supported_contacts: Vec<usize>,
    /// Learned feature weights.
    pub weights: Vec<f32>,
    /// Learned bias term.
    pub bias: f32,
    /// Per-feature mean used for z-score normalization.
    pub mean: Vec<f32>,
    /// Per-feature standard deviation (`>= 0.03`).
    pub scale: Vec<f32>,
    /// Training session IDs.
    pub training_sessions: Vec<String>,
    /// Held-out validation session IDs.
    pub validation_sessions: Vec<String>,
    /// Held-out scroll count.
    pub validation_scrolls: usize,
    /// Held-out gesture count.
    pub validation_gestures: usize,
    /// Scrolls falsely classified as gestures (`>= 0.85`).
    pub false_activations: usize,
    /// Gestures missed (`< 0.85`).
    pub missed_gestures: usize,
}

impl IntentModel {
    /// Validates structural and numerical invariants of the trained model.
    pub fn validate(&self) -> Result<(), String> {
        let valid = self.feature_version == IntentFeatures::VERSION
            && self.weights.len() == IntentFeatures::COUNT
            && self.mean.len() == IntentFeatures::COUNT
            && self.scale.len() == IntentFeatures::COUNT
            && self.bias.is_finite()
            && self
                .weights
                .iter()
                .chain(&self.mean)
                .chain(&self.scale)
                .all(|v| v.is_finite())
            && self.scale.iter().all(|&s| s > 0.0);
        if valid {
            Ok(())
        } else {
            Err("Incompatible or corrupt intent model.".into())
        }
    }

    /// Computes logistic gesture probability in `[0.0, 1.0]`.
    pub fn score(&self, values: &[f32; IntentFeatures::COUNT]) -> Result<f32, String> {
        self.validate()?;
        if values.iter().any(|v| !v.is_finite()) {
            return Err("Invalid feature vector.".into());
        }
        let mut z = f64::from(self.bias);
        for i in 0..IntentFeatures::COUNT {
            z += f64::from(self.weights[i])
                * (f64::from(values[i] - self.mean[i]) / f64::from(self.scale[i]));
        }
        Ok((1.0 / (1.0 + (-z.clamp(-80.0, 80.0)).exp())) as f32)
    }

    /// Trains an [`IntentModel`] using deterministic SHA-256 session holdout splits.
    pub fn train(source: &[IntentSample]) -> Result<Self, String> {
        let mut dedup: HashMap<&str, &IntentSample> = HashMap::new();
        for s in source {
            if matches!(s.label, IntentLabel::Scroll | IntentLabel::Gesture) {
                dedup.insert(s.id.as_str(), s);
            }
        }
        let samples: Vec<&IntentSample> = dedup.into_values().collect();
        if samples.iter().any(|s| s.session.trim().is_empty()) {
            return Err("Samples must belong to recording sessions.".into());
        }
        for label in [IntentLabel::Scroll, IntentLabel::Gesture] {
            let count = samples.iter().filter(|s| s.label == label).count();
            let sess: HashSet<&str> = samples
                .iter()
                .filter(|s| s.label == label)
                .map(|s| s.session.as_str())
                .collect();
            if count < 40 || sess.len() < 4 {
                return Err("Need >= 40 samples across >= 4 independent sessions per label.".into());
            }
        }

        let mut sessions: Vec<&str> = samples.iter().map(|s| s.session.as_str()).collect();
        sessions.sort_unstable();
        sessions.dedup();
        sessions.sort_by_key(|s| hex::encode(Sha256::digest(s.as_bytes())));

        let mut held_out: HashSet<&str> = HashSet::new();
        for label in [IntentLabel::Scroll, IntentLabel::Gesture] {
            for &sess in &sessions {
                if !samples.iter().any(|s| s.session == sess && s.label == label) {
                    continue;
                }
                let held_count = samples
                    .iter()
                    .filter(|s| held_out.contains(s.session.as_str()) && s.label == label)
                    .count();
                if held_count >= 10 {
                    break;
                }
                held_out.insert(sess);
            }
        }

        let train: Vec<&IntentSample> = samples
            .iter()
            .copied()
            .filter(|s| !held_out.contains(s.session.as_str()))
            .collect();
        let validation: Vec<&IntentSample> = samples
            .iter()
            .copied()
            .filter(|s| held_out.contains(s.session.as_str()))
            .collect();

        if train.iter().filter(|s| s.label == IntentLabel::Scroll).count() < 20
            || train.iter().filter(|s| s.label == IntentLabel::Gesture).count() < 20
        {
            return Err("Insufficient training samples after session holdout split.".into());
        }

        let mut feats = Vec::with_capacity(train.len());
        for s in &train {
            feats.push(IntentFeatures::extract(s)?);
        }

        let n_train = train.len() as f64;
        let mut mean = vec![0.0_f32; IntentFeatures::COUNT];
        let mut scale = vec![0.0_f32; IntentFeatures::COUNT];
        for j in 0..IntentFeatures::COUNT {
            let m = feats.iter().map(|v| f64::from(v[j])).sum::<f64>() / n_train;
            let var = feats
                .iter()
                .map(|v| (f64::from(v[j]) - m).powi(2))
                .sum::<f64>()
                / n_train;
            mean[j] = m as f32;
            scale[j] = var.sqrt().max(0.03) as f32;
        }

        let positives = train
            .iter()
            .filter(|s| s.label == IntentLabel::Gesture)
            .count() as f64;
        let negatives = (train.len() as f64 - positives).max(1.0);
        let w_pos = n_train / (2.0 * positives.max(1.0));
        let w_neg = n_train / (2.0 * negatives);

        // Pre-normalize feature matrix and sample weights once instead of 1000x inside epochs.
        let mut norm_flat = vec![0.0_f64; train.len() * IntentFeatures::COUNT];
        let mut sample_meta: Vec<(bool, f64)> = Vec::with_capacity(train.len());
        for (i, sample) in train.iter().enumerate() {
            let row = &mut norm_flat[i * IntentFeatures::COUNT..(i + 1) * IntentFeatures::COUNT];
            for j in 0..IntentFeatures::COUNT {
                row[j] = f64::from(feats[i][j] - mean[j]) / f64::from(scale[j]);
            }
            let is_pos = sample.label == IntentLabel::Gesture;
            sample_meta.push((is_pos, if is_pos { w_pos } else { w_neg }));
        }

        let mut weights = vec![0.0_f32; IntentFeatures::COUNT];
        let mut w_f64 = [0.0_f64; IntentFeatures::COUNT];
        let mut bias = 0.0_f32;

        for _epoch in 0..1000 {
            let mut grad = [0.0_f64; IntentFeatures::COUNT];
            let mut bias_grad = 0.0_f64;
            for (i, &(is_pos, w)) in sample_meta.iter().enumerate() {
                let row = &norm_flat[i * IntentFeatures::COUNT..(i + 1) * IntentFeatures::COUNT];
                let mut z = f64::from(bias);
                for j in 0..IntentFeatures::COUNT {
                    z += w_f64[j] * row[j];
                }
                let pred = 1.0 / (1.0 + (-z.clamp(-80.0, 80.0)).exp());
                let err = (pred - if is_pos { 1.0 } else { 0.0 }) * w;
                bias_grad += err;
                for j in 0..IntentFeatures::COUNT {
                    grad[j] += err * row[j];
                }
            }
            for j in 0..IntentFeatures::COUNT {
                weights[j] -= (0.08 * (grad[j] / n_train + 0.005 * f64::from(weights[j]))) as f32;
                w_f64[j] = f64::from(weights[j]);
            }
            bias -= (0.08 * bias_grad / n_train) as f32;
        }

        let mut model = Self {
            feature_version: IntentFeatures::VERSION,
            supported_contacts: (1..=4)
                .filter(|&cnt| {
                    [IntentLabel::Scroll, IntentLabel::Gesture].iter().all(|&lbl| {
                        let tot = samples
                            .iter()
                            .filter(|s| s.label == lbl && s.frames.first().is_some_and(|f| f.points.len() == cnt))
                            .count();
                        let tr = train
                            .iter()
                            .filter(|s| s.label == lbl && s.frames.first().is_some_and(|f| f.points.len() == cnt))
                            .count();
                        let val = validation
                            .iter()
                            .filter(|s| s.label == lbl && s.frames.first().is_some_and(|f| f.points.len() == cnt))
                            .count();
                        tot >= 40 && tr >= 20 && val >= 10
                    })
                })
                .collect(),
            weights,
            bias,
            mean,
            scale,
            training_sessions: train.iter().map(|s| s.session.clone()).collect(),
            validation_sessions: held_out.into_iter().map(str::to_string).collect(),
            validation_scrolls: 0,
            validation_gestures: 0,
            false_activations: 0,
            missed_gestures: 0,
        };

        for s in validation {
            let allow = model.score(&IntentFeatures::extract(s)?)? >= 0.85;
            if s.label == IntentLabel::Scroll {
                model.validation_scrolls += 1;
                if allow {
                    model.false_activations += 1;
                }
            } else {
                model.validation_gestures += 1;
                if !allow {
                    model.missed_gestures += 1;
                }
            }
        }
        Ok(model)
    }

    /// True if held-out validation meets the experimental protection gate.
    #[must_use]
    pub fn eligible_for_protection(&self) -> bool {
        self.validation_scrolls >= 10
            && self.validation_gestures >= 10
            && self.false_activations == 0
            && (self.missed_gestures as f64) / (self.validation_gestures as f64) <= 0.2
    }
}
