use std::num::NonZero;

use serde::{Deserialize, Serialize};

use crate::{
    error::{InvalidQueryError, InvalidQueryErrorSource},
    frame::DEFAULT_SAMPLING_RATE,
};

/// サンプリングレート（Hz）。
///
/// 次の破壊的変更リリースのときにこの型は削除される予定。
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    derive_more::Display,
    Deserialize,
    Serialize,
)]
#[serde(transparent)]
pub struct SamplingRate(pub NonZero<u32>);

impl SamplingRate {
    pub(crate) const DEFAULT: Self = Self(DEFAULT_SAMPLING_RATE);

    /// [`u32`]から`SamplingRate`をコンストラクトする。
    ///
    /// # Errors
    ///
    /// 与えられた値が`0`のとき[`ErrorKind::InvalidQuery`]を表すエラーを返す。
    ///
    /// [`ErrorKind::InvalidQuery`]: crate::ErrorKind::InvalidQuery
    pub fn new(n: u32) -> crate::Result<Self> {
        NonZero::new(n).map(Self).ok_or_else(|| {
            InvalidQueryError {
                what: "サンプリングレート",
                value: Some(Box::new(n)),
                source: Some(InvalidQueryErrorSource::IsZero),
            }
            .into()
        })
    }

    pub fn get(self) -> NonZero<u32> {
        self.0
    }
}

impl Default for SamplingRate {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl From<SamplingRate> for NonZero<u32> {
    fn from(sampling_rate: SamplingRate) -> Self {
        sampling_rate.0
    }
}

impl TryFrom<u32> for SamplingRate {
    type Error = crate::Error;

    fn try_from(n: u32) -> Result<Self, Self::Error> {
        Self::new(n)
    }
}

impl TryFrom<NonZero<u32>> for SamplingRate {
    type Error = crate::Error;

    fn try_from(n: NonZero<u32>) -> Result<Self, Self::Error> {
        Ok(Self(n))
    }
}

#[cfg(test)]
mod tests {
    use super::SamplingRate;

    #[test]
    fn accepts_nonzero_rates() {
        for rate in [1, 12000, 16000, 24000, 44100, 48000, u32::MAX] {
            let json = rate.to_string();
            let sampling_rate = SamplingRate::new(rate).unwrap();
            assert_eq!(sampling_rate, serde_json::from_str(&json).unwrap());
            assert_eq!(json, serde_json::to_string(&sampling_rate).unwrap());
        }
        assert_eq!(
            crate::ErrorKind::InvalidQuery,
            SamplingRate::new(0).unwrap_err().kind()
        );
        for json in ["0", "-1", "4294967296"] {
            assert!(serde_json::from_str::<SamplingRate>(json).is_err());
        }
    }
}
