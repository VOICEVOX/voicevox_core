//  以下のモーラ対応表はOpenJTalkのソースコードから取得し、
//  カタカナ表記とモーラが一対一対応するように改造した。
//  ライセンス表記：
//  ---------------------------------------------------------------- -
//            The Japanese TTS System "Open JTalk"
//            developed by HTS Working Group
//            http ://open-jtalk.sourceforge.net/
//  ---------------------------------------------------------------- -
//
//   Copyright (c) 2008 - 2014  Nagoya Institute of Technology
//                              Department of Computer Science
//
//  All rights reserved.
//
//  Redistribution and use in source and binary forms, with or
//  without modification, are permitted provided that the following
//  conditions are met :
//
//  - Redistributions of source code must retain the above copyright
//    notice, this list of conditionsand the following disclaimer.
//  - Redistributions in binary form must reproduce the above
//    copyright notice, this list of conditionsand the following
//    disclaimer in the documentationand /or other materials provided
//    with the distribution.
//  - Neither the name of the HTS working group nor the names of its
//    contributors may be used to endorse or promote products derived
//    from this software without specific prior written permission.
//
//  THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
//  CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
//  INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
//  MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
//  DISCLAIMED.IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS
//  BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
//  EXEMPLARY, OR CONSEQUENTIAL DAMAGES(INCLUDING, BUT NOT LIMITED
//  TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
//  DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
//  ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
//  OR TORT(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
//  OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
//  POSSIBILITY OF SUCH DAMAGE.

use enum_map::{Enum, EnumMap};
use macros::MoraMappings;
use strum::{EnumCount, EnumString, IntoStaticStr};

use super::acoustic_feature_extractor::{NonPauBaseVowel, OptionalConsonant};

#[derive(
    Clone, Copy, PartialEq, Debug, Enum, EnumCount, EnumString, IntoStaticStr, MoraMappings,
)]
#[mora_mappings(
    mora_phonemes_to_mora_kana {
        pub(super) static MORA_PHONEMES_TO_MORA_KANA: phf::Map<&str, MoraKana> = _;
    }
    mora_kana_to_mora_phonemes {
        pub(super) static MORA_KANA_TO_MORA_PHONEMES: EnumMap<
            MoraKana,
            (OptionalConsonant, NonPauBaseVowel),
        > = _;
    }
)]
pub(super) enum MoraKana {
    #[mora_mappings("v", "o", Minimum)]
    ヴォ,

    #[mora_mappings("v", "e", Minimum)]
    ヴェ,

    #[mora_mappings("v", "i", Minimum)]
    ヴィ,

    #[mora_mappings("v", "a", Minimum)]
    ヴァ,

    #[mora_mappings("v", "u", Minimum)]
    ヴ,

    #[mora_mappings("", "N", Minimum)]
    ン,

    #[mora_mappings("w", "a", Minimum)]
    ワ,

    #[mora_mappings("r", "o", Minimum)]
    ロ,

    #[mora_mappings("r", "e", Minimum)]
    レ,

    #[mora_mappings("r", "u", Minimum)]
    ル,

    #[mora_mappings("ry", "o", Minimum)]
    リョ,

    #[mora_mappings("ry", "u", Minimum)]
    リュ,

    #[mora_mappings("ry", "a", Minimum)]
    リャ,

    #[mora_mappings("ry", "e", Minimum)]
    リェ,

    #[mora_mappings("ry", "i", Minimum)]
    リィ,

    #[mora_mappings("r", "i", Minimum)]
    リ,

    #[mora_mappings("r", "a", Minimum)]
    ラ,

    #[mora_mappings("y", "o", Minimum)]
    ヨ,

    #[mora_mappings("y", "u", Minimum)]
    ユ,

    #[mora_mappings("y", "a", Minimum)]
    ヤ,

    #[mora_mappings("m", "o", Minimum)]
    モ,

    #[mora_mappings("m", "e", Minimum)]
    メ,

    #[mora_mappings("m", "u", Minimum)]
    ム,

    #[mora_mappings("my", "o", Minimum)]
    ミョ,

    #[mora_mappings("my", "u", Minimum)]
    ミュ,

    #[mora_mappings("my", "a", Minimum)]
    ミャ,

    #[mora_mappings("my", "e", Minimum)]
    ミェ,

    #[mora_mappings("my", "i", Minimum)]
    ミィ,

    #[mora_mappings("m", "i", Minimum)]
    ミ,

    #[mora_mappings("m", "a", Minimum)]
    マ,

