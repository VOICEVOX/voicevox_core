//! テキスト関係やAudioQuery周り、またWAV出力に関する「エンジン」の領域。

mod acoustic_feature_extractor;
mod audio_file;
pub(crate) mod audio_length;
mod mora_mappings;
mod ndarray;
mod sampling_rate;
pub(crate) mod song;
pub(crate) mod talk;
pub(crate) mod validate;

pub(crate) use self::{
    acoustic_feature_extractor::PhonemeCode,
    audio_file::{PcmEncoder, PcmOptions, WAV_PREFIX_LEN},
    ndarray::IteratorExt,
};
pub use self::{
    acoustic_feature_extractor::{Consonant, NonConsonant, Phoneme, Sil},
    audio_file::wav_from_s16le,
    sampling_rate::SamplingRate,
};
