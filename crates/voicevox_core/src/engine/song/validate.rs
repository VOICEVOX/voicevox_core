use std::num::NonZero;

use arrayvec::ArrayVec;
use itertools::Itertools as _;
use tracing::warn;
use typeshare::U53;

use crate::{
    collections::{NonEmptyIterator, NonEmptyVec},
    error::{ErrorRepr, IncompatibleQueriesError, InvalidQueryError, InvalidQueryErrorSource},
};

use super::{
    super::{
        acoustic_feature_extractor::{NonPauBaseVowel, OptionalConsonant, PhonemeCode},
        validate::Validate as _,
    },
    queries::{FrameAudioQuery, FramePhoneme, Key, Note, NoteId, OptionalLyric, Score},
};

use self::note_seq::ValidatedNoteSeq;

// FIXME: Errorsの前者は`ErrorKind::InvalidQuery`であるはず
/// 与えられた[楽譜]と[歌唱音声合成用のクエリ]の組み合わせが、基本周波数と音量の生成に利用できるかどうかを確認する。
///
/// # Errors
///
/// 次のうちどれかを満たすなら[`ErrorKind::IncompatibleQueries`]を表わすエラーを返す。
///
/// - `score`が[不正]。
/// - `score`が表す音素ID列と、`frame_audio_query.phonemes`が表す音素ID列が等しくない。ただし異なる音素の表現が同一のIDを表すことがある。
///
/// # Warnings
///
/// 次の状態に対しては[`WARN`]レベルのログを出す。将来的にはエラーになる予定。
///
/// - `frame_audio_query`が[警告を出す]状態。
///
/// [楽譜]: Score
/// [歌唱音声合成用のクエリ]: FrameAudioQuery
/// [`ErrorKind::IncompatibleQueries`]: crate::ErrorKind::IncompatibleQueries
/// [不正]: Score::validate
/// [`WARN`]: tracing::Level::WARN
/// [警告を出す]: FrameAudioQuery::validate
#[cfg_attr(doc, doc(alias = "voicevox_ensure_compatible"))]
pub fn ensure_compatible(score: &Score, frame_audio_query: &FrameAudioQuery) -> crate::Result<()> {
    let ValidatedScore { notes } = score.try_into()?;
    frame_audio_query.validate();

    frame_phoneme_note_pairs(&frame_audio_query.phonemes, notes.as_ref())
        .map(|_| ())
        .map_err(|e @ IncompatibleQueriesError| ErrorRepr::IncompatibleQueries(e).into())
}

pub(crate) fn frame_phoneme_note_pairs<'a>(
    frame_phonemes: &'a [FramePhoneme],
    notes: &'a [ValidatedNote],
) -> Result<
    impl Iterator<Item = (&'a FramePhoneme, &'a ValidatedNote)> + Clone,
    IncompatibleQueriesError,
> {
    let phonemes_from_query = frame_phonemes
        .iter()
        .map(|p| (PhonemeCode::from(p.phoneme.clone()), p));

    let phonemes_from_score = notes
        .iter()
        .flat_map(|note| note.phonemes().into_iter().map(move |p| (p, note)));

    if !itertools::equal(
        phonemes_from_query.clone().map(|(p, _)| p),
        phonemes_from_score.clone().map(|(p, _)| p),
    ) {
        return Err(IncompatibleQueriesError);
    }

    Ok(itertools::zip_eq(
        phonemes_from_query.map(|(_, p)| p),
        phonemes_from_score.map(|(_, n)| n),
    ))
}

impl Score {
    /// この構造体が不正であるときエラーを返す。
    ///
    /// # Errors
    ///
    /// この構造体が不正であるとき[`ErrorKind::InvalidQuery`]を表わすエラーを返す。不正であるとは、以下のいずれかの条件を満たすことである。
    ///
    /// - [`notes`]の要素のうちいずれかが[不正]。
    /// - [`notes`]が空であるか、もしくは先頭が音符。
    ///
    /// [`ErrorKind::InvalidQuery`]: crate::ErrorKind::InvalidQuery
    /// [`notes`]: Self::notes
    /// [不正]: Note::validate
    #[cfg_attr(doc, doc(alias = "voicevox_score_validate"))]
    pub fn validate(&self) -> crate::Result<()> {
        ValidatedScore::try_from(self)
            .map(|_| ())
            .map_err(Into::into)
    }
}

