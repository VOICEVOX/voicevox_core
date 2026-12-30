use std::{collections::HashMap, num::NonZero, sync::LazyLock};

use duplicate::duplicate_item;
use typed_floats::tf32;

use super::{
    super::{
        acoustic_feature_extractor::{Consonant, NonConsonant},
        mora_mappings::{MORA_KANA_TO_MORA_PHONEMES, MoraKana},
    },
    AccentPhrase, ValidatedAccentPhrase, ValidatedMora,
};

const UNVOICE_SYMBOL: char = '_';
const ACCENT_SYMBOL: char = '\'';
const NOPAUSE_DELIMITER: char = '/';
const PAUSE_DELIMITER: char = '、';
const WIDE_INTERROGATION_MARK: char = '？';
const LOOP_LIMIT: usize = 300;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("入力テキストをAquesTalk風記法としてパースすることに失敗しました: {_0}")]
pub(crate) struct KanaParseError(String);

type KanaParseResult<T> = Result<T, KanaParseError>;

static TEXT2MORA_WITH_UNVOICE: LazyLock<HashMap<String, ValidatedMora<'static>>> =
    LazyLock::new(|| {
        let mut text2mora_with_unvoice = HashMap::new();
        for (text, &(consonant, vowel)) in &MORA_KANA_TO_MORA_PHONEMES {
            let text = <&str>::from(text);
            let consonant = Option::<Consonant>::from(consonant).map(Into::into);

            if let Some(vowel) = vowel.to_unvoiced() {
                let unvoice_mora = ValidatedMora {
                    text: text.into(),
                    consonant: consonant.clone(),
                    vowel: NonConsonant::from(vowel).into(),
                    pitch: tf32::ZERO.into(),
                };
                text2mora_with_unvoice.insert(UNVOICE_SYMBOL.to_string() + text, unvoice_mora);
            }

            let mora = ValidatedMora {
                text: text.into(),
                consonant,
                vowel: NonConsonant::from(vowel).into(),
                pitch: tf32::ZERO.into(),
            };
            text2mora_with_unvoice.insert(text.to_string(), mora);
        }
        text2mora_with_unvoice
    });

fn text_to_accent_phrase(phrase: &str) -> KanaParseResult<ValidatedAccentPhrase<'static>> {
    let phrase_vec: Vec<char> = phrase.chars().collect();
    let mut accent_index: Option<NonZero<usize>> = None;
    let mut moras = Vec::new();
    let mut stack = String::new();
    let mut matched_text: Option<String> = None;
    let text2mora = &TEXT2MORA_WITH_UNVOICE;
    let mut index = 0;
    let mut loop_count = 0;
    while index < phrase_vec.len() {
        loop_count += 1;
        let letter = phrase_vec[index];
        if letter == ACCENT_SYMBOL {
            if index == 0 {
                return Err(KanaParseError(format!(
                    "accent cannot be set at beginning of accent phrase: {phrase}"
                )));
            }
            if accent_index.is_some() {
                return Err(KanaParseError(format!(
                    "second accent cannot be set at an accent phrase: {phrase}"
                )));
            }
            accent_index = Some(
                NonZero::new(moras.len()).expect("`index != 0`, so at least one mora should exist"),
            );
            index += 1;
            continue;
        }

        for &watch_letter in &phrase_vec[index..] {
            if watch_letter == ACCENT_SYMBOL {
                break;
            }
            stack.push(watch_letter);
            if text2mora.contains_key(&stack) {
                matched_text = Some(stack.clone());
            }
        }
        if let Some(matched_text) = matched_text.take() {
            index += matched_text.chars().count();
            moras.push(text2mora.get(&matched_text).unwrap().clone());
            stack.clear();
        } else {
            return Err(KanaParseError(format!(
                "unknown text in accent phrase: {phrase}"
            )));
        }
        if loop_count > LOOP_LIMIT {
            return Err(KanaParseError("detected infinity loop!".to_string()));
        }
    }
    if accent_index.is_none() {
        return Err(KanaParseError(format!(
            "accent not found in accent phrase: {phrase}"
        )));
    }
    Ok(ValidatedAccentPhrase {
        moras,
        accent: accent_index.unwrap(),
        pause_mora: None,
        is_interrogative: false,
    })
}

