use std::{
    io::{Cursor, Write as _},
    num::NonZero,
};

use crate::asyncs::Async;

use super::resample::{PcmEncoder, PcmOptions};

pub(crate) const WAV_PREFIX_LEN: usize = 44;

impl PcmOptions {
    pub(crate) async fn to_wav<A: Async>(
        self,
        mut wave: Vec<f32>,
        sampling_rate: NonZero<u32>,
    ) -> Vec<u8> {
        A::unblock(move || {
            let mut encoder = PcmEncoder::<A>::new(self, sampling_rate, wave.len());
            let mut wav = Vec::with_capacity(WAV_PREFIX_LEN + encoder.pcm_len());
            wav.extend_from_slice(&encoder.wav_header());
            encoder.append_pcm(&mut wave, true, &mut wav);
            wav
        })
        .await
    }
}

impl<A: Async> PcmEncoder<A> {
    pub(crate) fn wav_header(&self) -> [u8; WAV_PREFIX_LEN] {
        s16le_wav_prefix(
            self.pcm_len(),
            self.options.output_sampling_rate.get(),
            self.options.output_stereo,
        )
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