impl Note {
    /// この構造体が不正であるときエラーを返す。
    ///
    /// # Errors
    ///
    /// この構造体が不正であるとき[`ErrorKind::InvalidQuery`]を表わすエラーを返す。不正であるとは、以下のいずれかの条件を満たすことである。
    ///
    /// - [`key`]が`None`かつ[`lyric`]が[`PAU`]以外。
    /// - [`key`]が`Some(_)`かつ[`lyric`]が[`PAU`]。
    ///
    /// [`ErrorKind::InvalidQuery`]: crate::ErrorKind::InvalidQuery
    /// [`key`]: Self::key
    /// [`lyric`]: Self::lyric
    /// [`PAU`]: OptionalLyric::PAU
    #[cfg_attr(doc, doc(alias = "voicevox_note_validate"))]
    pub fn validate(&self) -> crate::Result<()> {
        ValidatedNote::try_from(self)
            .map(|_| ())
            .map_err(Into::into)
    }
}

impl FrameAudioQuery {
    pub(crate) fn total_frame_length(&self) -> usize {
        // FIXME: 合計するときも`saturating_add`すべきでは？
        self.phonemes
            .iter()
            .map(|&FramePhoneme { frame_length, .. }| {
                typeshare::usize_from_u53_saturated(frame_length)
            })
            .sum()
    }

    /// 次の状態に対して[`WARN`]レベルのログを出す。
    ///
    /// - [`tension`]の長さが[`FramePhoneme::frame_length`]の合計と異なる。
    ///
    /// 次の破壊的変更リリースからエラーになる予定。
    ///
    /// [`WARN`]: tracing::Level::WARN
    /// [`tension`]: Self::tension
    #[cfg_attr(doc, doc(alias = "voicevox_frame_audio_query_validate"))]
    pub fn validate(&self) {
        let expected = self.total_frame_length();
        let actual = self.tension.len();
        if actual != expected {
            warn!(
                "length of `tension` should equal the total frame length: \
                 expected {expected}, got {actual}. This will be an error in the next breaking release"
            );
        }
    }

    pub(crate) fn warn_for_duplicate_seeds(&self) {
        let duplicates = self
            .phonemes
            .iter()
            .filter_map(|p| Some(p.seeding?.seed))
            .duplicates()
            .sorted_unstable()
            .collect::<Vec<_>>();
        if !duplicates.is_empty() {
            warn!(
                "同じ楽譜内で指定されたシード値が重複しています。シード値は {duplicates:?} です。"
            );
        }
    }

    pub(crate) fn warn_for_f0_len(&self) {
        let expected = self.total_frame_length();
        let actual = self.f0.len();
        if actual != expected {
            warn!(
                "length of `f0` should equal the total frame length: \
                 expected {expected}, got {actual}. the inference will fail"
            );
        }
    }

    pub(crate) fn warn_for_volume_len(&self) {
        let expected = self.total_frame_length();
        let actual = self.volume.len();
        if actual != expected {
            warn!(
                "length of `volume` should equal the total frame length: \
                 expected {expected}, got {actual}. the inference will fail"
            );
        }
    }
}

pub(crate) struct ValidatedScore {
    pub(crate) notes: ValidatedNoteSeq,
}

impl TryFrom<&'_ Score> for ValidatedScore {
    type Error = InvalidQueryError;

    fn try_from(score: &'_ Score) -> Result<Self, Self::Error> {
        let notes = (&*score.notes)
            .try_into()
            .map_err(|source| InvalidQueryError {
                what: Score::NAME,
                value: None,
                source: Some(InvalidQueryErrorSource::InvalidFields {
                    fields: "`notes`".to_owned(),
                    source: Box::new(source),
                }),
            })?;
        Ok(Self { notes })
    }
}

