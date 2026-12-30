use std::sync::LazyLock;

use regex::Regex;

/// Open JTalkのユーザー辞書に記録するモーラ数を求める。
///
/// 保存済みのユーザー辞書との互換性のため、AquesTalk風記法で1モーラになる「クォ」なども
/// ここでは2モーラと数える。
pub(in super::super) fn count_ojt_moras(pron: &str) -> usize {
    // 元実装：https://github.com/VOICEVOX/voicevox_engine/blob/39747666aa0895699e188f3fd03a0f448c9cf746/voicevox_engine/model.py#L219-L228

    static MORA_REGEX: LazyLock<Regex> = LazyLock::new(|| {
        #[cfg_attr(false, rustfmt::skip)] // `rule_one_mora`の行が100文字を超過してしまうため
        Regex::new(concat!(
            "(?:",
            "[イ][ェ]|[ヴ][ャュョ]|[トド][ゥ]|[テデ][ィャュョ]|[デ][ェ]|[クグ][ヮ]|", // rule_others
            "[キシチニヒミリギジビピ][ェャュョ]|",                                    // rule_line_i
            "[ツフヴ][ァ]|[ウスツフヴズ][ィ]|[ウツフヴ][ェォ]|",                      // rule_line_u
            "[ァ-ヴー]",                                                              // rule_one_mora
            ")",
        ))
        .unwrap()
    });

    MORA_REGEX.find_iter(pron).count()
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::super::super::parse_kana;

    #[rstest]
    #[case("ハッピィ", 4)]
    #[case("イテェ", 3)]
    #[case("グァバ", 3)]
    #[case("クォンタム", 5)]
    #[case("クィック", 4)]
    #[case("クォーツ", 4)]
    #[case("クィーン", 4)]
    fn count_ojt_moras_works(#[case] pron: &str, #[case] expected: usize) {
        let ojt_mora_count = super::count_ojt_moras(pron);
        assert_eq!(expected, ojt_mora_count);
        if !pron.contains('ー') {
            let phrases = parse_kana(&format!("{pron}'")).unwrap();
            assert!(phrases[0].moras.len() < ojt_mora_count);
        }
    }
}
