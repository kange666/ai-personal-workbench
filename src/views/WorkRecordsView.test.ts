import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createMemoryHistory, createRouter } from "vue-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as backend from "../services/backend";
import WorkRecordsView from "./WorkRecordsView.vue";
vi.mock("../services/backend");
vi.mock("../stores/workbench", () => ({useWorkbenchStore:()=>({tasks:[]})}));
let wrapper: VueWrapper;
const date=new Date().toLocaleDateString("sv-SE");
const summary={totalMinutes:0,estimatedMinutes:0,manualMinutes:0,byProject:[],byType:[],daily:[]} as unknown as backend.WorkSummary;
const activity={date,messageCount:0,publishCount:2,publishesSucceeded:1,conversationCount:0,archivedConversationCount:0,gitCommits:0,totalTokens:0,testRuns:0,testsPassed:0,taskActivityCount:0,knowledgeCount:0} as backend.DailyActivity;
beforeEach(() => {
  vi.resetAllMocks(); Object.defineProperty(document,"visibilityState",{value:"visible",configurable:true});
  vi.mocked(backend.isTauriRuntime).mockReturnValue(true);
  vi.mocked(backend.getHistoryCoverage).mockResolvedValue({firstDate:date} as backend.HistoryCoverage);
  vi.mocked(backend.getWorkSummary).mockResolvedValue(summary);
  vi.mocked(backend.getWorkRecordContext).mockResolvedValue({projects:[],paths:[],commits:[],conversations:[],knowledge:[],taskIds:[]});
  vi.mocked(backend.getDailyActivity).mockResolvedValue([activity]);
  for(const command of [backend.listReports,backend.listWorkSessions,backend.listConversationMetrics,backend.listKnowledge,backend.listTestMenus,backend.listTestRuns]) vi.mocked(command).mockResolvedValue([]);
});
afterEach(() => wrapper?.unmount());
async function render(path="/work-records") {
  const router=createRouter({history:createMemoryHistory(),routes:[{path:"/:pathMatch(.*)*",component:{template:"<div/>"}}]});
  await router.push(path);
  wrapper=mount(WorkRecordsView,{global:{plugins:[router],stubs:{WorkTimeDrawer:true}}});
  await flushPromises(); return router;
}
describe("工作记录按需读取", () => {
  it("日常查询只读索引，明确复制续接才读取该项目菜单",async()=>{
    const writeText=vi.fn(async()=>{});
    const original=Object.getOwnPropertyDescriptor(navigator,"clipboard");
    try {
      Object.defineProperty(navigator,"clipboard",{configurable:true,value:{writeText}});
      vi.mocked(backend.getWorkRecordContext).mockResolvedValue({
        projects:["示例对象"],paths:[],taskIds:[],repositoryPath:"Q:/sample",knowledge:[],
        conversations:[{id:"c1",title:"核对入口权限",time:date}],
        commits:[{id:"abc",title:"校正页面入口",time:date}],
        recentTest:{id:"abc",menuName:"首页",status:"blocked",startedAt:date}
      });
      vi.mocked(backend.listTestMenus).mockResolvedValue([{project:"旧名",sourcePath:"src/Start.vue"}] as backend.TestMenu[]);
      await render("/work-records?project=示例对象&resume=1");
      expect(wrapper.get(".resume-work").text()).toContain("核对入口权限");
      expect(wrapper.get(".resume-work").text()).toContain("校正页面入口");
      expect(backend.listTestMenus).not.toHaveBeenCalled();
      expect(backend.listTestRuns).not.toHaveBeenCalled();
      expect(backend.listKnowledge).not.toHaveBeenCalled();
      expect(wrapper.get(".project-overview").text()).toContain("首页 · 未能执行");
      await wrapper.get(".project-overview header button").trigger("click");
      await flushPromises();
      expect(backend.listTestMenus).toHaveBeenCalledWith("Q:/sample");
      expect(writeText).toHaveBeenCalledWith(expect.stringContaining("src/Start.vue"));
      expect(writeText).toHaveBeenCalledWith(expect.stringContaining("提交 abc · 校正页面入口"));
    } finally {
      if(original) Object.defineProperty(navigator,"clipboard",original);
      else Reflect.deleteProperty(navigator,"clipboard");
    }
  });
  it("带日期和项目的链接仅打开目标日，不被历史起始日覆盖",async()=>{
    vi.mocked(backend.getHistoryCoverage).mockResolvedValue({firstDate:"2025-01-01"} as backend.HistoryCoverage);
    await render("/work-records?date=2026-06-30&project=甲");
    expect(backend.getWorkSummary).toHaveBeenCalledWith("2026-06-30","2026-06-30",false,"甲");
    expect(backend.getHistoryCoverage).not.toHaveBeenCalled();
  });
  it("按项目切换时总工时、每日数据和抽屉只使用选中的项目",async()=>{
    const result=(name:string,minutes:number)=>({...summary,byProject:[{name,minutes}],totalMinutes:minutes,daily:[{date,minutes,estimatedMinutes:minutes,manualMinutes:0}]});
    vi.mocked(backend.getWorkSummary).mockImplementation(async (_start,_end,_refresh,project)=>project==="甲" ? result("甲",120):result("全部",300));
    vi.mocked(backend.listWorkSessions).mockResolvedValue([{date,project:"甲"},{date,project:"乙"}] as backend.WorkSession[]);
    vi.mocked(backend.getDailyActivity).mockImplementation(async (_start,_end,project)=>[{...activity,gitCommits:project==="甲"?1:5,totalTokens:project==="甲"?2000:18000}]);
    await render();
    expect(wrapper.get(".work-record-card header").text()).toContain("5小时");
    await wrapper.get('select[aria-label="项目"]').setValue("甲");await flushPromises();
    expect(backend.getDailyActivity).toHaveBeenLastCalledWith(expect.any(String),expect.any(String),"甲",false);
    expect(wrapper.get(".work-record-summary").text()).toContain("2小时");
    expect(wrapper.get(".work-record-card header").text()).toContain("2小时");
    expect(wrapper.get(".work-record-card header").text()).not.toContain("乙");
    expect(wrapper.get(".record-metrics").text()).toContain("Token 2K");
    expect(wrapper.get(".record-metrics").text()).toContain("Git 1");
    await wrapper.get(".work-record-card header button").trigger("click");
    expect(wrapper.get("work-time-drawer-stub").attributes("project")).toBe("甲");
  });
  it("初次只读，保留无工时的发布日；人工刷新才重算", async () => {
    await render();
    expect(backend.getWorkSummary).toHaveBeenLastCalledWith(expect.any(String),expect.any(String),false);
    expect(wrapper.get(".work-record-card").text()).toContain("发布 2 次 · 成功 1 次");
    expect(wrapper.get(".work-record-card header strong").text()).toBe("0分钟");
    await wrapper.get(".page-header button").trigger("click"); await flushPromises();
    expect(backend.getWorkSummary).toHaveBeenLastCalledWith(expect.any(String),expect.any(String),true);
  });
  it("报告读取失败仍显示活动，并给出错误而非伪装全空", async () => {
    vi.mocked(backend.listReports).mockRejectedValueOnce(new Error("busy"));
    await render();
    expect(wrapper.get(".scan-message.error").text()).toContain("报告");
    expect(wrapper.get(".work-record-card").text()).toContain("发布 2 次");
  });
  it("汇总失败仍保留每日事件，低于一千的用量不显示成零",async()=>{
    vi.mocked(backend.getWorkSummary).mockRejectedValueOnce(new Error("暂时繁忙"));
    vi.mocked(backend.getDailyActivity).mockResolvedValueOnce([{...activity,totalTokens:96}]);
    await render();
    expect(wrapper.get(".work-record-card header").text()).toContain("工时未读取");
    expect(wrapper.get(".work-record-card").text()).toContain("Token 96");
    expect(wrapper.find(".work-record-summary").exists()).toBe(false);
  });
  it("加载中多个来源更新只追加一次重算，不并发整页查询", async () => {
    let finish!: (value:backend.WorkSummary)=>void;
    vi.mocked(backend.getWorkSummary).mockReturnValueOnce(new Promise(resolve=>{finish=resolve;}));
    await render();
    expect(wrapper.find(".work-record-summary").exists()).toBe(false);
    expect(wrapper.text()).not.toContain("没有符合筛选条件");
    expect(wrapper.text()).toContain("正在读取工作记录");
    window.dispatchEvent(new CustomEvent("workbench-codex-data-updated")); window.dispatchEvent(new CustomEvent("workbench-codex-data-updated"));
    expect(backend.getWorkSummary).toHaveBeenCalledTimes(1);
    finish(summary); await flushPromises();
    expect(backend.getWorkSummary).toHaveBeenCalledTimes(2);
    expect(backend.getWorkSummary).toHaveBeenLastCalledWith(expect.any(String),expect.any(String),true);
  });
});
