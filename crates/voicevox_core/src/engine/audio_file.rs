use std::{
    io::{Cursor, Write as _},
    num::NonZero,
};

use rubato::{
    FixedAsync, Resampler as _, Resizable as _, SincInterpolationParameters,
    audioadapter_buffers::direct::InterleavedSlice,
};
use typed_floats::PositiveFinite;

use crate::FrameAudioQuery;

use super::talk::ValidatedAudioQuery;

pub(crate) const WAV_PREFIX_LEN: usize = 44;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct PcmOptions {
    volume_scale: PositiveFinite<f32>,
    pub(crate) output_sampling_rate: NonZero<u32>,
    output_stereo: bool,
}

impl PcmOptions {
    #[cfg(test)]
    pub(crate) const DUMMY: Self = Self {
        volume_scale: typed_floats::tf32::ZERO,
        output_sampling_rate: crate::frame::DEFAULT_SAMPLING_RATE,
        output_stereo: false,
    };

    pub(crate) fn to_wav(self, wave: &mut [f32], sampling_rate: NonZero<u32>) -> Vec<u8> {
        let mut encoder = PcmEncoder::new(self, sampling_rate, wave.len());
        let mut wav = Vec::with_capacity(WAV_PREFIX_LEN + encoder.pcm_len());
        wav.extend_from_slice(&encoder.wav_header());
        encoder.append_pcm(wave, true, &mut wav);
        wav
    }

    fn bytes_per_sample(self) -> usize {
        size_of::<i16>() * if self.output_stereo { 2 } else { 1 }
    }
}

/// モノラル波形を区間ごとに受け取り、連続した16bit PCMに変換する。
pub(crate) struct PcmEncoder {
    options: PcmOptions,
    output_len: usize,
    resampler: Option<Box<Resampler>>,
}

impl PcmEncoder {
    pub(crate) fn new(options: PcmOptions, sampling_rate: NonZero<u32>, wave_len: usize) -> Self {
        let input = sampling_rate.get();
        let output = options.output_sampling_rate.get();
        // ENGINEと同様、区間ごとの丸め誤差が累積しないように全体で一度だけ四捨五入する。
        let output_len = ((wave_len as u128 * u128::from(output) + u128::from(input / 2))
            / u128::from(input)) as usize;
        let resampler = (input != output && output_len != 0).then(|| {
            Box::new(Resampler::new(
                f64::from(output) / f64::from(input),
                output_len,
            ))
        });
        Self {
            options,
            output_len,
            resampler,
        }
    }

    pub(crate) fn wav_header(&self) -> [u8; WAV_PREFIX_LEN] {
        s16le_wav_prefix(
            self.pcm_len(),
            self.options.output_sampling_rate.get(),
            self.options.output_stereo,
        )
    }

    fn pcm_len(&self) -> usize {
        self.output_len * self.options.bytes_per_sample()
    }

    pub(crate) fn encode(&mut self, wave: &mut [f32], last: bool) -> Vec<u8> {
        let capacity = match &self.resampler {
            None => wave.len(),
            Some(r) if last => r.remaining,
            Some(r) => (wave.len() as f64 * r.inner.resample_ratio()).ceil() as usize,
        };
        let mut pcm = Vec::with_capacity(capacity * self.options.bytes_per_sample());
        self.append_pcm(wave, last, &mut pcm);
        pcm
    }

