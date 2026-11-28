import { createApp, nextTick, type App } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import LauncherAddAppDialog from "./LauncherAddAppDialog.vue";

let app: App | null = null;

afterEach(() => {
  app?.unmount();
  app = null;
  document.body.innerHTML = "";
});

function mountDialog(overrides: Record<string, unknown> = {}) {
  const root = document.createElement("div");
  document.body.append(root);
  app = createApp(LauncherAddAppDialog, {
    open: true,
    name: "",
    path: "",
    ...overrides,
  });
  app.mount(root);
  return root;
}

describe("LauncherAddAppDialog", () => {
  it("adds a selected application path", () => {
    let addCount = 0;
    mountDialog({
      name: "Trae CN",
      path: String.raw`C:\Users\jdm\AppData\Local\Programs\Trae CN\Trae CN.exe`,
      onAdd: () => {
        addCount += 1;
      },
    });

    document.querySelector<HTMLButtonElement>(".add-app-submit")?.click();

    expect(addCount).toBe(1);
    expect(document.querySelector<HTMLInputElement>(".add-app-name")?.value).toBe("Trae CN");
    expect(document.querySelector<HTMLInputElement>(".add-app-path")?.value).toContain(
      "Trae CN.exe",
    );
  });

  it("disables submit until a path exists", () => {
    mountDialog();

    const submit = document.querySelector<HTMLButtonElement>(".add-app-submit");
    expect(submit?.disabled).toBe(true);
  });

  it("emits browse and closes with Escape", async () => {
    let browseCount = 0;
    let closeCount = 0;
    mountDialog({
      onBrowse: () => {
        browseCount += 1;
      },
      onClose: () => {
        closeCount += 1;
      },
    });

    document.querySelector<HTMLButtonElement>(".add-app-browse")?.click();
    const dialog = document.querySelector<HTMLElement>(".add-app-dialog");
    expect(dialog).not.toBeNull();
    if (dialog) {
      dialog.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      );
    }
    await nextTick();

    expect(browseCount).toBe(1);
    expect(closeCount).toBe(1);
  });
});
