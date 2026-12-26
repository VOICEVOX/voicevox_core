use std::{marker::PhantomData, num::NonZero};

use ndarray::Array1;
use rubato::{
    FixedAsync, Resampler as _, Resizable as _, SincInterpolationParameters, SincInterpolationType,
    WindowFunction, audioadapter_buffers::direct::InterleavedSlice,
};
use typed_floats::PositiveFinite;

use crate::{FrameAudioQuery, asyncs::Async};

use super::talk::ValidatedAudioQuery;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct PcmOptions {
    volume_scale: PositiveFinite<f32>,
    pub(super) output_sampling_rate: NonZero<u32>,
    pub(super) output_stereo: bool,
}

impl PcmOptions {
    #[cfg(test)]
    pub(crate) const DUMMY: Self = Self {
        volume_scale: typed_floats::tf32::ZERO,
        output_sampling_rate: crate::frame::DEFAULT_SAMPLING_RATE,
        output_stereo: false,
    };

    fn bytes_per_sample(self) -> usize {
        size_of::<i16>() * if self.output_stereo { 2 } else { 1 }
    }
}

/// モノラル波形を区間ごとに受け取り、連続した16bit PCMに変換する。
pub(crate) struct PcmEncoder<A> {
    pub(super) options: PcmOptions,
    output_len: usize,
    ratio: f64,
    resampler: Option<Box<Resampler>>,
    _marker: PhantomData<fn(A) -> A>,
}

impl<A: Async> PcmEncoder<A> {
    pub(crate) fn new(options: PcmOptions, sampling_rate: NonZero<u32>, wave_len: usize) -> Self {
        let input = sampling_rate.get();
        let output = options.output_sampling_rate.get();
        // ENGINEと同様、区間ごとの丸め誤差が累積しないように全体で一度だけ四捨五入する。
        let output_len = ((wave_len as u128 * u128::from(output) + u128::from(input / 2))
            / u128::from(input)) as usize;
        Self {
            options,
            output_len,
            ratio: f64::from(output) / f64::from(input),
            resampler: None,
            _marker: PhantomData,
        }
    }

    pub(super) fn pcm_len(&self) -> usize {
        self.output_len * self.options.bytes_per_sample()
    }

    pub(crate) async fn encode(mut self, mut wave: Array1<f32>, last: bool) -> (Self, Vec<u8>) {
        A::unblock(move || {
            let capacity = match &self.resampler {
                Some(r) if last => r.remaining,
                _ => (wave.len() as f64 * self.ratio).ceil() as usize,
            };
            let mut pcm = Vec::with_capacity(capacity * self.options.bytes_per_sample());
            self.append_pcm(wave.as_slice_mut().unwrap(), last, &mut pcm);
            (self, pcm)
        })
        .await
    }

    pub(super) fn append_pcm(&mut self, wave: &mut [f32], last: bool, pcm: &mut Vec<u8>) {
        if self.output_len == 0 {
            return;
        }
        let volume = self.options.volume_scale.get();
        if volume != 1. {
            for sample in &mut *wave {
                *sample *= volume;
            }
        }

        let mut write = |samples: &[f32]| {
            for &sample in samples {
                let data = (sample.clamp(-1., 1.) * i16::MAX as f32) as i16;
                let bytes = data.to_le_bytes();
                pcm.extend_from_slice(&bytes);
                if self.options.output_stereo {
                    pcm.extend_from_slice(&bytes);
                }
            }
        };
        if self.ratio == 1. {
            write(wave);
        } else {
            // フィルタの生成も最初の区間の `A::unblock` 内で行う。
            self.resampler
                .get_or_insert_with(|| Box::new(Resampler::new(self.ratio, self.output_len)))
                .process(wave, last, write);
        }
    }
}

struct Resampler {
    inner: rubato::Async<f32>,
    buffer: Vec<f32>,
    delay: usize,
    remaining: usize,
}

