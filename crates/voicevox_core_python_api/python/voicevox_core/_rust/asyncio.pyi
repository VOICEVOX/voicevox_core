from collections.abc import AsyncIterator
from os import PathLike
from typing import TYPE_CHECKING, NoReturn, SupportsFloat, Union
from uuid import UUID

if TYPE_CHECKING:
    from voicevox_core import (
        AccelerationMode,
        AccentPhrase,
        AudioQuery,
        CharacterMeta,
        FrameAudioQuery,
        OnExistingVoiceModelId,
        Score,
        StyleId,
        SupportedDevices,
        UserDictWord,
        VoiceModelId,
    )
    from voicevox_core._rust import AudioFeature, AudioFeatureSlice

class VoiceModelFile:
    """
    音声モデルファイル。"""

    def __new__(cls, *args: object, **kwargs: object) -> NoReturn: ...
    @staticmethod
    async def open(path: str | PathLike[str]) -> VoiceModelFile:
        """
        VVMファイルを開く。

        Parameters
        ----------
        path
            VVMファイルへのパス。
        """
        ...
    def __repr__(self) -> str: ...
    async def close(self) -> None:
        """
        VVMファイルを閉じる。

        このメソッドが呼ばれた段階で :attr:`Synthesizer.load_voice_model`
        からのアクセスが継続中の場合、アクセスが終わるまで待つ。
        """
        ...
    @property
    def id(self) -> VoiceModelId:
        """
        ID。

        詳細は :class:`voicevox_core.VoiceModelId` を参照。

        :attr:`close` および :attr:`__aexit__` の後でも利用可能。
        """
        ...
    @property
    def metas(self) -> list[CharacterMeta]:
        """
        メタ情報。

        この中身を書き換えても、 ``VoiceModelFile`` としての動作には影響しない。

        :attr:`close` および :attr:`__aexit__` の後でも利用可能。
        """
        ...
    @property
    def sampling_rate(self) -> int:
        """
        音声のサンプリングレート。

        将来的には :class:`voicevox_core.StyleMeta` が持つようになる予定。仕様は
        `VOICEVOX/voicevox_project#105 <https://github.com/VOICEVOX/voicevox_project/issues/105>`__ にて策定中。

        :attr:`close` および :attr:`__aexit__` の後でも利用可能。
        """
        ...
    async def __aenter__(self) -> "VoiceModelFile": ...
    async def __aexit__(self, exc_type, exc_value, traceback) -> None: ...

