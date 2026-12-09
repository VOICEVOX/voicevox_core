package jp.hiroshiba.voicevoxcore.exceptions;

/**
 * スタイルIDに対するスタイルが見つからなかった、または機能が不足している。
 *
 * <p>機能が不足している場合、メッセージにはスタイルが持つ機能と操作に必要な機能が示される。
 */
public final class StyleNotFoundException extends IndexOutOfBoundsException {
  public StyleNotFoundException(String message) {
    super(message);
  }

  public StyleNotFoundException(String message, Throwable cause)
      throws UnsupportedOperationException {
    throw new UnsupportedOperationException();
  }
}