impl Resampler {
    const CHUNK_SIZE: usize = 256;

    fn new(ratio: f64, output_len: usize) -> Self {
        let sinc_params = {
            const BASE_SINC_LEN: f64 = 288.;
            const MAX_SINC_LEN: f64 = 2048.;
            let len = (BASE_SINC_LEN / ratio.min(1.)).min(MAX_SINC_LEN);

            SincInterpolationParameters {
                sinc_len: (len / 8.).round_ties_even() as usize * 8,
                f_cutoff: Some(0.95665),
                oversampling_factor: 64,
                interpolation: SincInterpolationType::Cubic,
                window: WindowFunction::BlackmanHarris2,
            }
        };

        // 入力の区間長によらず同じフィルタと位相を使い続ける。
        let inner = rubato::Async::new_sinc(
            ratio,
            1.,
            &sinc_params,
            Self::CHUNK_SIZE,
            1,
            FixedAsync::Input,
        )
        .expect("sampling rates and chunk size are positive");

        Self {
            buffer: vec![0.; inner.output_frames_max()],
            delay: inner.output_delay(),
            remaining: output_len,
            inner,
        }
    }

    fn process(&mut self, wave: &[f32], last: bool, mut write: impl FnMut(&[f32])) {
        let mut chunks = wave.chunks(Self::CHUNK_SIZE);
        while self.remaining > 0 {
            let chunk = match chunks.next() {
                Some(chunk) => chunk,
                // フィルタの遅延分を最後の区間で取り出す。
                None if last => &[0.; Self::CHUNK_SIZE],
                None => break,
            };
            if chunk.len() != self.inner.input_frames_next() {
                self.inner.set_chunk_size(chunk.len()).unwrap();
            }
            let input = InterleavedSlice::new(chunk, 1, chunk.len()).unwrap();
            let capacity = self.buffer.len();
            let mut output = InterleavedSlice::new_mut(&mut self.buffer, 1, capacity).unwrap();
            let (_, n) = self
                .inner
                .process_into_buffer(&input, &mut output, None)
                .unwrap();
            let skip = self.delay.min(n);
            self.delay -= skip;
            let len = self.remaining.min(n - skip);
            write(&self.buffer[skip..skip + len]);
            self.remaining -= len;
        }
    }
}

impl ValidatedAudioQuery<'_> {
    pub(crate) fn pcm_options(&self) -> PcmOptions {
        let Self {
            volume_scale,
            output_sampling_rate,
            output_stereo,
            ..
        } = *self;

        PcmOptions {
            volume_scale,
            output_sampling_rate: output_sampling_rate.get(),
            output_stereo,
        }
    }
}

