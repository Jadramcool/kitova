interface QuickInputFile {
  name: string;
  mime: string;
  size: number;
  data: string;
}

interface QuickInputPayload {
  id: string;
  types: string[];
  files: QuickInputFile[];
}

function base64Bytes(value: string) {
  const binary = atob(value);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}

/** 取走快捷面板为当前功能准备的一次性图片文件。 */
export async function takeQuickInputFiles(id: string): Promise<File[]> {
  const invoke = window.__TAURI__?.core.invoke;
  if (!invoke) throw new Error("请通过 Kitova 打开图片工具箱");
  const payload = await invoke<QuickInputPayload>("quick_input_take", { id });
  return payload.files
    .filter((file) => file.mime.startsWith("image/"))
    .map(
      (file) =>
        new File([base64Bytes(file.data)], file.name, {
          type: file.mime,
          lastModified: Date.now(),
        }),
    );
}
