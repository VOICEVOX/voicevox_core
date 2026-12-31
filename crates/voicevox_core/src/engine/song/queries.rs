use std::{
    convert::{self, Infallible},
    fmt,
    str::FromStr,
    sync::Arc,
};

use derive_more::AsRef;
use duplicate::duplicate_item;
use num_traits::ToPrimitive as _;
use pastey::paste;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, Unexpected},
};
use typed_floats::{NonNaNFinite, PositiveFinite, tf32};
use typeshare::U53;

use crate::{
    SamplingRate,
    error::{InvalidQueryError, InvalidQueryErrorSource},
};

use super::super::Phoneme;

pub use self::{key::Key, optional_lyric::OptionalLyric};

/// 楽譜情報。
///
/// # Validation
///
/// この構造体は不正な状態を表現しうる。どのような状態が不正なのかについては[`validate`メソッド]を参照。この構造体を使う関数は、不正な状態に対して[`ErrorKind::InvalidQuery`]を表わすエラーを返す。
///
/// [`Deserialize`]時には、不正な状態であるかの検証は行われない。外部からのデータが不正でないことを確かめるには、デシリアライズ後に`validate`メソッドを用いる必要がある。
///
/// ```
/// # use voicevox_core::Score;
/// # let json = r#"{ "notes": [{ "lyric": "", "frame_length": 0 }] }"#;
/// let score = serde_json::from_str::<Score>(json)?;
/// score.validate()?;
/// # anyhow::Ok(())
/// ```
///
/// # Example
///
/// ```
/// # use voicevox_core::Score;
/// #
/// let score = serde_json::from_str::<Score>(
///     r#"
/// {
///   "notes": [
///     { "key": null, "frame_length": 15, "lyric": "" },
///     { "key": 60, "frame_length": 45, "lyric": "ド" },
///     { "key": 62, "frame_length": 45, "lyric": "レ" },
///     { "key": 64, "frame_length": 45, "lyric": "ミ" },
///     { "key": null, "frame_length": 15, "lyric": "" }
///   ]
/// }
///     "#,
/// )
/// .unwrap();
/// ```
///
/// [`ErrorKind::InvalidQuery`]: crate::ErrorKind::InvalidQuery
/// [`validate`メソッド]: Self::validate
#[derive(Clone, PartialEq, PartialOrd, Debug, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Score {
    /// 音符のリスト。
    pub notes: Vec<Note>,
}

impl From<&'_ Score> for serde_json::Value {
    fn from(value: &'_ Score) -> Self {
        serde_json::to_value(value).expect("all of the fields should be always serializable")
    }
}

/// 音符または休符。
///
/// # Validation
///
/// この構造体は不正な状態を表現しうる。どのような状態が不正なのかについては[`validate`メソッド]を参照。この構造体を使う関数は、不正な状態に対して[`ErrorKind::InvalidQuery`]を表わすエラーを返す。
///
/// [`Deserialize`]時には、不正な状態であるかの検証は行われない。外部からのデータが不正でないことを確かめるには、デシリアライズ後に`validate`メソッドを用いる必要がある。
///
/// ```
/// # use voicevox_core::Note;
/// # let json = r#"{ "lyric": "", "frame_length": 0 }"#;
/// let note = serde_json::from_str::<Note>(json)?;
/// note.validate()?;
/// # anyhow::Ok(())
/// ```
///
/// # Example
///
/// ```
/// # use voicevox_core::Note;
/// #
/// let note =
///     serde_json::from_str::<Note>(r#"{ "key": 65, "frame_length": 45, "lyric": "ファ" }"#)
///         .unwrap();
///
/// let rest = serde_json::from_str::<Note>(r#"{ "key": null, "frame_length": 45, "lyric": "" }"#)
///     .unwrap();
/// ```
///
/// [`ErrorKind::InvalidQuery`]: crate::ErrorKind::InvalidQuery
/// [`validate`メソッド]: Self::validate
#[derive(Clone, PartialEq, PartialOrd, Debug, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Note {
    /// ID。
    ///
    /// [`FrameAudioQuery`]を生成するときに[`FramePhoneme::note_id`]にコピーされる。歌唱音声には影響しない。
    pub id: Option<NoteId>,

    /// 音階。
    ///
    /// - 音符の場合、`Some(_)`（例: C4なら`60`）。
    /// - 休符の場合、`None`。
    pub key: Option<Key>,

    /// 歌詞。
    ///
    /// - 音符の場合、[`PAU`]以外（例: `"ド"`, `"ファ"`）。
    /// - 休符の場合、[`PAU`]。
    ///
    /// [`PAU`]: OptionalLyric::PAU
    pub lyric: OptionalLyric,

    /// 音符のフレーム長。
    ///
    /// 秒数に[`FRAME_RATE`]=93.75をかけ、端数を調整して整数にしたもの。例として125BPM (_**B**eats **P**er
    /// **M**inute_)における一拍は:
    ///
    /// 93.75\[フレーム/秒\] / (125\[拍/分\] / 60\[秒/分\]) = `45`\[フレーム/拍\]
    ///
    /// ここで設定した値は分割された上で[`FramePhoneme::frame_length`]に割り当てられる。どのように分割されるのかについては[子音の侵食]を参照。
    ///
    /// [`FRAME_RATE`]: crate::FRAME_RATE
    /// [子音の侵食]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md#子音の侵食
    pub frame_length: U53,
}