    fn append_pcm(&mut self, wave: &mut [f32], last: bool, pcm: &mut Vec<u8>) {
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
        if let Some(resampler) = &mut self.resampler {
            resampler.process(wave, last, write);
        } else {
            write(wave);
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
        // 入力の区間長によらず同じフィルタと位相を使い続ける。
        let inner = rubato::Async::new_sinc(
            ratio,
            1.,
            &SincInterpolationParameters::default(),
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

/// 16bit PCMのバイト長に対応したWAVファイルの先頭部分を作成する。
fn s16le_wav_prefix(
    pcm_length: usize,
    sampling_rate: u32,
    is_stereo: bool,
) -> [u8; WAV_PREFIX_LEN] {
    let num_channels: u16 = if is_stereo { 2 } else { 1 };
    let bit_depth: u16 = 16;
    let block_size: u16 = bit_depth * num_channels / 8;

    let bytes_size = pcm_length as u32;
    let wave_size = WAV_PREFIX_LEN as u32 + bytes_size;

    // TODO: `Write`じゃなくて`itertools::chain!`とかでもよいはず
    let mut buf = [0; WAV_PREFIX_LEN];
    let mut cur = &mut buf[..];

    cur.write_all("RIFF".as_bytes()).unwrap();
    cur.write_all(&(wave_size - 8).to_le_bytes()).unwrap();
    cur.write_all("WAVEfmt ".as_bytes()).unwrap();
    cur.write_all(&16_u32.to_le_bytes()).unwrap(); // fmt header length
    cur.write_all(&1_u16.to_le_bytes()).unwrap(); // linear PCM
    cur.write_all(&num_channels.to_le_bytes()).unwrap();
    cur.write_all(&sampling_rate.to_le_bytes()).unwrap();

    let block_rate = sampling_rate * block_size as u32;

    cur.write_all(&block_rate.to_le_bytes()).unwrap();
    cur.write_all(&block_size.to_le_bytes()).unwrap();
    cur.write_all(&bit_depth.to_le_bytes()).unwrap();
    cur.write_all("data".as_bytes()).unwrap();
    cur.write_all(&bytes_size.to_le_bytes()).unwrap();
    assert!(cur.is_empty());
    buf
}

/// 16bit PCMにヘッダを付加しWAVフォーマットのバイナリを生成する。
#[cfg_attr(doc, doc(alias = "voicevox_wav_from_s16le"))]
pub fn wav_from_s16le(pcm: &[u8], sampling_rate: u32, is_stereo: bool) -> Vec<u8> {
    let wave_size = pcm.len() + WAV_PREFIX_LEN;
    let buf: Vec<u8> = Vec::with_capacity(wave_size);
    let mut cur = Cursor::new(buf);

    cur.write_all(&s16le_wav_prefix(pcm.len(), sampling_rate, is_stereo))
        .unwrap();
    cur.write_all(pcm).unwrap();
    cur.into_inner()
}

#[cfg(test)]
mod tests {
    use std::{f64::consts::TAU, io::Cursor, num::NonZero};

    use rstest::rstest;

    use super::{PcmEncoder, PcmOptions, WAV_PREFIX_LEN};
    use crate::{frame::DEFAULT_SAMPLING_RATE, numerics::positive_finite_f32};

    fn options(rate: u32, stereo: bool) -> PcmOptions {
        PcmOptions {
            volume_scale: positive_finite_f32!(0.5),
            output_sampling_rate: NonZero::new(rate).unwrap(),
            output_stereo: stereo,
        }
    }

    #[test]
    fn same_rate_preserves_pcm_conversion() {
        let mut wave = [-3., -1., 0., 1., 3.];
        let wav = options(24000, false).to_wav(&mut wave, DEFAULT_SAMPLING_RATE);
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
        let mut wave: Vec<_> = (0..17 * 256)
            .map(|i| (TAU * 1000. * i as f64 / 24000.).sin() as f32)
            .collect();
        let expected = options.to_wav(&mut wave.clone(), DEFAULT_SAMPLING_RATE);
        let mut encoder = PcmEncoder::new(options, DEFAULT_SAMPLING_RATE, wave.len());
        let mut wav = encoder.wav_header().to_vec();
        let mut segments = wave.chunks_mut(2 * 256);
        while let Some(segment) = segments.next() {
            let pcm = encoder.encode(segment, segments.len() == 0);
            assert!(!pcm.is_empty());
            wav.extend(pcm);
        }

        assert_eq!(wav, expected);
        let params = waveadapter::header::read_wav_header(Cursor::new(&wav)).unwrap();
        assert_eq!(params.fmt.sample_rate, rate);
        assert_eq!(params.fmt.channels, 2);
        assert_eq!(params.data_length, (samples * 4) as u64);
        let pcm = &wav[WAV_PREFIX_LEN..];
        assert_eq!(pcm.len(), samples * 4);
        assert!(pcm.chunks_exact(4).all(|pair| pair[..2] == pair[2..]));
        // 先頭・末尾の遅延や欠落、サンプルの単純な複製を検出する。
        let mono: Vec<_> = pcm
            .chunks_exact(4)
            .map(|p| i16::from_le_bytes([p[0], p[1]]))
            .collect();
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
        let mut wave: Vec<_> = (0..2048)
            .map(|i| (TAU * frequency * i as f64 / input as f64).sin() as f32)
            .collect();
        let wav = options(output, false).to_wav(&mut wave, NonZero::new(input).unwrap());
        let pcm = &wav[WAV_PREFIX_LEN..];
        assert_eq!(
            pcm.len(),
            (2048. * output as f64 / input as f64).round() as usize * 2
        );
        // フィルタの過渡応答がある両端を除いて確認する。
        assert!(
            pcm[512..pcm.len() - 512]
                .chunks_exact(2)
                .all(|s| i16::from_le_bytes(s.try_into().unwrap()).abs() < 10)
        );
    }

    #[test]
    fn short_and_empty_waves() {
        for (len, expected) in [(0, 0), (1, 1), (3, 2)] {
            let wav = options(12000, false).to_wav(&mut vec![1.; len], DEFAULT_SAMPLING_RATE);
            assert_eq!(wav.len(), WAV_PREFIX_LEN + expected * 2);
        }
    }
}