impl FrameAudioQuery {
    pub(crate) fn pcm_options(&self) -> PcmOptions {
        let Self {
            volume_scale,
            output_sampling_rate,
            output_stereo,
            ..
        } = *self;

        PcmOptions {
            volume_scale,
            output_sampling_rate: output_sampling_rate.get(),
            output_stereo,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{f64::consts::TAU, io::Cursor, num::NonZero};

    use rstest::rstest;

    use super::{PcmEncoder, PcmOptions};
    use crate::{
        asyncs::{BlockingThreadPool, SingleTasked},
        engine::WAV_PREFIX_LEN,
        frame::DEFAULT_SAMPLING_RATE,
        future::FutureExt as _,
        numerics::positive_finite_f32,
    };

    fn options(rate: u32, stereo: bool) -> PcmOptions {
        PcmOptions {
            volume_scale: positive_finite_f32!(0.5),
            output_sampling_rate: NonZero::new(rate).unwrap(),
            output_stereo: stereo,
        }
    }

    #[test]
    fn same_rate_preserves_pcm_conversion() {
        let wave = vec![-3., -1., 0., 1., 3.];
        let wav = options(24000, false)
            .to_wav::<SingleTasked>(wave, DEFAULT_SAMPLING_RATE)
            .block_on();
        let expected = [-32767i16, -16383, 0, 16383, 32767].map(i16::to_le_bytes);
        assert_eq!(&wav[WAV_PREFIX_LEN..], expected.as_flattened());
    }

    #[rstest]
    #[case(12000, 2176)]
    #[case(16000, 2901)]
    #[case(44100, 7997)]
    #[case(48000, 8704)]
    fn resampling_across_segments(#[case] rate: u32, #[case] samples: usize) {
        let options = options(rate, true);
        let wave: Vec<_> = (0..17 * 256)
            .map(|i| (TAU * 1000. * i as f64 / 24000.).sin() as f32)
            .collect();
        let mut encoder =
            PcmEncoder::<BlockingThreadPool>::new(options, DEFAULT_SAMPLING_RATE, wave.len());
        let mut wav = encoder.wav_header().to_vec();
        let mut segments = wave.chunks(2 * 256);
        while let Some(segment) = segments.next() {
            let (next, pcm) = encoder
                .encode(ndarray::arr1(segment), segments.len() == 0)
                .block_on();
            encoder = next;
            assert!(!pcm.is_empty());
            wav.extend(pcm);
        }

        let expected = options
            .to_wav::<SingleTasked>(wave, DEFAULT_SAMPLING_RATE)
            .block_on();
        assert_eq!(wav, expected);
        let params = waveadapter::header::read_wav_header(Cursor::new(&wav)).unwrap();
        assert_eq!(params.fmt.sample_rate, rate);
        assert_eq!(params.fmt.channels, 2);
        assert_eq!(params.data_length, (samples * 4) as u64);
        let pcm = &wav[WAV_PREFIX_LEN..];
        assert_eq!(pcm.len(), samples * 4);
        let (stereo, _) = pcm.as_chunks::<4>();
        assert!(stereo.iter().all(|pair| pair[..2] == pair[2..]));
        // 先頭・末尾の遅延や欠落、サンプルの単純な複製を検出する。
        let mono = stereo
            .iter()
            .map(|p| i16::from_le_bytes([p[0], p[1]]))
            .collect::<Vec<_>>();
        assert!(mono[..32].iter().any(|v| v.abs() > 10000));
        assert!(mono[samples - 32..].iter().any(|v| v.abs() > 10000));
        assert!(mono.windows(2).filter(|pair| pair[0] == pair[1]).count() < samples / 10);
    }

    #[rstest]
    #[case(24000, 12000, 10000.)]
    #[case(24000, 16000, 10000.)]
    #[case(48000, 24000, 16000.)]
    fn downsampling_filters_out_high_frequencies(
        #[case] input: u32,
        #[case] output: u32,
        #[case] frequency: f64,
    ) {
        let wave: Vec<_> = (0..2048)
            .map(|i| (TAU * frequency * i as f64 / input as f64).sin() as f32)
            .collect();
        let wav = options(output, false)
            .to_wav::<SingleTasked>(wave, NonZero::new(input).unwrap())
            .block_on();
        let pcm = &wav[WAV_PREFIX_LEN..];
        assert_eq!(
            pcm.len(),
            (2048. * output as f64 / input as f64).round() as usize * 2
        );
        // フィルタの過渡応答がある両端を除いて確認する。
        let (samples, _) = pcm[512..pcm.len() - 512].as_chunks::<2>();
        assert!(samples.iter().all(|&s| i16::from_le_bytes(s).abs() < 10));
    }

    #[test]
    fn short_and_empty_waves() {
        for (len, expected) in [(0, 0), (1, 1), (3, 2)] {
            let wav = options(12000, false)
                .to_wav::<SingleTasked>(vec![1.; len], DEFAULT_SAMPLING_RATE)
                .block_on();
            assert_eq!(wav.len(), WAV_PREFIX_LEN + expected * 2);
        }
    }
}