impl From<&'_ Note> for serde_json::Value {
    fn from(value: &'_ Note) -> Self {
        serde_json::to_value(value).expect("all of the fields should be always serializable")
    }
}

/// 定数から[`Key`]をコンストラクトする。
///
/// ```
/// use voicevox_core::{key, Key};
///
/// const C4: Key = key!(60);
/// const D4: Key = key!(60 + 2);
/// ```
///
/// ```compile_fail
/// # use voicevox_core::{key, Key};
/// #
/// const _: Key = key!(-1);
/// ```
///
/// ```compile_fail
/// # use voicevox_core::{key, Key};
/// #
/// const _: Key = key!(128);
/// ```
#[macro_export]
macro_rules! key {
    ($value:expr $(,)?) => {{
        const KEY: $crate::Key = $crate::Key::__new($value).expect("value must inside `0..=127`");
        KEY
    }};
}

impl Key {
    const NAME: &str = "音階";

    const fn saturating_from(n: u8) -> Self {
        assert!(Self::MIN.get() == 0);
        if let Some(ret) = Self::__new(n) {
            ret
        } else {
            Self::MAX
        }
    }
}

impl FromStr for Key {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let n = s
            .parse::<serde_json::Number>()
            .map_err(|source| InvalidQueryError {
                what: Self::NAME,
                value: Some(Box::new(s.to_owned())),
                source: Some(InvalidQueryErrorSource::NotInteger(source)),
            })?;

        n.as_u64()
            .and_then(|n| Self::__new(n.try_into().ok()?))
            .ok_or_else(|| {
                InvalidQueryError {
                    what: Self::NAME,
                    value: Some(Box::new(n)),
                    source: Some(InvalidQueryErrorSource::OutOfRangeKeyValue),
                }
                .into()
            })
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        return deserializer.deserialize_u8(Visitor);

        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = Key;

            fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(fmt, "an integer inside `0..=127`")
            }

            #[duplicate_item(
                T unexpected ;
                [ u8 ] [ |v| Unexpected::Unsigned(u64::from(v)) ];
                [ u16 ] [ |v| Unexpected::Unsigned(u64::from(v)) ];
                [ u32 ] [ |v| Unexpected::Unsigned(u64::from(v)) ];
                [ u64 ] [ |v| Unexpected::Unsigned(u64::from(v)) ];
                [ i8 ] [ |v| Unexpected::Signed(i64::from(v)) ];
                [ i16 ] [ |v| Unexpected::Signed(i64::from(v)) ];
                [ i32 ] [ |v| Unexpected::Signed(i64::from(v)) ];
                [ i64 ] [ |v| Unexpected::Signed(i64::from(v)) ];
            )]
            paste! {
                fn [<visit_ T>] <E>(self, v: T) -> Result<Self::Value, E>
                where
                    E: de::Error,
                {
                    v.to_u8()
                        .and_then(Key::__new)
                        .ok_or_else(|| de::Error::invalid_value((unexpected)(v), &self))
                }
            }
        }
    }
}