impl ValidatedNoteSeq {
    pub(crate) fn len(&self) -> NonZero<usize> {
        AsRef::<NonEmptyVec<_>>::as_ref(self).len()
    }

    pub(crate) fn iter(&self) -> impl NonEmptyIterator<Item = &ValidatedNote> {
        AsRef::<NonEmptyVec<_>>::as_ref(self).iter()
    }
}

impl<'a> TryFrom<&'a [Note]> for ValidatedNoteSeq {
    type Error = InvalidQueryError;

    fn try_from(notes: &'a [Note]) -> Result<Self, Self::Error> {
        let notes = notes
            .iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()?;

        NonEmptyVec::new(notes)
            .and_then(Into::into)
            .ok_or_else(|| InvalidQueryError {
                what: "ノート列",
                value: None,
                source: Some(InvalidQueryErrorSource::InitialNoteMustBePau),
            })
    }
}

impl AsRef<[ValidatedNote]> for ValidatedNoteSeq {
    fn as_ref(&self) -> &[ValidatedNote] {
        AsRef::<NonEmptyVec<_>>::as_ref(self).as_ref()
    }
}

pub(crate) struct ValidatedNote {
    pub(super) id: Option<NoteId>,
    pub(crate) pau_or_key_and_lyric: PauOrKeyAndLyric,
    pub(crate) frame_length: U53,
}

impl ValidatedNote {
    fn phonemes(&self) -> ArrayVec<PhonemeCode, 2> {
        match self.pau_or_key_and_lyric {
            PauOrKeyAndLyric::Pau => [PhonemeCode::MorablePau].into_iter().collect(),
            // TODO: Rust 1.91以降なら`std::iter::chain`がある
            PauOrKeyAndLyric::KeyAndLyric {
                lyric:
                    Lyric {
                        phonemes: [(consonant, vowel)],
                        ..
                    },
                ..
            } => itertools::chain(Option::from(consonant), [vowel.into()]).collect(),
        }
    }
}

impl TryFrom<&'_ Note> for ValidatedNote {
    type Error = InvalidQueryError;

    fn try_from(note: &'_ Note) -> Result<Self, Self::Error> {
        let Note {
            id,
            key,
            lyric,
            frame_length,
        } = note;

        let pau_or_key_and_lyric = PauOrKeyAndLyric::new(*key, lyric)?;

        Ok(Self {
            id: id.clone(),
            pau_or_key_and_lyric,
            frame_length: *frame_length,
        })
    }
}

#[derive(PartialEq)]
pub(crate) enum PauOrKeyAndLyric {
    Pau,
    KeyAndLyric { key: Key, lyric: Lyric },
}

impl PauOrKeyAndLyric {
    fn new(key: Option<Key>, lyric: &OptionalLyric) -> Result<Self, InvalidQueryError> {
        match (key, &**lyric.phonemes()) {
            (None, []) => Ok(Self::Pau),
            (Some(key), &[mora]) => Ok(Self::KeyAndLyric {
                key,
                lyric: Lyric { phonemes: [mora] },
            }),
            (Some(_), []) => Err(InvalidQueryError {
                what: Note::NAME,
                value: None,
                source: Some(InvalidQueryErrorSource::UnnecessaryKeyForPau),
            }),
            (None, [_]) => Err(InvalidQueryError {
                what: Note::NAME,
                value: None,
                source: Some(InvalidQueryErrorSource::MissingKeyForNonPau),
            }),
            (_, [_, ..]) => unreachable!("the lyric should consist of at most one mora"),
        }
    }

    pub(crate) fn has_consonant(&self) -> bool {
        !matches!(
            self,
            Self::Pau
                | Self::KeyAndLyric {
                    lyric: Lyric {
                        phonemes: [(OptionalConsonant::None, _)],
                    },
                    ..
                }
        )
    }
}

