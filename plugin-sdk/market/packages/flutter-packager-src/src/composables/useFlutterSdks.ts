import { shallowRef } from "vue";
import { api } from "../api";
import { errorMessage } from "../lib/errors";
import { rootPathKey } from "../lib/model";
import type { FlutterProject, FlutterSdkInfo, PackagerStore } from "../types";

export function useFlutterSdks(
  store: PackagerStore,
  getProject: () => FlutterProject | null,
  notify: (message: string, tone: "err", timeout: number) => void,
) {
  const available = shallowRef<FlutterSdkInfo[]>([]);
  const adding = shallowRef(false);

  async function discover() {
    try {
      available.value = await api.listSdks([...store.savedSdkPaths]);
    } catch (error) {
      notify("读取 Flutter SDK 列表失败：" + errorMessage(error), "err", 7000);
    }
  }

  async function add() {
    const project = getProject();
    if (!project || adding.value) return;
    const previous = store.sdkPathByProject[project.path];
    adding.value = true;
    try {
      const picked = await api.pickFolder("sdk");
      if (!picked.path) return;
      const sdk = await api.resolveSdk(project.path, picked.path);
      const key = rootPathKey(sdk.path);
      if (!store.savedSdkPaths.some((path) => rootPathKey(path) === key)) {
        store.savedSdkPaths.push(sdk.path);
      }
      available.value = [...available.value.filter((item) => rootPathKey(item.path) !== key), sdk];
      if (store.sdkPathByProject[project.path] === previous) {
        store.sdkPathByProject[project.path] = sdk.path;
      }
    } catch (error) {
      notify("添加 Flutter SDK 失败：" + errorMessage(error), "err", 8000);
    } finally {
      adding.value = false;
    }
  }

  return { available, adding, discover, add };
}