#[duplicate_item(
    T;
    [ u8 ];
    [ u16 ];
    [ u32 ];
    [ u64 ];
    [ u128 ];
    [ usize ];
    [ i8 ];
    [ i16 ];
    [ i32 ];
    [ i64 ];
    [ i128 ];
    [ isize ];
)]
impl TryFrom<T> for Key {
    type Error = crate::Error;

    fn try_from(n: T) -> Result<Self, Self::Error> {
        n.to_u8().and_then(Self::__new).ok_or_else(|| {
            InvalidQueryError {
                what: Self::NAME,
                value: Some(Box::new(n)),
                source: Some(InvalidQueryErrorSource::OutOfRangeKeyValue),
            }
            .into()
        })
    }
}

#[duplicate_item(
    T from_u8;
    [ u16 ] [ Into::into ];
    [ u32 ] [ Into::into ];
    [ u64 ] [ Into::into ];
    [ u128 ] [ Into::into ];
    [ usize ] [ Into::into ];
    [ i8 ] [ |n| TryFrom::try_from(n).expect("should be inside `0..=127`") ];
    [ i16 ] [ Into::into ];
    [ i32 ] [ Into::into ];
    [ i64 ] [ Into::into ];
    [ i128 ] [ Into::into ];
    [ isize ] [ Into::into ];
)]
impl From<Key> for T {
    fn from(key: Key) -> Self {
        (from_u8)(u8::from(key))
    }
}

impl FromStr for OptionalLyric {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s).map_err(|()| {
            InvalidQueryError {
                what: "歌詞",
                value: Some(Box::new(s.to_owned())),
                source: None,
            }
            .into()
        })
    }
}

impl From<&'_ OptionalLyric> for serde_json::Value {
    fn from(value: &'_ OptionalLyric) -> Self {
        serde_json::to_value(value).expect("should be always serializable")
    }
}

impl<'de> Deserialize<'de> for OptionalLyric {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        return deserializer.deserialize_str(Visitor);

        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = OptionalLyric;

            fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(fmt, "a string that represents zero or one mora kana")
            }

            fn visit_str<E>(self, s: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                OptionalLyric::new(s)
                    .map_err(|()| de::Error::invalid_value(Unexpected::Str(s), &self))
            }
        }
    }
}

/// フレームごとの音声合成用のクエリ。
///
/// # Serde
///
/// [Serde]においてはフィールド名はsnake\_caseの形ではなく、VOICEVOX
/// ENGINEに合わせる形でcamelCaseになっている。ただし今後の破壊的変更にて変わる可能性がある。[データのシリアライゼーション]を参照。
///
/// [Serde]: serde
/// [データのシリアライゼーション]: https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/serialization.md
#[derive(Clone, PartialEq, PartialOrd, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct FrameAudioQuery {
    /// フレームごとの基本周波数。
    pub f0: Vec<PositiveFinite<f32>>,

    /// フレームごとのテンション。
    ///
    /// 古い形式の音声モデルに含まれるスタイルに対しては無視される。無視されるかどうかは、将来的には[`StyleMeta`]からわかるようになる予定。仕様は[VOICEVOX/voicevox_project#102]にて策定中。
    ///
    /// # Serde
    ///
    /// デシリアライズ時はオプショナルで、デフォルトは`[0.0; フレーム数]`。
    ///
    /// [`StyleMeta`]: crate::StyleMeta
    /// [VOICEVOX/voicevox_project#102]: https://github.com/VOICEVOX/voicevox_project/issues/102
    pub tension: Vec<NonNaNFinite<f32>>,

    /// フレームごとの音量。
    pub volume: Vec<NonNaNFinite<f32>>,

    /// 音素のリスト。
    pub phonemes: Vec<FramePhoneme>,

    /// 全体の音量。
    ///
    /// # Serde
    ///
    /// [Serde]においては`volumeScale`という名前で扱われる。
    ///
    /// [Serde]: serde
    pub volume_scale: PositiveFinite<f32>,

    /// 音声データの出力サンプリングレート。
    ///
    /// # Serde
    ///
    /// [Serde]においては`outputSamplingRate`という名前で扱われる。
    ///
    /// [Serde]: serde
    pub output_sampling_rate: SamplingRate,

    /// 音声データをステレオ出力するか否か。
    ///
    /// # Serde
    ///
    /// [Serde]においては`outputStereo`という名前で扱われる。
    ///
    /// [Serde]: serde
    pub output_stereo: bool,
}