class Onnxruntime:
    """
    ONNX Runtime。

    シングルトンであり、インスタンスは高々一つ。

    .. code-block::

        ort1 = await Onnxruntime.load_once()
        ort2 = Onnxruntime.get()
        assert ort2
        assert ort2 is ort1

    .. code-block::

        ort = await voicevox_core.asyncio.Onnxruntime.load_once()
        assert voicevox_core.blocking.Onnxruntime.get()
    """

    # ここの定数値が本物と合致するかどうかは、test_type_stub_consts.pyで担保する。

    LIB_MIN_REQUIRED_MINOR_VERSION: int = 17
    """必要なONNX Runtime 1.xの最小マイナーバージョン。"""

    LIB_MAX_SUPPORTED_MINOR_VERSION: int = 29
    """サポートされるONNX Runtime 1.xの最大マイナーバージョン。"""

    LIB_RECOMMENDED_NAME: str = "voicevox_onnxruntime"
    """推奨されるONNX Runtimeのライブラリ名。"""

    LIB_RECOMMENDED_VERSION: str = "1.23.2"
    """推奨されるONNX Runtimeのバージョン。"""

    LIB_RECOMMENDED_VERSIONED_FILENAME: str
    """
    :attr:`LIB_RECOMMENDED_NAME` と :attr:`LIB_RECOMMENDED_VERSION` からなる動的ライブラリのファイル名。

    WindowsとAndroidでは :attr:`LIB_RECOMMENDED_UNVERSIONED_FILENAME` と同じ。
    """

    LIB_RECOMMENDED_UNVERSIONED_FILENAME: str
    """:attr:`LIB_RECOMMENDED_NAME` からなる動的ライブラリのファイル名。"""

    def __new__(cls, *args: object, **kwargs: object) -> NoReturn: ...
    @staticmethod
    def get() -> Union["Onnxruntime", None]:
        """
        インスタンスが既に作られているならそれを得る。

        作られていなければ ``None`` を返す。
        """
        ...
    @staticmethod
    async def load_once(
        *, filename: str = LIB_RECOMMENDED_VERSIONED_FILENAME
    ) -> "Onnxruntime":
        """
        ONNX Runtimeをロードして初期化する。

        対象のONNX Runtimeのマイナーバージョンは :attr:`LIB_MIN_REQUIRED_MINOR_VERSION`
        以上でなくてはならない。 :attr:`LIB_MAX_SUPPORTED_MINOR_VERSION`
        より大きい場合は警告を出す。

        一度成功したら、以後は引数を無視して同じインスタンスを返す。

        Parameters
        ----------
        filename
            ONNX Runtimeのファイル名（モジュール名）もしくはファイルパス。
            ``dlopen``/`LoadLibraryExW
            <https://learn.microsoft.com/en-us/windows/win32/api/libloaderapi/nf-libloaderapi-loadlibraryexw>`_
            の引数に使われる。
        """
        ...
    def __repr__(self) -> str: ...
    def supported_devices(self) -> SupportedDevices:
        """
        このライブラリで利用可能なデバイスの情報を取得する。
        """
        ...

class OpenJtalk:
    """
    テキスト解析器としてのOpen JTalk。
    """

    def __new__(cls, *args: object, **kwargs: object) -> NoReturn: ...
    @staticmethod
    async def new(open_jtalk_dict_dir: str | PathLike[str]) -> "OpenJtalk":
        """
        ``OpenJTalk`` を生成する。

        Parameters
        ----------
        open_jtalk_dict_dir
            Open JTalkの辞書ディレクトリ。
        """
        ...
    def __repr__(self) -> str: ...
    async def use_user_dict(self, user_dict: UserDict) -> None:
        """
        ユーザー辞書を設定する。

        この関数を呼び出した後にユーザー辞書を変更した場合は、再度この関数を呼ぶ必要がある。

        Parameters
        ----------
        user_dict
            ユーザー辞書。
        """
        ...
    async def analyze(self, text: str) -> list[AccentPhrase]:
        """
        日本語のテキストを解析する。

        Parameters
        ----------
        text
            日本語のテキスト。
        """
        ...

class SynthesisStream(AsyncIterator[bytes]):
    """
    音声合成を都度行うことで、WAVデータを分割で返す :class:`AsyncIterator`。

    :attr:`Synthesizer.streaming_synthesis` により作られる。
    """

    def __new__(cls, *args: object, **kwargs: object) -> NoReturn: ...
    def __length_hint__(self) -> int: ...
    def __aiter__(self) -> "SynthesisStream": ...
    async def __anext__(self) -> bytes:
        """
        :class:`AsyncIterator` として要素を返す。

        Raises
        ------
        StopAsyncIteration
            要素が無い場合。
        RunModelError
            推論に失敗した、または推論結果が異常だった場合。
        """
        ...
    def __repr__(self) -> str: ...
    def __enter__(self) -> "SynthesisStream": ...
    def __exit__(self, exc_type, exc_value, traceback) -> None: ...
    def clear(self) -> None:
        """このイテレータの要素をすべて捨てて空にする。"""
        ...

