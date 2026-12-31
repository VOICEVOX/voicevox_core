# 歌唱音声合成

[VOICEVOX コア ユーザーガイド]と同じ手順で環境構築ができているものとします。

歌唱音声合成を行うためにはまず[`Score`]（楽譜）を用意します。

```py
from voicevox_core import Note, Score

score = Score(
    [
        Note(15, ""),
        Note(45, "ド", key=60),
        Note(45, "レ", key=62),
        Note(45, "ミ", key=64),
        Note(15, ""),
    ],
)
```

Rust API, C API, Java APIでは`Score`は以下のようなJSONで表現できます。

```json
{
  "notes": [
    { "key": null, "frame_length": 15, "lyric": "" },
    { "key": 60, "frame_length": 45, "lyric": "ド" },
    { "key": 62, "frame_length": 45, "lyric": "レ" },
    { "key": 64, "frame_length": 45, "lyric": "ミ" },
    { "key": null, "frame_length": 15, "lyric": "" }
  ]
}
```

`Score`中の[`Note`]には音符と休符があります。[`Score.notes`]の最初のノートは休符にします。

[`Note.lyric`]と[`Note.key`]に次の値を設定します。

- 音符の場合:
    - `Note.lyric`: 一つのモーラを表すひらがな/カタカナで歌詞を設定（例: `"ド"`, `"ファ"`）。
    - `Note.key`: MIDIのnote numberで音階を設定（例: C4なら`60`）。
- 休符の場合:
    - `Note.lyric`: 空文字列を設定。
    - `Note.key`: `null`/`None`を設定。

[`Note.frame_length`]には、秒数に93.75をかけて端数を調整したものを設定します。
（例: 125BPM (_**B**eats **P**er **M**inute_)における一拍は、93.75\[フレーム/秒\] / (125\[拍/分\] / 60\[秒/分\]) = `45`\[フレーム/拍\]）。

[`Synthesizer.create_sing_frame_audio_query`]で`Score`から[`FrameAudioQuery`]を生成します。
指定できる`style_id`は、[種類]が`"singing_teacher"`か`"sing"`であるスタイルの`id`です。

```py
SINGING_TEACHER = 6000  # 波音リツ（ノーマル）
frame_audio_query = synthesizer.create_sing_frame_audio_query(
    score, SINGING_TEACHER
)
```

[`Synthesizer.frame_synthesis`]で音声合成してWAVデータを生成します。
`frame_synthesis`で指定できる`style_id`は、種類が`"frame_decode"`か`"sing"`であるスタイルの`id`です。

```py
SINGER = 3000  # 四国めたん（あまあま）
wav = synthesizer.frame_synthesis(frame_audio_query, SINGER)
```

## サンプリングレート

`frame_synthesis`の前に`FrameAudioQuery.output_sampling_rate`を明示的に設定しないと、不要なアップサンプリングまたはダウンサンプリングがされることがあります。歴史的経緯により`FrameAudioQuery`の生成時には"singing teacher"のサンプリングレートが使われるためです。

```py
with VoiceModelFile.open("./path/to/s0.vvm") as vvm:
    humming_sampling_rate = vvm.sampling_rate  # 24kHz
    synthesizer.load_voice_model(vvm)

with VoiceModelFile.open("./path/to/s1.vvm") as vvm:
    song_sampling_rate = vvm.sampling_rate  # 48kHz
    synthesizer.load_voice_model(vvm)

SINGING_TEACHER = 6001  # 小夜/SAYO（ソング・ノーマル）
SINGER = 3008  # 春日部つむぎ（ハミング・ノーマル）

frame_audio_query = synthesizer.create_sing_frame_audio_query(
    score, SINGING_TEACHER
)

# 不要なアップサンプリングを防ぐ
assert frame_audio_query.output_sampling_rate == song_sampling_rate
frame_audio_query.output_sampling_rate = humming_sampling_rate  # 48kHz → 24kHz

wav = synthesizer.frame_synthesis(frame_audio_query, SINGER)
```

## 子音の侵食

`Score.notes`から`FrameAudioQuery.phonemes`を生成する際、`Note.lyric`は子音と母音に分割されます。このときの母音の開始位置は、ノートの開始位置と同じになるように調整されます。子音は母音より前に位置するため、子音は一つ前のノートを侵食します。

例えば冒頭の`Score`の例からは次のようにフレームが分割されます。

```json
{
  "phonemes": [
    { "phoneme": "pau", "frame_length": 13 },
    { "phoneme": "d", "frame_length": 2 },
    { "phoneme": "o", "frame_length": 39 },
    { "phoneme": "r", "frame_length": 6 },
    { "phoneme": "e", "frame_length": 40 },
    { "phoneme": "m", "frame_length": 5 },
    { "phoneme": "i", "frame_length": 45 },
    { "phoneme": "pau", "frame_length": 15 },
  ],
  …
}
```

図示するとこうなります。