#[derive(PartialEq)]
pub(crate) struct Lyric {
    pub(super) phonemes: [(OptionalConsonant, NonPauBaseVowel); 1],
}

pub(crate) mod note_seq {
    use derive_more::{AsRef, IntoIterator};

    use crate::collections::NonEmptyVec;

    use super::{PauOrKeyAndLyric, ValidatedNote};

    #[derive(AsRef, IntoIterator)]
    #[into_iterator(ref)]
    pub(crate) struct ValidatedNoteSeq(
        /// # Invariant
        ///
        /// The first note must be pau.
        NonEmptyVec<ValidatedNote>,
    );

    impl From<NonEmptyVec<ValidatedNote>> for Option<ValidatedNoteSeq> {
        fn from(notes: NonEmptyVec<ValidatedNote>) -> Self {
            (notes.first().pau_or_key_and_lyric == PauOrKeyAndLyric::Pau)
                .then_some(ValidatedNoteSeq(notes))
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        error::{ErrorRepr, InvalidQueryError, InvalidQueryErrorSource},
        numerics::positive_finite_f32,
    };

    use super::super::{
        super::validate::Validate as _,
        queries::{FrameAudioQuery, FramePhoneme, Note, Score},
    };

    // TODO: トークの方と一緒に、`validated`に関するテストを書く

    #[test]
    fn ensure_compatible_works() {
        super::ensure_compatible(
            &score([
                note(None, ""),
                note(Some(0), "ド"),
                note(Some(0), "レ"),
                note(Some(0), "ミ"),
                note(None, ""),
            ]),
            &frame_audio_query([
                frame_phoneme("pau"),
                frame_phoneme("d"),
                frame_phoneme("o"),
                frame_phoneme("r"),
                frame_phoneme("e"),
                frame_phoneme("m"),
                frame_phoneme("i"),
                frame_phoneme("pau"),
            ]),
        )
        .unwrap();

        let err = super::ensure_compatible(
            &score([note(None, ""), note(Some(0), "ア")]),
            &frame_audio_query([frame_phoneme("pau"), frame_phoneme("i")]),
        )
        .unwrap_err();
        // TODO: MSRVが1.96.0になったら`assert_matches!`を使う
        assert!(matches!(
            err,
            crate::Error(ErrorRepr::IncompatibleQueries(_)),
        ));

        let err = super::ensure_compatible(
            &score([note(Some(0), "")]),
            &frame_audio_query([frame_phoneme("pau")]),
        )
        .unwrap_err();
        // TODO: MSRVが1.96.0になったら`assert_matches!`を使う
        assert!(matches!(
            err,
            crate::Error(ErrorRepr::InvalidQuery(InvalidQueryError {
                what: Score::NAME,
                value: None,
                source: Some(InvalidQueryErrorSource::InvalidFields { .. }),
            }))
        ));

        fn score<const N: usize>(notes: [Note; N]) -> Score {
            Score {
                notes: notes.into(),
            }
        }

        fn note(key: Option<u8>, lyric: &str) -> Note {
            Note {
                id: None,
                key: key.map(|key| key.try_into().unwrap()),
                lyric: lyric.parse().unwrap(),
                frame_length: 1u8.into(),
            }
        }

        fn frame_audio_query<const N: usize>(phonemes: [FramePhoneme; N]) -> FrameAudioQuery {
            FrameAudioQuery {
                f0: [].into(),
                tension: vec![typed_floats::tf32::ZERO.into(); N],
                volume: [].into(),
                phonemes: phonemes.into(),
                volume_scale: positive_finite_f32!(1.),
                output_sampling_rate: Default::default(),
                output_stereo: true,
            }
        }

        fn frame_phoneme(phoneme: &str) -> FramePhoneme {
            FramePhoneme {
                phoneme: phoneme.parse().unwrap(),
                frame_length: 1u8.into(),
                note_id: None,
                seeding: None,
            }
        }
    }
}