impl<'de> Deserialize<'de> for FrameAudioQuery {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Fields {
            f0: Vec<PositiveFinite<f32>>,
            tension: Option<Vec<NonNaNFinite<f32>>>,
            volume: Vec<NonNaNFinite<f32>>,
            phonemes: Vec<FramePhoneme>,
            volume_scale: PositiveFinite<f32>,
            output_sampling_rate: SamplingRate,
            output_stereo: bool,
        }

        let fields = Fields::deserialize(deserializer)?;
        let mut query = Self {
            f0: fields.f0,
            tension: vec![],
            volume: fields.volume,
            phonemes: fields.phonemes,
            volume_scale: fields.volume_scale,
            output_sampling_rate: fields.output_sampling_rate,
            output_stereo: fields.output_stereo,
        };
        if let Some(tension) = fields.tension {
            query.tension = tension;
        } else {
            let len = query.total_frame_length();
            query
                .tension
                .try_reserve_exact(len)
                .map_err(de::Error::custom)?;
            query.tension.resize(len, tf32::ZERO.into());
        }
        Ok(query)
    }
}

impl From<&'_ FrameAudioQuery> for serde_json::Value {
    fn from(value: &'_ FrameAudioQuery) -> Self {
        serde_json::to_value(value).expect("all of the fields should be always serializable")
    }
}

/// 音素の情報。
#[derive(Clone, PartialEq, PartialOrd, Debug, Deserialize, Serialize)]
#[non_exhaustive]
pub struct FramePhoneme {
    /// 音素。
    pub phoneme: Phoneme,

    /// 音素のフレーム長。
    pub frame_length: U53,

    /// 音符のID。
    pub note_id: Option<NoteId>,

    /// 基本周波数と音量の生成に使う乱数のシード設定。
    ///
    /// `None`の場合は毎回ランダムなシードが使われる。
    ///
    /// 古い形式の音声モデルに含まれるスタイルに対しては無視される。無視されるかどうかは、将来的には[`StyleMeta`]からわかるようになる予定。仕様は[VOICEVOX/voicevox_project#102]にて策定中。
    ///
    /// 対応するスタイルで[`FrameAudioQuery`]を生成するときに、ランダムな[シード値]で設定される。
    ///
    /// [`StyleMeta`]: crate::StyleMeta
    /// [VOICEVOX/voicevox_project#102]: https://github.com/VOICEVOX/voicevox_project/issues/102
    /// [シード値]: Seeding::seed
    pub seeding: Option<Seeding>,
}

impl From<&'_ FramePhoneme> for serde_json::Value {
    fn from(value: &'_ FramePhoneme) -> Self {
        serde_json::to_value(value).expect("all of the fields should be always serializable")
    }
}

/// 音素ごとの乱数のシード設定。
///
/// [`FramePhoneme::seeding`]を参照。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deserialize, Serialize)]
pub struct Seeding {
    /// 乱数シード値。
    ///
    /// 同じ[クエリ]内で重複すると、基本周波数と音量の再生成時に[`WARN`]レベルのログが出る。
    ///
    /// [クエリ]: FrameAudioQuery
    /// [`WARN`]: tracing::Level::WARN
    pub seed: i32,

    /// 乱数列のオフセット。
    ///
    /// シード値から生成される乱数列を先頭から何フレーム分ずらして使うかを表す。
    ///
    /// [`FrameAudioQuery`]の生成時には`0`が設定される。
    pub offset: i32,
}

/// 音符のID。
#[derive(
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    derive_more::Display,
    AsRef,
    Deserialize,
    Serialize,
)]
#[as_ref(str)]
pub struct NoteId(pub Arc<str>);

impl FromStr for NoteId {
    // TODO: MSRVが1.100.0になったら`Infallible`を`!`にする
    type Err = Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self(s.into()))
    }
}

#[duplicate_item(
    T f;
    [ Arc<str> ] [ convert::identity ];
    [ &'_ str ] [ Into::into ];
    [ &'_ mut str ] [ Into::into ];
    [ String ] [ Into::into ];
)]
impl From<T> for NoteId {
    fn from(s: T) -> Self {
        Self(f(s))
    }
}

