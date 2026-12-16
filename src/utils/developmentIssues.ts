import type { ComputedRef, InjectionKey } from "vue";
export type DevelopmentIssue = {
  id:string;
  title:string;
  detail:string;
  tone:"danger" | "warning";
  to:string | { path:string; query:Record<string,string> };
};

// 首页和右栏共用一次轮询结果，避免两套异常判断。
export const developmentIssues:InjectionKey<ComputedRef<DevelopmentIssue[]>>=Symbol("developmentIssues");
export function syncTarget(id:string): DevelopmentIssue["to"] {
  if (id.startsWith("api:")) return {path:"/api-docs",query:{source:id.slice(4),history:"1"}};
  if (id.startsWith("tapd:")) return {path:"/tapd",query:{project:id.slice(5)}};
  const targets:Record<string,string>={
    "codex-scan":"/tokens","git-scan":"/projects","history-sync":"/reports","reports":"/reports",
    "knowledge-sync":"/knowledge","suggestions":"/inbox","notifications":"/inbox",
    "tapd-sync":"/tapd","parity":"/testing","videos":"/videos","weekly-audit":"/testing",
  };
  return targets[id] || {path:"/settings",query:{section:"sync"}};
}
