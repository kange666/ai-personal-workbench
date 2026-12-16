// 错误可能来自 Git、HTTP 或本地运行器。显示和复制时使用同一份已脱敏文本。
export function publicError(text: string) {
  return text
    .replace(/(https?:\/\/)[^\s/?#]+@/gi, "$1")
    .replace(/(https?:\/\/[^\s?]+)\?[^\s]+/gi, "$1?…")
    .replace(/\b(authorization|set-cookie|cookie)\s*[:=]\s*[^\r\n]+/gi,"$1=***")
    .replace(/\b(bearer|basic)\s+[-a-z0-9_.+/=]+/gi,"$1 ***")
    .replace(/(["']?\b(?:access[_-]?token|refresh[_-]?token|token|api[_-]?key|secret|password|passwd|private[_-]?key)\b["']?\s*[:=]\s*)("[^"]*"|'[^']*'|[^\s&;,}]+)/gi, "$1***")
    .replace(/\b(?:gh[pousr]_|github_pat_|sk-)[A-Za-z0-9_-]{12,}/g, "***");
}
export async function copyReason(error:string) {
  try { await navigator.clipboard.writeText(publicError(error)); return "已复制"; }
  catch { return "无法复制，请手动选择"; }
}
