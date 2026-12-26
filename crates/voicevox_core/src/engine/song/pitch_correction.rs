//! ソングV2で推論した音高の平滑化とノートごとの補正。

use std::f64::consts::PI;

use crate::{FRAME_RATE, FramePhoneme};

use super::super::acoustic_feature_extractor::{MoraTail, PhonemeCode};

/// 音高（Hz）を5点のBlackman窓で平滑化する。範囲外は0とする。
pub(crate) fn smooth_pitch(f0s: &mut [f32]) {
    // 窓は [0, 0.34, 1, 0.34, 0] なので、前後1フレームずつを参照すればよい。
    const SUM: f32 = 0.34 + 1. + 0.34;
    const CENTER: f32 = 1. / SUM;
    const SIDE: f32 = 0.34 / SUM;

    let mut prev = 0.;
    for i in 0..f0s.len() {
        let current = f0s[i];
        let next = f0s.get(i + 1).copied().unwrap_or(0.);
        f0s[i] = prev * SIDE + current * CENTER + next * SIDE;
        prev = current;
    }
}

/// ノートごとに母音の音高から楽譜との差を求め、子音を含むノート全体を補正する。
pub(crate) fn correct_pitch(f0s: &mut [f32], phonemes: &[FramePhoneme], keys: &[i64]) {
    let differences = f0s
        .iter()
        .zip(keys)
        .map(|(&hz, &key)| {
            let note_number = if key >= 0 && hz > 0. {
                69. + 12. * (f64::from(hz) / 440.).log2()
            } else {
                0.
            };
            note_number - key as f64
        })
        .collect::<Vec<_>>();

    // 1ノートに1モーラなので、同じ音高が続いてもモーラ末尾で区切る。
    let mut correction = vec![0.; f0s.len()];
    let mut start = 0;
    let mut end = 0;
    for phoneme in phonemes {
        let len = typeshare::usize_from_u53_saturated(phoneme.frame_length);
        end += len;
        let Ok(tail) = MoraTail::try_from(PhonemeCode::from(phoneme.phoneme.clone())) else {
            continue;
        };
        if !matches!(tail, MoraTail::MorablePau | MoraTail::MorableCl) {
            let offset = note_pitch_correction(&differences[start..end], &f0s[start..end], len);
            correction[start..end].fill(offset);
        }
        start = end;
    }

    smooth_correction(&mut correction);
    for ((hz, &key), offset) in f0s.iter_mut().zip(keys).zip(correction) {
        if key >= 0 && *hz > 0. {
            *hz = (f64::from(*hz) * (offset / 12.).exp2()) as f32;
        }
    }
}

/// 半音単位の補正量。ノート中央に近く、楽譜とのずれが小さく、安定した母音を重くする。
fn note_pitch_correction(differences: &[f64], f0s: &[f32], vowel_length: usize) -> f64 {
    let len = differences.len();
    let mut weighted_sum = 0.;
    let mut weight_sum = 0.;
    for i in len - vowel_length..len {
        if f0s[i] <= 0. {
            continue;
        }
        let mut weight = tukey_weight(i, len) * (-0.5 * (differences[i] / 0.5).powi(2)).exp();
        if len >= 5 {
            weight /= (1. + 27. * cubic_residual(differences, i).abs()).min(15.);
        }
        weighted_sum += differences[i] * weight;
        weight_sum += weight;
    }
    if weight_sum == 0. {
        return 0.;
    }
    -weighted_sum / weight_sum
}

/// ノートの両端で重みが小さくなるTukey窓（α = 0.5）。
fn tukey_weight(i: usize, len: usize) -> f64 {
    if len < 2 {
        return 1.;
    }
    let distance = i.min(len - 1 - i);
    let phase = (4. * distance as f64 / (len - 1) as f64).min(1.);
    0.5 - 0.5 * (PI * phase).cos()
}

/// 5点を3次式で近似した残差。両端の2フレームずつには最初または最後の5点を使う。
fn cubic_residual(differences: &[f64], i: usize) -> f64 {
    // 残差は4階差分の係数ベクトル（二乗和70）への射影になる。
    const COEFFS: [f64; 5] = [1., -4., 6., -4., 1.];
    let start = i.saturating_sub(2).min(differences.len() - 5);
    let diff = COEFFS
        .iter()
        .zip(&differences[start..])
        .map(|(c, d)| c * d)
        .sum::<f64>();
    COEFFS[i - start] * diff / 70.
}

