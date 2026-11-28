export interface ContextMenuItem {
  id?: string;
  label?: string;
  icon?: string;
  shortcut?: string;
  kind?: "item" | "separator";
  separator?: boolean;
  disabled?: boolean;
  danger?: boolean;
  checked?: boolean;
  action?: () => void | Promise<void>;
}

export interface ContextMenuPosition {
  x: number;
  y: number;
}