class Synthesizer:
    """
    音声シンセサイザ。

    Parameters
    ----------
    onnxruntime
        ONNX Runtime。
    open_jtalk
        Open JTalk。
    acceleration_mode
        ハードウェアアクセラレーションモード。
    cpu_num_threads
        CPU利用数を指定。0を指定すると環境に合わせたCPUが利用される。未調査ではあるが、物理コアの数+1とするのが適切な可能性がある
        (`VOICEVOX/voicevox_core#902 <https://github.com/VOICEVOX/voicevox_core/issues/902>`_)。
    """

    def __init__(
        self,
        onnxruntime: Onnxruntime,
        open_jtalk: OpenJtalk,
        *,
        acceleration_mode: AccelerationMode = "AUTO",
        cpu_num_threads: int = 0,
    ) -> None: ...
    def __repr__(self) -> str: ...
    async def __aenter__(self) -> "Synthesizer": ...
    async def __aexit__(self, exc_type, exc_value, traceback) -> None: ...
    @property
    def onnxruntime(self) -> Onnxruntime:
        """ONNX Runtime。"""
        ...
    @property
    def open_jtalk(self) -> OpenJtalk:
        """Open JTalk。"""
        ...
    @property
    def is_gpu_mode(self) -> bool:
        """ハードウェアアクセラレーションがGPUモードかどうか。"""
        ...
    def metas(self) -> list[CharacterMeta]:
        """メタ情報。"""
        ...
    async def load_voice_model(
        self,
        model: VoiceModelFile,
        *,
        on_existing: OnExistingVoiceModelId = "ERROR",
    ) -> None:
        """
        モデルを読み込む。

        Parameters
        ----------
        model
            読み込むモデル。
        on_existing
            同じ ``id`` の :class:`VoiceModelFile` が既に読み込まれていたときのふるまい。
        """
        ...
    def unload_voice_model(self, voice_model_id: VoiceModelId | UUID) -> None:
        """
        指定された音声モデルをこの ``Synthesizer`` から取り除く。

        音声モデルを取り除くことでメモリが解放される。ただし以下の条件を満たす場合、満たさなくなるまでメモリは解放されない。

        - 指定された音声モデルを使った処理が実行中。
        - 指定された音声モデルを使った :class:`SynthesisStream` が、空ではない状態で存在している。

        Parameters
        ----------
        voice_model_id
            音声モデルID。

        Raises
        ------
        ModelNotFoundError
            指定された音声モデルがこの ``Synthesizer`` になかった場合。
        """
        ...
    def is_loaded_voice_model(self, voice_model_id: VoiceModelId | UUID) -> bool:
        """
        指定したvoice_model_idのモデルが読み込まれているか判定する。

        Parameters
        ----------
        voice_model_id
            音声モデルID。

        Returns
        -------
        モデルが読み込まれているかどうか。
        """
        ...
    async def create_audio_query_from_kana(
        self,
        kana: str,
        style_id: StyleId | int,
    ) -> AudioQuery:
        """
        AquesTalk風記法から :class:`AudioQuery` を生成する。

        Parameters
        ----------
        kana
            AquesTalk風記法。
        style_id
            スタイルID。

        Returns
        -------
        スタイルとテキストから生成された :class:`AudioQuery` 。
        """
        ...
    async def create_audio_query(
        self,
        text: str,
        style_id: StyleId | int,
    ) -> AudioQuery:
        """
        日本語のテキストから :class:`AudioQuery` を生成する。

        :func:`create_accent_phrases` と |from-accent-phrases|_
        が一体になったショートハンド。詳細は `テキスト音声合成の流れ
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md>`_
        を参照。

        .. |from-accent-phrases| replace:: ``AudioQuery.from_accent_phrases()``
        .. _from-accent-phrases: ../index.html#voicevox_core.AudioQuery.from_accent_phrases

        Parameters
        ----------
        text
            UTF-8の日本語テキスト。
        style_id
            スタイルID。

        Returns
        -------
        スタイルとテキストから生成された :class:`AudioQuery` 。
        """
        ...
    async def create_accent_phrases_from_kana(
        self,
        kana: str,
        style_id: StyleId | int,
    ) -> list[AccentPhrase]:
        """
        AquesTalk風記法からAccentPhrase（アクセント句）の配列を生成する。

        Parameters
        ----------
        kana
            AquesTalk風記法。
        style_id
            スタイルID。

        Returns
        -------
        :class:`AccentPhrase` の配列。
        """
        ...
    async def create_accent_phrases(
        self,
        text: str,
        style_id: StyleId | int,
    ) -> list[AccentPhrase]:
        """
        日本語のテキストからAccentPhrase（アクセント句）の配列を生成する。

        :func:`OpenJtalk.analyze` と :func:`replace_mora_data`
        が一体になったショートハンド。詳細は `テキスト音声合成の流れ
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md>`_
        を参照。

        Parameters
        ----------
        text
            UTF-8の日本語テキスト。
        style_id
            スタイルID。

        Returns
        -------
        :class:`AccentPhrase` の配列。
        """
        ...
    async def replace_mora_data(
        self,
        accent_phrases: list[AccentPhrase],
        style_id: StyleId | int,
    ) -> list[AccentPhrase]:
        """
        アクセント句の音高・音素長を変更した新しいアクセント句の配列を生成する。

        元のアクセント句の音高・音素長は変更されない。

        :func:`replace_phoneme_length` と :func:`replace_mora_pitch`
        が一体になったショートハンド。詳細は `テキスト音声合成の流れ
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md>`_
        を参照。

        Parameters
        ----------
        accent_phrases:
            変更元のアクセント句。
        style_id:
            スタイルID。

        Returns
        -------
        新しいアクセント句の配列。
        """
        ...
    async def replace_phoneme_length(
        self,
        accent_phrases: list[AccentPhrase],
        style_id: StyleId | int,
    ) -> list[AccentPhrase]:
        """
        アクセント句の音素長を変更した新しいアクセント句の配列を生成する。

        元のアクセント句の音素長は変更されない。

        Parameters
        ----------
        accent_phrases
            変更元のアクセント句。
        style_id
            スタイルID。
        """
        ...
    async def replace_mora_pitch(
        self,
        accent_phrases: list[AccentPhrase],
        style_id: StyleId | int,
    ) -> list[AccentPhrase]:
        """
        アクセント句の音高を変更した新しいアクセント句の配列を生成する。

        元のアクセント句の音高は変更されない。

        Parameters
        ----------
        accent_phrases
            変更元のアクセント句。
        style_id
            スタイルID。
        """
        ...
    async def create_audio_feature(
        self,
        audio_query: AudioQuery,
        style_id: StyleId | int,
        *,
        enable_interrogative_upspeak: bool = True,
    ) -> AudioFeature:
        """
        :class:`AudioQuery` から中間表現である :class:`AudioFeature` を生成する。

        :attr:`audio_query.output_sampling_rate <voicevox_core.AudioQuery.output_sampling_rate>`
        が ``24000`` 以外の値の場合 ``logging.WARNING``
        レベルのログを出す。 :meth:`render` は ``output_sampling_rate``
        に従って音声をリサンプルするが、リサンプルされた区間をつなぎ合わせると音が途切れることがある。次の破壊的変更リリースから
        ``output_sampling_rate``
        を無視するようになる予定。リサンプリングをしながらストリーミング音声合成を行いたいときは
        :meth:`streaming_synthesis` を使うこと。

        .. warning::

            ストリーミング音声合成には他にもいくつか注意事項がある。ユーザーガイドの
            `ストリーミング音声合成 <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/usage.md#ストリーミング音声合成>`_
            を参照。

        Parameters
        ----------
        audio_query
            :class:`AudioQuery` 。
        style_id
            スタイルID。
        enable_interrogative_upspeak
            疑問文の調整を有効にするかどうか。

        Returns
        -------
        :class:`AudioFeature` 。
        """
        ...
    async def render(self, audio: AudioFeatureSlice | AudioFeature) -> bytes:
        """
        :class:`AudioFeatureSlice` からPCM形式の音声バイナリを生成する。

        :meth:`create_audio_feature` の説明の通り、現時点では
        :attr:`AudioQuery.output_sampling_rate <voicevox_core.AudioQuery.output_sampling_rate>`
        に合わせて出力をリサンプルする。ただし次の破壊的変更リリースから ``output_sampling_rate``
        を無視するようになる予定。

        Parameters
        ----------
        audio
            :class:`AudioFeatureSlice`。

        Returns
        -------
        signed 16-bit little endianのPCMデータ。
        """
        ...
    async def synthesis(
        self,
        audio_query: AudioQuery,
        style_id: StyleId | int,
        *,
        enable_interrogative_upspeak: bool = True,
        cancellable: bool = False,
    ) -> bytes:
        """
        :class:`AudioQuery` から音声合成する。

        ``cancellable``
        を有効化しない限り、非同期タスクとしてキャンセルしても終わるまで停止しない。

        Parameters
        ----------
        audio_query
            :class:`AudioQuery` 。
        style_id
            スタイルID。
        enable_interrogative_upspeak
            疑問文の調整を有効にするかどうか。
        cancellable
            音声モデルの実行をキャンセル可能にするかどうか。このオプションを有効にすると、負荷がかかっている状況下でハングする可能性がある。そのためデフォルトでは無効化されている。
            `VOICEVOX/voicevox_core#968 <https://github.com/VOICEVOX/voicevox_core/issues/968>`_ を参照。

        Returns
        -------
        WAVデータ。
        """
        ...
    # FIXME: <../../test/test_type_stub_consts.py>で実物のsignatureと比較する。
    async def streaming_synthesis(
        self,
        audio_query: AudioQuery,
        style_id: StyleId | int,
        *,
        start_offset: SupportsFloat = 0.0,
        segment_length: SupportsFloat = 0.3,
        enable_interrogative_upspeak: bool = True,
    ) -> SynthesisStream:
        """
        :class:`AudioQuery <voicevox_core.AudioQuery>` からストリーミングで音声合成する。

        このメソッド自体の実行は一瞬で終わる。

        このメソッドが返す :class:`SynthesisStream`
        は最初に必ず、WAVデータの先頭部分を示す44バイトのデータを返す。このときエラーが送出されることはない。Pythonの
        :mod:`wave`
        のようなツールを利用するなどすれば情報を読み取ることができる。音声をリアルタイムに再生するだけなら多くの場合この44バイトのデータは不要。

        ２番目以降の要素から ``s16le``
        形式の音声波形が始まる。要素が要求されていない間は音声合成が行われない。そのため例えば再生バッファへの書き込みがスレッドを長時間ブロックする場合に、滞りなく音声合成し続けるためにFIFOキューなどを利用しなければならないことがある。このような対処を１行で行えるAPIを
        `#1467 <https://github.com/VOICEVOX/voicevox_core/issues/1467>`_ で議論中。

        .. warning::

            ストリーミング音声合成には他にもいくつか注意事項がある。ユーザーガイドの
            `ストリーミング音声合成 <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/usage.md#ストリーミング音声合成>`_
            を参照。

        Parameters
        ----------
        audio_query
            :class:`AudioQuery <voicevox_core.AudioQuery>`。
        style_id
            スタイルID。
        start_offset
            音声の開始位置。単位は秒。``0.0 <= start_offset * FRAME_RATE <= frame_length``
            でなければならない。ここで ``frame_length`` は

            .. code-block::

                audio_query.frame_length(
                    enable_interrogative_upspeak=enable_interrogative_upspeak,
                )

            で得られるものとする。
        segment_length
            一度に合成する音声の長さ。単位は秒。``0.5 < segment_length * FRAME_RATE``
            でなければならない。
        enable_interrogative_upspeak
            疑問文の調整を有効にするかどうか。この値を ``False``
            にすることで上記の ``frame_length`` が小さくなる場合があることに注意。

        Returns
        -------
        :class:`SynthesisStream`。

        Raises
        ------
        ValueError
            - ``0.0 <= start_offset * FRAME_RATE <= frame_length``
              を満たさない場合。ここで ``frame_length`` は

              .. code-block::

                  audio_query.frame_length(
                      enable_interrogative_upspeak=enable_interrogative_upspeak,
                  )

              で得られるものとする。
            - ``0.5 < segment_length * FRAME_RATE`` を満たさない場合。
        InvalidQueryError
            ``audio_query`` が :attr:`不正 <voicevox_core.AudioQuery.validate>` な場合。
        StyleNotFoundError
            ``style_id`` に対応するスタイルが見つからないか、そのスタイルが
            :attr:`"streaming_talk" <voicevox_core.StyleType>` に対応していない場合。
        RunModelError
            推論に失敗した、または推論結果が異常だった場合。

        Examples
        --------

        >>> STYLE_ID: voicevox_core.StyleId
        >>> synth: voicevox_core.asyncio.Synthesizer
        >>> query: voicevox_core.AudioQuery
        >>>
        >>> # ストリームの作成は一瞬。
        >>> stream = await synth.streaming_synthesis(query, STYLE_ID)
        >>>
        >>> # 最初の要素はWAVの先頭部分で、音声波形本体の手前まで。
        >>> _wav_header = await anext(stream)
        >>>
        >>> # 少しずつ音声合成。デフォルトでは28フレーム ≒ 0.3秒ずつ生成。
        >>> async for pcm in stream:
        ...     _do_something(pcm)

        >>> from voicevox_core import FRAME_RATE
        >>>
        >>> frame_length = query.frame_length()
        >>> if frame_length < 2:
        ...     raise RuntimeError("unimplemented")
        >>>
        >>> stream = await synth.streaming_synthesis(
        ...     query,
        ...     STYLE_ID,
        ...     segment_length=(frame_length + 0.5) / FRAME_RATE / 2.0,  # ２分割
        ... )
        >>> _wav_header, segment1, segment2 = [elm async for elm in stream]

        >>> stream = await synth.streaming_synthesis(
        ...     query,
        ...     STYLE_ID,
        ...     segment_length=0.5 / FRAME_RATE,  # 0.005333333333333333
        ... )
        Traceback (most recent call last):
        ValueError: `segment_length * 93.75` must be greater than `0.5`

        >>> # WAVデータ先頭部分の中身を見る場合
        >>> wav_header = _wav_header
        >>>
        >>> import struct
        >>> import wave
        >>> from io import BytesIO
        >>>
        >>> with BytesIO(wav_header) as buf, wave.open(buf, "rb") as h:
        ...     assert h.getnchannels() == (2 if query.output_stereo else 1)
        ...     assert h.getsampwidth() == struct.calcsize("h")
        ...     assert h.getframerate() == query.output_sampling_rate
        ...     assert h.getnframes() == round(
        ...         query.frame_length() * query.output_sampling_rate / FRAME_RATE
        ...     )
        ...     assert h.readframes(1) == b""
        """
        ...
    async def tts_from_kana(
        self,
        kana: str,
        style_id: StyleId | int,
        *,
        enable_interrogative_upspeak: bool = True,
        cancellable: bool = False,
    ) -> bytes:
        """
        AquesTalk風記法から音声合成を行う。

        ``cancellable``
        を有効化しない限り、非同期タスクとしてキャンセルしても終わるまで停止しない。

        Parameters
        ----------
        kana
            AquesTalk風記法。
        style_id
            スタイルID。
        enable_interrogative_upspeak
            疑問文の調整を有効にするかどうか。
        cancellable
            音声モデルの実行をキャンセル可能にするかどうか。このオプションを有効にすると、負荷がかかっている状況下でハングする可能性がある。そのためデフォルトでは無効化されている。
            `VOICEVOX/voicevox_core#968 <https://github.com/VOICEVOX/voicevox_core/issues/968>`_ を参照。
        """
        ...
    async def tts(
        self,
        text: str,
        style_id: StyleId | int,
        *,
        enable_interrogative_upspeak: bool = True,
        cancellable: bool = False,
    ) -> bytes:
        """
        日本語のテキストから音声合成を行う。

        :func:`create_audio_query` と :func:`synthesis`
        が一体になったショートハンド。詳細は `テキスト音声合成の流れ
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/tts-process.md>`_
        を参照。

        ``cancellable``
        を有効化しない限り、非同期タスクとしてキャンセルしても終わるまで停止しない。

        Parameters
        ----------
        text
            UTF-8の日本語テキスト。
        style_id
            スタイルID。
        enable_interrogative_upspeak
            疑問文の調整を有効にするかどうか。
        cancellable
            音声モデルの実行をキャンセル可能にするかどうか。このオプションを有効にすると、負荷がかかっている状況下でハングする可能性がある。そのためデフォルトでは無効化されている。
            `VOICEVOX/voicevox_core#968 <https://github.com/VOICEVOX/voicevox_core/issues/968>`_ を参照。

        Returns
        -------
        WAVデータ。
        """
        ...
    async def create_sing_frame_audio_query(
        self,
        score: Score,
        style_id: StyleId | int,
    ) -> FrameAudioQuery:
        """
        |blocking-synthesizer-create-sing-frame-audio-query-score|_ から |blocking-synthesizer-create-sing-frame-audio-query-frame-audio-query| を作成する。

        詳細はユーザーガイド `歌唱音声合成
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md>`_
        を参照。

        .. code-block::

            from voicevox_core import Note, Score

            SINGING_TEACHER = 6000

            SCORE = Score(
                [
                    Note(15, ""),
                    Note(45, "ド", key=60),
                    Note(45, "レ", key=62),
                    Note(45, "ミ", key=64),
                    Note(15, ""),
                ],
            )

            frame_audio_query = await synthesizer.create_sing_frame_audio_query(
                SCORE, SINGING_TEACHER
            )

        .. |blocking-synthesizer-create-sing-frame-audio-query-score| replace:: 楽譜
        .. _blocking-synthesizer-create-sing-frame-audio-query-score: ../index.html#voicevox_core.Score
        .. |blocking-synthesizer-create-sing-frame-audio-query-frame-audio-query| replace:: 歌唱音声合成用のクエリ
        .. _blocking-synthesizer-create-sing-frame-audio-query-frame-audio-query: ../index.html#voicevox_core.FrameAudioQuery
        """
        ...
    async def create_sing_frame_f0(
        self,
        score: Score,
        frame_audio_query: FrameAudioQuery,
        style_id: StyleId | int,
    ) -> list[float]:
        """
        |blocking-synthesizer-create-sing-frame-f0-score|_ と |blocking-synthesizer-create-sing-frame-f0-frame-audio-query| から、フレームごとの基本周波数を生成する。

        詳細はユーザーガイド `歌唱音声合成
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md>`_
        を参照。

        .. code-block::

            SINGING_TEACHER = 6000

            frame_audio_query = await synthesizer.create_sing_frame_audio_query(
                score, SINGING_TEACHER
            )

            # `Note.key`や`FramePhoneme.frame_length`を変更
            for note in score.notes:
                if note.key is not None:
                    note.key += 1

            new_f0 = await synthesizer.create_sing_frame_f0(
                score, frame_audio_query, SINGING_TEACHER
            )
            frame_audio_query.f0 = new_f0

        .. |blocking-synthesizer-create-sing-frame-f0-score| replace:: 楽譜
        .. _blocking-synthesizer-create-sing-frame-f0-score: ../index.html#voicevox_core.Score
        .. |blocking-synthesizer-create-sing-frame-f0-frame-audio-query| replace:: 歌唱音声合成用のクエリ
        .. _blocking-synthesizer-create-sing-frame-f0-frame-audio-query: ../index.html#voicevox_core.FrameAudioQuery
        """
        ...
    async def create_sing_frame_volume(
        self,
        score: Score,
        frame_audio_query: FrameAudioQuery,
        style_id: StyleId | int,
    ) -> list[float]:
        """
        |blocking-synthesizer-create-sing-frame-volume-score|_ と |blocking-synthesizer-create-sing-frame-volume-frame-audio-query| から、フレームごとの音量を生成する。

        詳細はユーザーガイド `歌唱音声合成
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md>`_
        を参照。

        .. code-block::

            SINGING_TEACHER = 6000

            frame_audio_query = await synthesizer.create_sing_frame_audio_query(
                score, SINGING_TEACHER
            )

            # `Note.key`や`FramePhoneme.frame_length`を変更
            for note in score.notes:
                if note.key is not None:
                    note.key += 1

            new_f0 = await synthesizer.create_sing_frame_f0(
                score, frame_audio_query, SINGING_TEACHER
            )
            frame_audio_query.f0 = new_f0

            new_volume = await synthesizer.create_sing_frame_volume(
                score, frame_audio_query, SINGING_TEACHER
            )
            frame_audio_query.volume = new_volume

        .. |blocking-synthesizer-create-sing-frame-volume-score| replace:: 楽譜
        .. _blocking-synthesizer-create-sing-frame-volume-score: ../index.html#voicevox_core.Score
        .. |blocking-synthesizer-create-sing-frame-volume-frame-audio-query| replace:: 歌唱音声合成用のクエリ
        .. _blocking-synthesizer-create-sing-frame-volume-frame-audio-query: ../index.html#voicevox_core.FrameAudioQuery
        """
        ...
    async def frame_synthesis(
        self,
        frame_audio_query: FrameAudioQuery,
        style_id: StyleId | int,
        *,
        cancellable: bool = False,
    ) -> bytes:
        """
        歌唱音声合成を行う。

        詳細はユーザーガイド `歌唱音声合成
        <https://github.com/VOICEVOX/voicevox_core/blob/main/docs/guide/user/song.md>`_
        を参照。

        ``cancellable``
        を有効化しない限り、非同期タスクとしてキャンセルしても終わるまで停止しない。

        .. code-block::

            SINGER = 3000

            wav = await synthesizer.frame_synthesis(frame_audio_query, SINGER)
        """
        ...
    async def close(self) -> None: ...