/// ノートごとの補正量を標準偏差30msのガウス窓で滑らかにつなぐ。
fn smooth_correction(correction: &mut [f64]) {
    let sigma = 0.030 * FRAME_RATE;
    let radius = (4. * sigma).round() as usize;
    let window = (0..=2 * radius)
        .map(|i| (-0.5 * (i.abs_diff(radius) as f64 / sigma).powi(2)).exp())
        .collect::<Vec<_>>();
    let sum = window.iter().sum::<f64>();

    // 端のフレームを含めて左右に折り返す。窓の半径より短い場合は繰り返し折り返す。
    let end = radius + correction.len();
    let mut padded = vec![0.; end + radius];
    padded[radius..end].copy_from_slice(correction);
    for i in 0..radius {
        padded[radius - 1 - i] = padded[radius + i];
        padded[end + i] = padded[end - 1 - i];
    }
    for (offset, frames) in correction.iter_mut().zip(padded.windows(window.len())) {
        *offset = frames.iter().zip(&window).map(|(x, w)| x * w).sum::<f64>() / sum;
    }
}

#[cfg(test)]
mod tests {
    use crate::FramePhoneme;

    #[test]
    fn smooth_pitch_uses_zero_padding() {
        // ENGINEのsmooth_pitchと同じ結果になることを確認する。
        let mut f0s = [220., 440., 110., 330., 550.];
        super::smooth_pitch(&mut f0s);
        assert_eq!(f0s, [220., 328.69046, 221.30951, 330., 394.16666]);

        let mut single = [440.];
        super::smooth_pitch(&mut single);
        assert_eq!(single, [261.90475]);
    }

    #[test]
    fn correct_pitch_uses_mora_boundaries_even_for_repeated_keys() {
        let mut f0s = [
            404., 421., 425., 444., 446., 458., 449., 446., 447., 431., 433., 436., 430., 432.,
            441., 441., 470., 472., 468., 453.,
        ];
        correct_pitch(
            &mut f0s,
            &[
                ("pau", 1, -1),
                ("k", 2, 69),
                ("a", 6, 69),
                ("N", 5, 69),
                ("cl", 2, 69),
                ("o", 3, 70),
                ("pau", 1, -1),
            ],
        );
        // ENGINEのcorrect_pitchによる補正結果。休符の音高は補正しない。
        let expected = [
            404., 415.7626, 419.42957, 437.96066, 439.97723, 452.29333, 444.38544, 442.87283,
            445.6477, 431.44647, 434.90305, 438.7841, 432.87048, 434.3205, 442.30377, 441.04675,
            468.8041, 469.83795, 465.2544, 453.,
        ];
        for (actual, expected) in f0s.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
        }
    }

    #[test]
    fn correct_pitch_reflects_short_sequences_at_both_ends() {
        let mut f0s = [440., 450., 433.];
        correct_pitch(&mut f0s, &[("pau", 1, -1), ("a", 1, 69), ("N", 1, 69)]);
        assert_eq!(f0s, [440., 449.03592, 432.11716]);
    }

    #[test]
    fn correct_pitch_leaves_zero_weight_notes_unchanged() {
        let mut f0s = [450., 450., 0., 430., 430.];
        correct_pitch(
            &mut f0s,
            &[
                ("pau", 0, -1),
                ("k", 2, 69),
                ("a", 0, 69),
                ("i", 1, 69),
                ("e", 2, 69),
            ],
        );
        assert_eq!(f0s, [450., 450., 0., 430., 430.]);
    }

    fn correct_pitch(f0s: &mut [f32], input: &[(&str, u32, i64)]) {
        let phonemes = input
            .iter()
            .map(|&(phoneme, len, _)| FramePhoneme {
                phoneme: phoneme.parse().unwrap(),
                frame_length: len.into(),
                note_id: None,
                seeding: None,
            })
            .collect::<Vec<_>>();
        let keys = input
            .iter()
            .flat_map(|&(_, len, key)| std::iter::repeat_n(key, len as usize))
            .collect::<Vec<_>>();
        super::correct_pitch(f0s, &phonemes, &keys);
    }
}
