import { expect, it } from "vitest";
import type { TokenTrendPoint, WorkSummary } from "../services/backend";
import { highSessionRatio, tokenCost, tokenPeriods } from "./tokenPeriods";

it("推理计入输出时不重复计价，独立统计时仍包含推理",()=>{
  const usage={inputTokens:600_000,cachedInputTokens:200_000,outputTokens:400_000,reasoningOutputTokens:250_000,totalTokens:1_000_000};
  expect(tokenCost(usage,1,0.25,4)).toBeCloseTo(2.05);
  expect(tokenCost({...usage,outputTokens:150_000},1,0.25,4)).toBeCloseTo(2.05);
});

it("异常会话提醒不将空会话算入均值",()=>{
  const scope={totalTokens:300,conversationCount:8,missingUsage:5};
  expect(highSessionRatio(scope,290)).toBe(0);
  expect(highSessionRatio({...scope,missingUsage:4},225)).toBe(3);
  expect(highSessionRatio({...scope,missingUsage:4},224)).toBe(0);
});

it("按本地周一和月初比较，对齐上月实际天数",()=>{
  const input=[["2026-02-28",4],["2026-03-01",7],["2026-03-23",8],["2026-03-24",15],["2026-03-25",20],["2026-03-30",9],["2026-03-31",100]];
  const rows=input.map(([date,totalTokens])=>({date,totalTokens})) as TokenTrendPoint[];
  const work={daily:[{date:"2026-03-31",minutes:120},{date:"2026-03-01",minutes:30}]} as WorkSummary;
  const {periods,highUsage}=tokenPeriods(rows,work,new Date(2026,2,31,0,1));
  expect(periods.map(p=>[p.current,p.previous,p.minutes])).toEqual([[100,9,120],[109,23,120],[159,4,150]]);
  expect(periods[2].previousEnd).toBe("2026-02-28");
  expect(highUsage).toBe(true);
});

it("上个周期没有用量时不显示虚假的增幅，数据不足不报异常",()=>{
  const row={date:"2026-01-01",totalTokens:2} as TokenTrendPoint;
  const {periods,highUsage}=tokenPeriods([row],undefined,new Date(2026,0,1));
  expect(periods[2].previousStart).toBe("2025-12-01");
  expect(periods[0].ratio).toBeNull();
  expect(periods[1].minutes).toBeUndefined();
  expect(highUsage).toBe(false);
});