pub(crate) fn parse_kana(text: &str) -> KanaParseResult<Vec<ValidatedAccentPhrase<'static>>> {
    const TERMINATOR: char = '\0';
    if text.is_empty() {
        return Ok(vec![]);
    }
    let mut parsed_result = Vec::new();
    let chars_of_text = text.chars().chain([TERMINATOR]);
    let mut phrase = String::new();
    for letter in chars_of_text {
        if letter == TERMINATOR || letter == PAUSE_DELIMITER || letter == NOPAUSE_DELIMITER {
            if phrase.is_empty() {
                return Err(KanaParseError(format!(
                    "accent phrase at position of {} is empty",
                    parsed_result.len()
                )));
            }
            // TODO: MSRVが1.100.0になったら`str::trim_suffix`で末尾の「？」を一つ除いて検査する
            let is_interrogative = phrase.contains(WIDE_INTERROGATION_MARK);
            if is_interrogative {
                if phrase.find(WIDE_INTERROGATION_MARK).unwrap()
                    != phrase.len() - WIDE_INTERROGATION_MARK.len_utf8()
                {
                    return Err(KanaParseError(format!(
                        "interrogative mark cannot be set at not end of accent phrase: {phrase}"
                    )));
                }
                phrase.pop(); // remove WIDE_INTERROGATION_MARK
            }
            let accent_phrase = {
                let mut accent_phrase = text_to_accent_phrase(&phrase)?;
                if letter == PAUSE_DELIMITER {
                    accent_phrase.pause_mora = Some(ValidatedMora {
                        text: PAUSE_DELIMITER.to_string().into(),
                        consonant: None,
                        vowel: NonConsonant::MorablePau.into(),
                        pitch: tf32::ZERO.into(),
                    });
                }
                accent_phrase.is_interrogative = is_interrogative;
                accent_phrase
            };
            parsed_result.push(accent_phrase);
            phrase.clear();
        } else {
            phrase.push(letter);
        }
    }
    Ok(parsed_result)
}