```
    15                    45                             45                             45                   15
+----------+------------------------------+------------------------------+------------------------------+----------+
|          |              do              |              re              |              mi              |          | ノート列
+----------+------------------------------+------------------------------+------------------------------+----------+
.          .                              .                              .                              .          .
.          .                              .                              .                              .          .
.          .                              .                              .                              .          .
+--------+-+-------------------------+----+--------------------------+---+------------------------------+----------+
|        |d|            o            | r  |            e             | m |              i               |          | 音素列
+--------+-+-------------------------+----+--------------------------+---+------------------------------+----------+
    13    2             39             6               40              5                45                   15
```

## ノートID

`FrameAudioQuery`を生成するとき、[`Note.id`]の文字列が[`FramePhoneme.note_id`]にコピーされます。歌唱音声には影響しません。

## 音素ごとの乱数シード

[`FrameAudioQuery`]が生成されるとき、[`FramePhoneme.seeding`]がランダムに設定されます。基本周波数と音量の生成を決定論的なものにするためのものです。

詳細はAPIドキュメントをご覧ください。

## 音域調整

`singing_teacher`のスタイルと`frame_decode`のスタイルでは得意な音域が異なることがあります。その場合はうまく歌うために音域を調整します。この調整は[VOICEVOXエディタの音域調整機能]と同じ。

```py
KEY_RANGE_ADJUSTMENT = -4  # "四国めたん（あまあま）"の場合

for note in score.notes:
    if note.key is not None:
        note.key -= KEY_RANGE_ADJUSTMENT

frame_audio_query = synthesizer.create_sing_frame_audio_query(score, SINGING_TEACHER)

frame_audio_query.f0 = [
    f0 * 2 ** (KEY_RANGE_ADJUSTMENT / 12) for f0 in frame_audio_query.f0
]
```

## 歌唱音声合成の流れ

歌唱音声合成の流れを図にするとこのようになります。

```mermaid
flowchart TD;
  score[<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Score">Score</a>]
    -->|<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.create_sing_frame_audio_query">Synthesizer.create_sing_frame_audio_query</a>| frame-audio-query[
      <a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FrameAudioQuery">FrameAudioQuery</a>
    ]
    -->|<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.frame_synthesis">Synthesizer.frame_synthesis</a>| WAV形式の音声
```

詳細な流れは次になります。

```mermaid
%%{init: {"flowchart": {"wrappingWidth": 1000}}}%%
flowchart TD;
  score[<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Score">Score</a>]
    -->|<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.create_sing_frame_audio_query">Synthesizer.create_sing_frame_audio_query</a>内の内部処理<br>（Synthesizerによらない処理）| phase1[
      #40;Score, <a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FrameAudioQuery">FrameAudioQuery</a>#41;
      ただし以下が未設定
      ・ <a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FrameAudioQuery.f0">FrameAudioQuery.f0</a>
      ・ <a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FrameAudioQuery.volume">FrameAudioQuery.volume</a>
      ・ <a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FramePhoneme.frame_length">FramePhoneme.frame_length</a>
    ]
    -->|Synthesizer.create_sing_frame_audio_query内の内部処理<br>（子音の長さを推論）| phase2[
      #40;Score, FrameAudioQuery#41;
      ただし以下が未設定
      ・ FrameAudioQuery.f0
      ・ FrameAudioQuery.volume
    ]
    -->|<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.create_sing_frame_f0">Synthesizer.create_sing_frame_f0</a>| phase3[
      #40;Score, FrameAudioQuery#41;
      ただし以下が未設定
      ・ FrameAudioQuery.volume
    ]
    -->|<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.create_sing_frame_volume">Synthesizer.create_sing_frame_volume</a>| phase4[
      #40;Score, FrameAudioQuery#41;
    ]
    --> phase5[
      FrameAudioQuery
    ]
    -->|<a href="https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.frame_synthesis">Synthesizer.frame_synthesis</a>| WAV形式の音声
  style phase1 text-align: left
  style phase2 text-align: left
  style phase3 text-align: left
```

[VOICEVOX コア ユーザーガイド]: ./usage.md
[`Score`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Score
[`Score.notes`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Score.notes
[`Note`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Note
[`Note.lyric`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Note.lyric
[`Note.key`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Note.key
[`Note.frame_length`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Note.frame_length
[`Note.id`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Note.id
[`FrameAudioQuery`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FrameAudioQuery
[`FramePhoneme.note_id`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FramePhoneme.note_id
[`FramePhoneme.seeding`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.FramePhoneme.seeding
[シード値]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.Seeding.seed
[種類]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/index.html#voicevox_core.StyleType
[VOICEVOXエディタの音域調整機能]: https://voicevox.hiroshiba.jp/how_to_use/#音域調整
[`Synthesizer.create_sing_frame_audio_query`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.create_sing_frame_audio_query
[`Synthesizer.frame_synthesis`]: https://voicevox.github.io/voicevox_core/apis/python_api/autoapi/voicevox_core/blocking/index.html#voicevox_core.blocking.Synthesizer.frame_synthesis