impl From<&'_ NoteId> for serde_json::Value {
    fn from(value: &'_ NoteId) -> Self {
        serde_json::to_value(value).expect("should be always serializable")
    }
}

mod key {
    use derive_more::{Binary, Into, LowerHex, Octal, UpperHex};
    use serde::Serialize;

    /// 音階。
    ///
    /// MIDIのnote number。取り得る値は`0`以上`127`以下。
    ///
    /// [`TryFrom`]、[`FromStr`]、[`Deserialize`]、[`key!`]からコンストラクトできる。
    ///
    /// [`FromStr`]: std::str::FromStr
    /// [`Deserialize`]: serde::Deserialize
    #[derive(
        PartialEq,
        Eq,
        Clone,
        Copy,
        Ord,
        Hash,
        PartialOrd,
        Debug,
        derive_more::Display,
        UpperHex,
        LowerHex,
        Octal,
        Binary,
        Into,
        Serialize,
    )]
    #[display("{_0}")]
    pub struct Key(
        /// # Invariant
        ///
        /// This must be inside `0..=127`.
        u8,
    );

    impl Key {
        /// 最小値。`0`。
        pub const MIN: Self = Self(0);

        /// 最大値。`127`。
        pub const MAX: Self = Self(127);

        // TODO: MSRVが1.97.0になったら`Key::MAX.0.bit_width()`にする
        /// ビット長。
        pub const BITS: u32 = u8::BITS - Key::MAX.0.leading_zeros();

        #[doc(hidden)]
        pub const fn __new(n: u8) -> Option<Self> {
            const _: () = assert!(Key::MIN.0 == 0);
            if n <= Self::MAX.0 {
                Some(Self(n))
            } else {
                None
            }
        }

        pub const fn get(self) -> u8 {
            self.0
        }

        /// [`{integer}::strict_add`]と同じことを行う。
        ///
        /// # Panics
        ///
        /// ## Overflow behavior
        ///
        /// オーバーフローするならパニックする。
        ///
        /// # Examples
        ///
        /// ```
        /// use voicevox_core::key;
        ///
        /// assert_eq!(key!(61), key!(60).strict_add(1));
        /// ```
        ///
        /// ```should_panic
        /// # use voicevox_core::Key;
        /// #
        /// Key::MAX.strict_add(1);
        /// ```
        ///
        /// [`{integer}::strict_add`]: u8::strict_add
        #[must_use = "same reason as `{integer}::strict_add`"]
        #[track_caller]
        pub const fn strict_add(self, rhs: u8) -> Self {
            if let Some(n) = self.0.checked_add(rhs)
                && let Some(ret) = Self::__new(n)
            {
                return ret;
            }
            panic!("attempt to add with overflow");
        }

        /// [`u{n}::strict_add_signed`]と同じことを行う。
        ///
        /// # Panics
        ///
        /// ## Overflow behavior
        ///
        /// オーバーフローするならパニックする。
        ///
        /// # Examples
        ///
        /// ```
        /// use voicevox_core::key;
        ///
        /// assert_eq!(key!(59), key!(60).strict_add_signed(-1));
        /// ```
        ///
        /// ```should_panic
        /// # use voicevox_core::Key;
        /// #
        /// Key::MAX.strict_add_signed(1);
        /// ```
        ///
        /// ```should_panic
        /// # use voicevox_core::key;
        /// #
        /// key!(0).strict_add_signed(-1);
        /// ```
        ///
        /// [`u{n}::strict_add_signed`]: u8::strict_add_signed
        #[must_use = "same reason as `u{n}::strict_add_signed`"]
        #[track_caller]
        pub const fn strict_add_signed(self, rhs: i8) -> Self {
            if let Some(n) = self.0.checked_add_signed(rhs)
                && let Some(ret) = Self::__new(n)
            {
                return ret;
            }
            panic!("attempt to add with overflow");
        }

        /// [`{integer}::strict_sub`]と同じことを行う。
        ///
        /// # Panics
        ///
        /// ## Overflow behavior
        ///
        /// オーバーフローするならパニックする。
        ///
        /// # Examples
        ///
        /// ```
        /// use voicevox_core::key;
        ///
        /// assert_eq!(key!(59), key!(60).strict_sub(1));
        /// ```
        ///
        /// ```should_panic
        /// # use voicevox_core::key;
        /// #
        /// key!(0).strict_sub(1);
        /// ```
        ///
        /// [`{integer}::strict_sub`]: u8::strict_sub
        #[must_use = "same reason as `{integer}::strict_sub`"]
        #[track_caller]
        pub const fn strict_sub(self, rhs: u8) -> Self {
            if let Some(n) = self.0.checked_sub(rhs)
                && let Some(ret) = Self::__new(n)
            {
                return ret;
            }
            panic!("attempt to subtract with overflow");
        }

        // TODO: Rust 1.90以降になったら`strict_sub_signed`も追加する。

        /// [`{integer}::saturating_add`]と同じことを行う。
        ///
        /// # Examples
        ///
        /// ```
        /// use voicevox_core::key;
        ///
        /// assert_eq!(key!(61), key!(60).saturating_add(1));
        /// assert_eq!(key!(127), key!(126).saturating_add(2));
        /// ```
        ///
        /// [`{integer}::saturating_add`]: u8::saturating_add
        #[must_use = "same reason as `{integer}::saturating_add`"]
        pub const fn saturating_add(self, rhs: u8) -> Self {
            Self::saturating_from(self.0.saturating_add(rhs))
        }

        /// [`u{n}::saturating_add_signed`]と同じことを行う。
        ///
        /// # Examples
        ///
        /// ```
        /// use voicevox_core::key;
        ///
        /// assert_eq!(key!(61), key!(60).saturating_add_signed(1));
        /// assert_eq!(key!(0), key!(1).saturating_add_signed(-2));
        /// assert_eq!(key!(127), key!(126).saturating_add_signed(2));
        /// ```
        ///
        /// [`u{n}::saturating_add_signed`]: u8::saturating_add_signed
        #[must_use = "same reason as `u{n}::saturating_add_signed`"]
        pub const fn saturating_add_signed(self, rhs: i8) -> Self {
            Self::saturating_from(self.0.saturating_add_signed(rhs))
        }

        /// [`{integer}::saturating_sub`]と同じことを行う。
        ///
        /// # Examples
        ///
        /// ```
        /// use voicevox_core::key;
        ///
        /// assert_eq!(key!(59), key!(60).saturating_sub(1));
        /// assert_eq!(key!(0), key!(1).saturating_sub(2));
        /// ```
        ///
        /// [`{integer}::saturating_sub`]: u8::saturating_sub
        #[must_use = "same reason as `{integer}::saturating_sub`"]
        pub const fn saturating_sub(self, rhs: u8) -> Self {
            Self::__new(self.0.saturating_sub(rhs)).expect("should be in the range")
        }

        // TODO: Rust 1.90以降になったら`saturating_sub_signed`も追加する。
    }
}

