import type { TapdCodexJob } from "../services/backend";

export function needsVerification(job?: TapdCodexJob) {
  return Boolean(job?.reviewSteps?.some(step => step.key === "tapd" && step.state === "unknown"));
}

export function pendingLocalSteps(job: TapdCodexJob) {
  if (job.reviewStatus !== "accepted") return [];
  return (job.reviewSteps || []).filter(step => step.key !== "tapd" && ["pending", "failed"].includes(step.state));
}

export function reviewSummary(job: TapdCodexJob) {
  if (needsVerification(job)) return "回写待核对";
  if (job.reviewStatus !== "accepted") return "";
  const pending = pendingLocalSteps(job);
  if (pending.length) return "已归档，待补做" + pending.map(step => step.label).join("、");
  return job.reviewSteps?.find(step => step.state === "skipped")?.detail || "已归档";
}

export const reviewState = { pending: "待整理", failed: "失败", done: "完成", skipped: "跳过", unknown: "待核对" };