class UserDict:
    """ユーザー辞書。"""

    def to_dict(self) -> dict[UUID, UserDictWord]:
        """このオプジェクトを :class:`dict` に変換する。"""
        ...
    def __init__(self) -> None: ...
    def __repr__(self) -> str: ...
    async def load(self, path: str | PathLike[str]) -> None:
        """ファイルに保存されたユーザー辞書を読み込む。

        Parameters
        ----------
        path
            ユーザー辞書のパス。
        """
        ...
    async def save(self, path: str | PathLike[str]) -> None:
        """
        ユーザー辞書をファイルに保存する。

        Parameters
        ----------
        path
            ユーザー辞書のパス。
        """
        ...
    def add_word(self, word: UserDictWord) -> UUID:
        """
        単語を追加する。

        Parameters
        ----------
        word
            追加する単語。

        Returns
        -------
        単語のUUID。
        """
        ...
    def update_word(self, word_uuid: UUID, word: UserDictWord) -> None:
        """
        単語を更新する。

        Parameters
        ----------
        word_uuid
            更新する単語のUUID。
        word
            新しい単語のデータ。
        """
        ...
    def remove_word(self, word_uuid: UUID) -> None:
        """
        単語を削除する。

        Parameters
        ----------
        word_uuid
            削除する単語のUUID。
        """
        ...
    def import_dict(self, other: UserDict) -> None:
        """
        ユーザー辞書をインポートする。

        Parameters
        ----------
        other
            インポートするユーザー辞書。
        """
        ...