    #[mora_mappings("p", "o", Minimum)]
    ポ,

    #[mora_mappings("b", "o", Minimum)]
    ボ,

    #[mora_mappings("h", "o", Minimum)]
    ホ,

    #[mora_mappings("p", "e", Minimum)]
    ペ,

    #[mora_mappings("b", "e", Minimum)]
    ベ,

    #[mora_mappings("h", "e", Minimum)]
    ヘ,

    #[mora_mappings("p", "u", Minimum)]
    プ,

    #[mora_mappings("b", "u", Minimum)]
    ブ,

    #[mora_mappings("f", "o", Minimum)]
    フォ,

    #[mora_mappings("f", "e", Minimum)]
    フェ,

    #[mora_mappings("f", "i", Minimum)]
    フィ,

    #[mora_mappings("f", "a", Minimum)]
    ファ,

    #[mora_mappings("f", "u", Minimum)]
    フ,

    #[mora_mappings("py", "o", Minimum)]
    ピョ,

    #[mora_mappings("py", "u", Minimum)]
    ピュ,

    #[mora_mappings("py", "a", Minimum)]
    ピャ,

    #[mora_mappings("py", "e", Minimum)]
    ピェ,

    #[mora_mappings("py", "i", Minimum)]
    ピィ,

    #[mora_mappings("p", "i", Minimum)]
    ピ,

    #[mora_mappings("by", "o", Minimum)]
    ビョ,

    #[mora_mappings("by", "u", Minimum)]
    ビュ,

    #[mora_mappings("by", "a", Minimum)]
    ビャ,

    #[mora_mappings("by", "e", Minimum)]
    ビェ,

    #[mora_mappings("by", "i", Minimum)]
    ビィ,

    #[mora_mappings("b", "i", Minimum)]
    ビ,

    #[mora_mappings("hy", "o", Minimum)]
    ヒョ,

    #[mora_mappings("hy", "u", Minimum)]
    ヒュ,

    #[mora_mappings("hy", "a", Minimum)]
    ヒャ,

    #[mora_mappings("hy", "e", Minimum)]
    ヒェ,

    #[mora_mappings("hy", "i", Minimum)]
    ヒィ,

    #[mora_mappings("h", "i", Minimum)]
    ヒ,

    #[mora_mappings("p", "a", Minimum)]
    パ,

    #[mora_mappings("b", "a", Minimum)]
    バ,

    #[mora_mappings("h", "a", Minimum)]
    ハ,

    #[mora_mappings("n", "o", Minimum)]
    ノ,

    #[mora_mappings("n", "e", Minimum)]
    ネ,

    #[mora_mappings("n", "u", Minimum)]
    ヌ,

    #[mora_mappings("ny", "o", Minimum)]
    ニョ,

    #[mora_mappings("ny", "u", Minimum)]
    ニュ,

    #[mora_mappings("ny", "a", Minimum)]
    ニャ,

    #[mora_mappings("ny", "e", Minimum)]
    ニェ,

    #[mora_mappings("ny", "i", Minimum)]
    ニィ,

    #[mora_mappings("n", "i", Minimum)]
    ニ,

    #[mora_mappings("n", "a", Minimum)]
    ナ,

    #[mora_mappings("d", "u", Minimum)]
    ドゥ,

    #[mora_mappings("d", "o", Minimum)]
    ド,

    #[mora_mappings("t", "u", Minimum)]
    トゥ,

    #[mora_mappings("t", "o", Minimum)]
    ト,

    #[mora_mappings("dy", "o", Minimum)]
    デョ,

    #[mora_mappings("dy", "u", Minimum)]
    デュ,

    #[mora_mappings("dy", "a", Minimum)]
    デャ,

    #[mora_mappings("dy", "e", Minimum)]
    デェ,

    #[mora_mappings("d", "i", Minimum)]
    ディ,

    #[mora_mappings("d", "e", Minimum)]
    デ,

    #[mora_mappings("ty", "o", Minimum)]
    テョ,

    #[mora_mappings("ty", "u", Minimum)]
    テュ,

    #[mora_mappings("ty", "a", Minimum)]
    テャ,

    #[mora_mappings("ty", "e", Minimum)]
    テェ,

    #[mora_mappings("t", "i", Minimum)]
    ティ,

    #[mora_mappings("t", "e", Minimum)]
    テ,

    #[mora_mappings("ts", "o", Minimum)]
    ツォ,

    #[mora_mappings("ts", "e", Minimum)]
    ツェ,

    #[mora_mappings("ts", "i", Minimum)]
    ツィ,

