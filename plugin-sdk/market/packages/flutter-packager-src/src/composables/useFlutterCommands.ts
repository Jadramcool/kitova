import { computed } from "vue";
import {
  commandsForProject,
  createId,
  defaultCommands,
  defaultCommandForProject,
  defaultWindowsCommand,
} from "../lib/model";
import type {
  BuildCommand,
  FlutterProject,
  PackagerStore,
} from "../types";

interface Options {
  store: PackagerStore;
  getProject: () => FlutterProject | null;
  notify: (message: string, tone?: "ok" | "err" | "muted") => void;
}

export function useFlutterCommands(options: Options) {
  const commands = computed(() =>
    commandsForProject(options.store, options.getProject()),
  );
  const selectedCommand = computed(() => {
    const project = options.getProject();
    if (!project) return null;
    const id = options.store.selectedCommandByProject[project.path];
    return commands.value.find((command) => command.id === id) ?? commands.value[0] ?? null;
  });
  const defaultCommand = computed(() =>
    defaultCommandForProject(options.store, options.getProject()),
  );

  function ensureProjectCommands(project = options.getProject()): BuildCommand[] {
    if (!project) return [];
    if (!options.store.commandsByProject[project.path]?.length) {
      options.store.commandsByProject[project.path] = defaultCommands();
    }
    if (!options.store.selectedCommandByProject[project.path]) {
      options.store.selectedCommandByProject[project.path] =
        options.store.commandsByProject[project.path][0].id;
    }
    if (!options.store.defaultCommandByProject[project.path]) {
      options.store.defaultCommandByProject[project.path] =
        options.store.selectedCommandByProject[project.path];
    }
    return options.store.commandsByProject[project.path];
  }

  function selectCommand(id: string): void {
    const project = options.getProject();
    if (project) options.store.selectedCommandByProject[project.path] = id;
  }

  function setDefaultCommand(id: string): void {
    const project = options.getProject();
    if (!project) return;
    if (!ensureProjectCommands(project).some((command) => command.id === id)) return;
    options.store.defaultCommandByProject[project.path] = id;
  }

  function addCommand(): void {
    const project = options.getProject();
    if (!project) return;
    const list = ensureProjectCommands(project);
    const command: BuildCommand = {
      id: createId("command"),
      name: `自定义命令 ${list.length + 1}`,
      command: "flutter --version",
    };
    list.push(command);
    selectCommand(command.id);
  }

  function deleteCommand(id: string): void {
    const project = options.getProject();
    if (!project) return;
    const list = ensureProjectCommands(project).filter((command) => command.id !== id);
    if (!list.length) list.push(defaultWindowsCommand());
    options.store.commandsByProject[project.path] = list;
    if (options.store.selectedCommandByProject[project.path] === id) {
      options.store.selectedCommandByProject[project.path] = list[0].id;
    }
    if (options.store.defaultCommandByProject[project.path] === id) {
      options.store.defaultCommandByProject[project.path] = list[0].id;
    }
  }

  function updateCommand(id: string, patch: Partial<BuildCommand>): void {
    const command = ensureProjectCommands().find((item) => item.id === id);
    if (command) Object.assign(command, patch);
  }

  function resetCommands(): void {
    const project = options.getProject();
    if (!project) return;
    const list = defaultCommands();
    options.store.commandsByProject[project.path] = list;
    options.store.selectedCommandByProject[project.path] = list[0].id;
    options.store.defaultCommandByProject[project.path] = list[0].id;
    options.notify("已恢复默认命令", "muted");
  }

  return {
    commands,
    selectedCommand,
    defaultCommand,
    ensureProjectCommands,
    selectCommand,
    setDefaultCommand,
    addCommand,
    deleteCommand,
    updateCommand,
    resetCommands,
  };
}