mod optional_lyric {
    use arrayvec::ArrayVec;
    use derive_more::AsRef;
    use serde_with::SerializeDisplay;
    use smol_str::SmolStr;

    use super::super::super::{
        acoustic_feature_extractor::{NonPauBaseVowel, OptionalConsonant},
        mora_mappings::MORA_KANA_TO_MORA_PHONEMES,
    };

    /// 音符の歌詞、または休符を表わす[無音]。
    ///
    /// - 音符の歌詞の場合、一つのモーラを表すひらがな/カタカナ。
    /// - 休符を表わす無音の場合、空文字列。
    ///
    /// # Examples
    ///
    /// ```
    /// # use voicevox_core::OptionalLyric;
    /// #
    /// "ア".parse::<OptionalLyric>()?;
    /// "ヴォ".parse::<OptionalLyric>()?;
    /// "ん".parse::<OptionalLyric>()?; // 平仮名
    /// "".parse::<OptionalLyric>()?; // 無音
    ///
    /// "アア".parse::<OptionalLyric>().unwrap_err(); // 複数モーラは現状非対応
    /// # anyhow::Ok(())
    /// ```
    ///
    /// [無音]: crate::Phoneme::MorablePau
    #[derive(
        Clone,
        Default,
        PartialEq,
        Eq,
        PartialOrd,
        Ord,
        Hash,
        Debug,
        derive_more::Display,
        AsRef,
        SerializeDisplay,
    )]
    #[display("{text}")]
    pub struct OptionalLyric {
        /// # Invariant
        ///
        /// `phonemes` must come from this.
        #[as_ref(str)]
        text: SmolStr,

        /// # Invariant
        ///
        /// This must come from `text`.
        phonemes: ArrayVec<(OptionalConsonant, NonPauBaseVowel), 1>,
    }

    impl OptionalLyric {
        /// [無音]。
        ///
        /// ```
        /// # use voicevox_core::OptionalLyric;
        /// #
        /// assert_eq!(OptionalLyric::default(), OptionalLyric::PAU);
        /// assert_eq!("", OptionalLyric::PAU.as_ref());
        /// ```
        ///
        /// [無音]: crate::Phoneme::MorablePau
        pub const PAU: Self = Self {
            text: SmolStr::new_static(""),
            phonemes: ArrayVec::new_const(),
        };

        pub(super) fn new(text: &str) -> Result<Self, ()> {
            if text.is_empty() {
                return Ok(Self::default());
            }

            let mora_kana = hira_to_kana(text).parse().map_err(|_| ())?;

            Ok(Self {
                text: text.into(),
                phonemes: [MORA_KANA_TO_MORA_PHONEMES[mora_kana]].into(),
            })
        }

        pub(in super::super) fn phonemes(
            &self,
        ) -> &ArrayVec<(OptionalConsonant, NonPauBaseVowel), 1> {
            &self.phonemes
        }
    }

    pub(super) fn hira_to_kana(s: &str) -> SmolStr {
        s.chars()
            .map(|c| match c {
                'ぁ'..='ゔ' => (u32::from(c) + 96).try_into().expect("should be OK"),
                c => c,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::cmp;

    use itertools::iproduct;
    use rstest::rstest;
    use serde_json::json;

    use super::{
        super::super::{
            acoustic_feature_extractor::{NonPauBaseVowel, OptionalConsonant},
            mora_mappings::MORA_KANA_TO_MORA_PHONEMES,
        },
        FrameAudioQuery, Key, Note, OptionalLyric, Seeding,
    };

    #[test]
    fn frame_audio_query_defaults_and_round_trip() {
        let mut json = json!({
            "f0": [],
            "volume": [],
            "phonemes": [
                { "phoneme": "pau", "frame_length": 2 },
                { "phoneme": "a", "frame_length": 1, "seeding": { "seed": i32::MIN, "offset": 0 } },
            ],
            "volumeScale": 1.,
            "outputSamplingRate": 48000,
            "outputStereo": false,
        });
        let mut query = serde_json::from_value::<FrameAudioQuery>(json.clone()).unwrap();
        query.validate();
        assert_eq!(query.tension, [0., 0., 0.]);
        assert_eq!(query.phonemes[0].seeding, None);
        assert_eq!(
            query.phonemes[1].seeding,
            Some(Seeding {
                seed: i32::MIN,
                offset: 0
            })
        );

        query.phonemes[1].seeding.as_mut().unwrap().offset = -123;
        query.tension[0] = (-0.5).try_into().unwrap();
        let encoded = serde_json::Value::from(&query);
        assert_eq!(encoded["phonemes"][1]["seeding"]["offset"], -123);
        assert_eq!(encoded["tension"], json!([-0.5, 0., 0.]));
        assert_eq!(
            query,
            serde_json::from_value::<FrameAudioQuery>(encoded).unwrap()
        );

        for len in [0, 2, 4] {
            json["tension"] = json!(vec![0.; len]);
            let query = serde_json::from_value::<FrameAudioQuery>(json.clone()).unwrap();
            query.validate();
            assert_eq!(query.tension.len(), len);
        }
    }

    #[test]
    fn key_new_works() {
        for n in 0..=u8::MAX {
            const MIN: u8 = Key::MIN.get();
            const MAX: u8 = Key::MAX.get();
            match n {
                MIN..=MAX => assert!(Key::__new(n).is_some()),
                n => assert!(Key::__new(n).is_none()),
            }
        }
    }

    #[test]
    fn key_strict_add_works() {
        for (lhs, rhs) in iproduct!(Key::MIN.get()..=Key::MAX.get(), 0..=u8::MAX) {
            let lhs = Key::__new(lhs).unwrap();
            if let Some(sum) = lhs.get().checked_add(rhs)
                && sum <= Key::MAX.get()
            {
                assert_eq!(sum, lhs.strict_add(rhs).get());
            }
        }
    }

    #[test]
    fn key_strict_add_signed_works() {
        for (lhs, rhs) in iproduct!(Key::MIN.get()..=Key::MAX.get(), i8::MIN..=i8::MAX) {
            let lhs = Key::__new(lhs).unwrap();
            if let Some(sum) = lhs.get().checked_add_signed(rhs)
                && sum <= Key::MAX.get()
            {
                assert_eq!(sum, lhs.strict_add_signed(rhs).get());
            }
        }
    }

    #[test]
    fn key_strict_sub_works() {
        for (lhs, rhs) in iproduct!(Key::MIN.get()..=Key::MAX.get(), 0..=u8::MAX) {
            let lhs = Key::__new(lhs).unwrap();
            if let Some(sum) = lhs.get().checked_sub(rhs)
                && sum <= Key::MAX.get()
            {
                assert_eq!(sum, lhs.strict_sub(rhs).get());
            }
        }
    }

    #[test]
    fn key_saturating_add_works() {
        for (lhs, rhs) in iproduct!(Key::MIN.get()..=Key::MAX.get(), 0..=u8::MAX) {
            let lhs = Key::__new(lhs).unwrap();
            assert_eq!(
                cmp::min(lhs.get().saturating_add(rhs), Key::MAX.get()),
                lhs.saturating_add(rhs).get(),
            );
        }
    }

    #[test]
    fn key_saturating_add_signed_works() {
        for (lhs, rhs) in iproduct!(Key::MIN.get()..=Key::MAX.get(), i8::MIN..=i8::MAX) {
            let lhs = Key::__new(lhs).unwrap();
            assert_eq!(
                cmp::min(lhs.get().saturating_add_signed(rhs), Key::MAX.get()),
                lhs.saturating_add_signed(rhs).get(),
            );
        }
    }

    #[test]
    fn key_saturating_sub_works() {
        for (lhs, rhs) in iproduct!(Key::MIN.get()..=Key::MAX.get(), 0..=u8::MAX) {
            let lhs = Key::__new(lhs).unwrap();
            assert_eq!(
                cmp::min(lhs.get().saturating_sub(rhs), Key::MAX.get()),
                lhs.saturating_sub(rhs).get(),
            );
        }
    }

    #[test]
    fn all_mora_kana_are_valid_song_lyrics() {
        for (mora_kana, &phonemes) in &MORA_KANA_TO_MORA_PHONEMES {
            let katakana = <&str>::from(mora_kana);
            assert_valid_song_lyric(katakana, phonemes);

            let hiragana = katakana
                .chars()
                .map(|c| match c {
                    'ァ'..='ヴ' => char::from_u32(u32::from(c) - 96),
                    _ => None,
                })
                .collect::<Option<String>>();
            if let Some(hiragana) = hiragana {
                assert_valid_song_lyric(&hiragana, phonemes);
            }
        }

        fn assert_valid_song_lyric(text: &str, phonemes: (OptionalConsonant, NonPauBaseVowel)) {
            let lyric = text.parse::<OptionalLyric>().unwrap();
            assert_eq!(text, lyric.as_ref());
            assert_eq!([phonemes], lyric.phonemes().as_slice());

            let note = serde_json::from_value::<Note>(json!({
                "key": 60,
                "frame_length": 1,
                "lyric": text,
            }))
            .unwrap();
            assert_eq!(text, note.lyric.as_ref());
            assert_eq!([phonemes], note.lyric.phonemes().as_slice());
        }
    }

    #[rstest]
    #[case("ァ", "ァ")]
    #[case("ァ", "ぁ")]
    #[case("ヴ", "ゔ")]
    fn hira_to_kana_works(#[case] expected: &str, #[case] input: &str) {
        assert_eq!(expected, super::optional_lyric::hira_to_kana(input));
    }

    #[test]
    fn hira_to_kana_should_not_fail() {
        for c in 'ぁ'..='ゔ' {
            super::optional_lyric::hira_to_kana(&c.to_string());
        }
    }
}