    #[mora_mappings("ts", "a", Minimum)]
    ツァ,

    #[mora_mappings("ts", "u", Minimum)]
    ツ,

    #[mora_mappings("", "cl", Minimum)]
    ッ,

    #[mora_mappings("ch", "o", Minimum)]
    チョ,

    #[mora_mappings("ch", "u", Minimum)]
    チュ,

    #[mora_mappings("ch", "a", Minimum)]
    チャ,

    #[mora_mappings("ch", "e", Minimum)]
    チェ,

    #[mora_mappings("ch", "i", Minimum)]
    チ,

    #[mora_mappings("d", "a", Minimum)]
    ダ,

    #[mora_mappings("t", "a", Minimum)]
    タ,

    #[mora_mappings("z", "o", Minimum)]
    ゾ,

    #[mora_mappings("s", "o", Minimum)]
    ソ,

    #[mora_mappings("z", "e", Minimum)]
    ゼ,

    #[mora_mappings("s", "e", Minimum)]
    セ,

    #[mora_mappings("z", "i", Minimum)]
    ズィ,

    #[mora_mappings("z", "u", Minimum)]
    ズ,

    #[mora_mappings("s", "i", Minimum)]
    スィ,

    #[mora_mappings("s", "u", Minimum)]
    ス,

    #[mora_mappings("j", "o", Minimum)]
    ジョ,

    #[mora_mappings("j", "u", Minimum)]
    ジュ,

    #[mora_mappings("j", "a", Minimum)]
    ジャ,

    #[mora_mappings("j", "e", Minimum)]
    ジェ,

    #[mora_mappings("j", "i", Minimum)]
    ジ,

    #[mora_mappings("sh", "o", Minimum)]
    ショ,

    #[mora_mappings("sh", "u", Minimum)]
    シュ,

    #[mora_mappings("sh", "a", Minimum)]
    シャ,

    #[mora_mappings("sh", "e", Minimum)]
    シェ,

    #[mora_mappings("sh", "i", Minimum)]
    シ,

    #[mora_mappings("z", "a", Minimum)]
    ザ,

    #[mora_mappings("s", "a", Minimum)]
    サ,

    #[mora_mappings("g", "o", Minimum)]
    ゴ,

    #[mora_mappings("k", "o", Minimum)]
    コ,

    #[mora_mappings("g", "e", Minimum)]
    ゲ,

    #[mora_mappings("k", "e", Minimum)]
    ケ,

    #[mora_mappings("gw", "a", Minimum)]
    グヮ,

    #[mora_mappings("gw", "o", Minimum)]
    グォ,

    #[mora_mappings("gw", "e", Minimum)]
    グェ,

    #[mora_mappings("gw", "u", Minimum)]
    グゥ,

    #[mora_mappings("gw", "i", Minimum)]
    グィ,

    #[mora_mappings("g", "u", Minimum)]
    グ,

    #[mora_mappings("kw", "a", Minimum)]
    クヮ,

    #[mora_mappings("kw", "o", Minimum)]
    クォ,

    #[mora_mappings("kw", "e", Minimum)]
    クェ,

    #[mora_mappings("kw", "u", Minimum)]
    クゥ,

    #[mora_mappings("kw", "i", Minimum)]
    クィ,

    #[mora_mappings("k", "u", Minimum)]
    ク,

    #[mora_mappings("gy", "o", Minimum)]
    ギョ,

    #[mora_mappings("gy", "u", Minimum)]
    ギュ,

    #[mora_mappings("gy", "a", Minimum)]
    ギャ,

    #[mora_mappings("gy", "e", Minimum)]
    ギェ,

    #[mora_mappings("gy", "i", Minimum)]
    ギィ,

    #[mora_mappings("g", "i", Minimum)]
    ギ,

    #[mora_mappings("ky", "o", Minimum)]
    キョ,

    #[mora_mappings("ky", "u", Minimum)]
    キュ,

    #[mora_mappings("ky", "a", Minimum)]
    キャ,

    #[mora_mappings("ky", "e", Minimum)]
    キェ,

    #[mora_mappings("ky", "i", Minimum)]
    キィ,

    #[mora_mappings("k", "i", Minimum)]
    キ,

    #[mora_mappings("g", "a", Minimum)]
    ガ,

    #[mora_mappings("k", "a", Minimum)]
    カ,

    #[mora_mappings("", "o", Minimum)]
    オ,

    #[mora_mappings("", "e", Minimum)]
    エ,

