import type { RuntimeInfo, ScriptLanguage } from "../types/scriptRunner";

export const SCRIPT_EXAMPLES: Record<ScriptLanguage, string> = {
  python: `print("你好，Kitova")\n\nfor i in range(3):\n    print(f"第 {i + 1} 行")\n`,
  node: `console.log("你好，Kitova")\n\nfor (let i = 1; i <= 3; i += 1) {\n  console.log(\`第 \${i} 行\`)\n}\n`,
  powershell: `Write-Output "你好，Kitova"\n\n1..3 | ForEach-Object {\n  Write-Output "第 $_ 行"\n}\n`,
};

export function lineNumbers(code: string) {
  const lines = Math.max(1, code.split("\n").length);
  return Array.from({ length: lines }, (_, index) => index + 1);
}

export function formatRuntimeVersion(info: RuntimeInfo) {
  if (!info.available) return "不可用";
  return info.version || "可用";
}
