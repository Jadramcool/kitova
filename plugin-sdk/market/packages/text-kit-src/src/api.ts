const bridge = () => window.__TAURI__;

function wait(milliseconds: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

function clipboardError(cause: unknown): Error {
  const message = cause instanceof Error ? cause.message : String(cause);
  if (/held by another party|clipboard.*busy/i.test(message)) {
    return new Error("剪贴板正被其他程序占用，无法写入，请稍后重试");
  }
  return new Error(`无法写入剪贴板：${message}`);
}

async function withClipboardRetry<T>(operation: () => Promise<T>): Promise<T> {
  let latest: unknown;
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      return await operation();
    } catch (cause) {
      latest = cause;
      if (attempt === 0) await wait(80);
    }
  }
  throw latest;
}

export async function writeClipboard(text: string): Promise<void> {
  const tauri = bridge();
  try {
    await withClipboardRetry(() =>
      tauri
        ? tauri.core.invoke("clipboard_write", { text })
        : navigator.clipboard.writeText(text),
    );
  } catch (cause) {
    throw clipboardError(cause);
  }
}

export async function takeQuickInput(id: string): Promise<KitovaQuickInputPayload> {
  const tauri = bridge();
  if (!tauri) throw new Error("请通过 Kitova 打开文本工具");
  return tauri.core.invoke<KitovaQuickInputPayload>("quick_input_take", { id });
}