    #[mora_mappings("w", "o", Minimum)]
    ウォ,

    #[mora_mappings("w", "e", Minimum)]
    ウェ,

    #[mora_mappings("w", "u", Minimum)]
    ウゥ,

    #[mora_mappings("w", "i", Minimum)]
    ウィ,

    #[mora_mappings("", "u", Minimum)]
    ウ,

    #[mora_mappings("y", "e", Minimum)]
    イェ,

    #[mora_mappings("", "i", Minimum)]
    イ,

    #[mora_mappings("", "a", Minimum)]
    ア,

    #[mora_mappings("by", "o", Additional)]
    ヴョ,

    #[mora_mappings("by", "u", Additional)]
    ヴュ,

    #[mora_mappings("by", "a", Additional)]
    ヴャ,

    #[mora_mappings("", "o", Additional)]
    ヲ,

    #[mora_mappings("", "e", Additional)]
    ヱ,

    #[mora_mappings("", "i", Additional)]
    ヰ,

    #[mora_mappings("w", "a", Additional)]
    ヮ,

    #[mora_mappings("y", "o", Additional)]
    ョ,

    #[mora_mappings("y", "u", Additional)]
    ュ,

    #[mora_mappings("z", "u", Additional)]
    ヅ,

    #[mora_mappings("j", "o", Additional)]
    ヂョ,

    #[mora_mappings("j", "u", Additional)]
    ヂュ,

    #[mora_mappings("j", "a", Additional)]
    ヂャ,

    #[mora_mappings("j", "e", Additional)]
    ヂェ,

    #[mora_mappings("j", "i", Additional)]
    ヂ,

    #[mora_mappings("gw", "a", Additional)]
    グァ,

    #[mora_mappings("kw", "a", Additional)]
    クァ,

    #[mora_mappings("k", "e", Additional)]
    ヶ,

    #[mora_mappings("y", "a", Additional)]
    ャ,

    #[mora_mappings("", "o", Additional)]
    ォ,

    #[mora_mappings("", "e", Additional)]
    ェ,

    #[mora_mappings("", "u", Additional)]
    ゥ,

    #[mora_mappings("", "i", Additional)]
    ィ,

    #[mora_mappings("", "a", Additional)]
    ァ,
}

const _: () = assert!(MoraKana::COUNT == 187);
const _: () = assert!(MORA_PHONEMES_TO_MORA_KANA.len() < MoraKana::COUNT);
const _: () = assert!(MORA_KANA_TO_MORA_PHONEMES.len() == MoraKana::COUNT);

impl MoraKana {
    /// 同じ音素に対応する`Minimum`の表記を返す。
    pub(super) fn canonical(self) -> Self {
        let (consonant, vowel) = MORA_KANA_TO_MORA_PHONEMES[self];
        let consonant = <&str>::from(consonant);
        let vowel = <&str>::from(vowel);
        MORA_PHONEMES_TO_MORA_KANA[&format!("{consonant}{vowel}")]
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::MORA_KANA_TO_MORA_PHONEMES;

    #[test]
    fn every_mora_kana_maps_to_a_canonical_mora_kana() {
        let mut aliases = Vec::new();

        for (mora_kana, &phonemes) in &MORA_KANA_TO_MORA_PHONEMES {
            let canonical = mora_kana.canonical();

            assert_eq!(phonemes, MORA_KANA_TO_MORA_PHONEMES[canonical]);
            if mora_kana != canonical {
                aliases.push((<&str>::from(mora_kana), <&str>::from(canonical)));
            }
        }

        assert_eq!(
            [
                ("ヴョ", "ビョ"),
                ("ヴュ", "ビュ"),
                ("ヴャ", "ビャ"),
                ("ヲ", "オ"),
                ("ヱ", "エ"),
                ("ヰ", "イ"),
                ("ヮ", "ワ"),
                ("ョ", "ヨ"),
                ("ュ", "ユ"),
                ("ヅ", "ズ"),
                ("ヂョ", "ジョ"),
                ("ヂュ", "ジュ"),
                ("ヂャ", "ジャ"),
                ("ヂェ", "ジェ"),
                ("ヂ", "ジ"),
                ("グァ", "グヮ"),
                ("クァ", "クヮ"),
                ("ヶ", "ケ"),
                ("ャ", "ヤ"),
                ("ォ", "オ"),
                ("ェ", "エ"),
                ("ゥ", "ウ"),
                ("ィ", "イ"),
                ("ァ", "ア"),
            ],
            aliases.as_slice(),
        );
    }
}