#[duplicate_item(
    f T vowel_phoneme;
    [ create_kana_from_unvalidated ] [ AccentPhrase ] [ vowel ];
    [ create_kana_from_validated ] [ ValidatedAccentPhrase<'_> ] [ vowel.phoneme ];
)]
pub(crate) fn f(accent_phrases: &[T]) -> String {
    let mut text = String::new();
    for phrase in accent_phrases {
        let mut prev_mora_start = text.len();
        for (index, mora) in phrase.moras.iter().enumerate() {
            let mora_start = text.len();
            if matches!(
                mora.vowel_phoneme,
                NonConsonant::UnvoicedVowelA
                    | NonConsonant::UnvoicedVowelE
                    | NonConsonant::UnvoicedVowelI
                    | NonConsonant::UnvoicedVowelO
                    | NonConsonant::UnvoicedVowelU
            ) {
                text.push(UNVOICE_SYMBOL);
            }
            text.push_str(&mora.text);

            // 「ク'ァ」のアクセントを移動したとき、最長一致で「クァ」1モーラに
            // ならないよう「クア'」と書く。間に「'」や「_」があれば元の表記を保つ。
            if prev_mora_start < mora_start
                && TEXT2MORA_WITH_UNVOICE.contains_key(&text[prev_mora_start..])
                && let Ok(kana) = mora.text.parse::<MoraKana>()
            {
                text.truncate(mora_start);
                text.push_str(kana.canonical().into());
            }
            prev_mora_start = mora_start;

            if index + 1 == phrase.accent.get() {
                text.push(ACCENT_SYMBOL);
            }
        }
        if phrase.is_interrogative {
            text.push(WIDE_INTERROGATION_MARK);
        }
        text.push(if phrase.pause_mora.is_some() {
            PAUSE_DELIMITER
        } else {
            NOPAUSE_DELIMITER
        });
    }
    text.pop(); // remove last delimiter
    text
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::super::super::mora_mappings::MORA_KANA_TO_MORA_PHONEMES;

    #[rstest]
    #[case(Some("da"), "ダ")]
    #[case(Some("N"), "ン")]
    #[case(Some("cl"), "ッ")]
    #[case(Some("sho"), "ショ")]
    #[case(Some("u"), "ウ")]
    #[case(Some("gA"), "_ガ")]
    #[case(Some("byO"), "_ビョ")]
    #[case(Some("O"), "_オ")]
    #[case(Some("ryi"), "リィ")]
    #[case(Some("kwu"), "クゥ")]
    #[case(Some("byo"), "ヴョ")]
    #[case(Some("ke"), "ヶ")]
    #[case(Some("ryI"), "_リィ")]
    #[case(Some("byO"), "_ヴョ")]
    #[case(None, "fail")]
    fn test_text2mora_with_unvoice(#[case] mora: Option<&str>, #[case] text: &str) {
        let text2mora = &super::TEXT2MORA_WITH_UNVOICE;
        assert_eq!(text2mora.len(), MORA_KANA_TO_MORA_PHONEMES.len() * 2 - 2); // added twice except ン and ッ
        let res = text2mora.get(text);
        assert_eq!(mora.is_some(), res.is_some());
        if let Some(res) = res {
            let mut m = String::new();
            if let Some(c) = &res.consonant {
                m.push_str(&c.phoneme.to_string());
            }
            m.push_str(&res.vowel.phoneme.to_string());
            assert_eq!(m, mora.unwrap());
        }
    }

    #[rstest]
    #[case("ア_シタ'ワ", true)]
    #[case("ユウヒガ'", true)]
    #[case("_キ'レイ", true)]
    #[case("ァ'", true)]
    #[case("_キィ'グォ", true)]
    #[case("ヴョ'_ヶ", true)]
    #[case("アクセントナシ", false)]
    #[case("アクセ'ント'タクサン'", false)]
    #[case("'アクセントハジマリ", false)]
    #[case("不明な'文字", false)]
    fn test_text_to_accent_phrase(#[case] text: &str, #[case] result_is_ok_expected: bool) {
        let result = super::text_to_accent_phrase(text);
        assert_eq!(result.is_ok(), result_is_ok_expected, "{:?}", result);
    }

    #[rstest]
    #[case("テ'ス_ト/テ_ス'ト、_テ'_スト？/テ'ス_ト？", true)]
    #[case("クウハクノ'//フレーズ'", false)]
    #[case("フレー？ズノ'/トチュウニ'、ギモ'ンフ", false)]
    fn test_parse_kana(#[case] text: &str, #[case] result_is_ok_expected: bool) {
        let result = super::parse_kana(text);
        assert_eq!(result.is_ok(), result_is_ok_expected, "{:?}", result);
    }
    #[rstest]
    #[case("アンドロ'イドワ、デンキ'/ヒ'_ツジノ/ユメ'オ/ミ'ルカ？")]
    #[case("ァ'/_リィ'グォ/ヴョ'_ヶ")]
    #[case("ク'ァ/クァ'/ク_ァ'/クヮ'、ァ'")]
    fn test_create_kana(#[case] text: &str) {
        let phrases = super::parse_kana(text).unwrap();
        assert_eq!(text, super::create_kana_from_validated(&phrases));
        let phrases = phrases.into_iter().map(Into::into).collect::<Vec<_>>();
        assert_eq!(text, super::create_kana_from_unvalidated(&phrases));
    }

    #[rstest]
    #[case("ク'ァ", "クア'")]
    #[case("_キ'ャ", "_キヤ'")]
    #[case("ヴ'ュ", "ヴユ'")]
    #[case("ヂ'ョ", "ヂヨ'")]
    #[case("グ'ヮ", "グワ'")]
    #[case("ク'ィェ", "クイエ'")]
    #[case("ウ'ゥォ", "ウウオ'")]
    #[case("ア'ァ", "アァ'")]
    #[case("ク'_ァ", "ク_ァ'")]
    fn moving_accent_preserves_mora_boundaries(#[case] input: &str, #[case] expected: &str) {
        let mut phrases = super::parse_kana(input).unwrap();
        phrases[0].accent = phrases[0].moras.len().try_into().unwrap();

        let kana = super::create_kana_from_validated(&phrases);
        assert_eq!(expected, kana);
        let reparsed = super::parse_kana(&kana).unwrap();
        assert_eq!(phrases[0].accent, reparsed[0].accent);
        for (before, after) in itertools::zip_eq(&phrases[0].moras, &reparsed[0].moras) {
            assert_eq!(before.consonant, after.consonant);
            assert_eq!(before.vowel, after.vowel);
        }

        let query =
            crate::AudioQuery::from_accent_phrases(phrases.into_iter().map(Into::into).collect());
        assert_eq!(Some(expected), query.kana.as_deref());
    }
}
