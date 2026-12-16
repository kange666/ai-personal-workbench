import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createPinia } from "pinia";
import { RouterView, createMemoryHistory, createRouter } from "vue-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReportRecord } from "../services/backend";

const backend = vi.hoisted(() => ({
  listReports: vi.fn(),
  generateReport:vi.fn(),
  listTasks:vi.fn(async()=>[]),
  saveTask: vi.fn(),
  summarizeReportWithAi: vi.fn(),
  saveReportDraft: vi.fn(),
  saveReport: vi.fn(),
  reportEditorData: vi.fn(),
  listProjectProfiles: vi.fn(async()=>[]),
}));

vi.mock("../services/backend", async (importOriginal) => ({
  ...await importOriginal<typeof import("../services/backend")>(),
  ...backend,
  isTauriRuntime: () => true,
}));

import ReportsView from "./ReportsView.vue";

const originalContent = "# 2026年第36周工作总结\n\n## 项目工作总结\n\n### client\n\n- 新增相关方管理模块\n- 多模块接口增加 deptId 参数";
let wrapper: VueWrapper;

async function renderView(report: ReportRecord,extras:ReportRecord[] = []) {
  backend.listReports.mockResolvedValue([report,...extras]);
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: "/reports", component: ReportsView }],
  });
  await router.push("/reports");
  await router.isReady();
  wrapper = mount(RouterView, {
    attachTo: document.body,
    global: { plugins: [createPinia(), router] },
  });
  await flushPromises();
}

beforeEach(() => {
  vi.resetAllMocks();
  backend.saveTask.mockResolvedValue(undefined);
  backend.summarizeReportWithAi.mockResolvedValue(
    "- 相关方管理功能开发完成\n- 修改多模块 deptId 参数逻辑",
  );
});

afterEach(() => wrapper?.unmount());

describe("报告 AI 总结", () => {
  const make=(id:string):ReportRecord=>({id,title:id,contentMarkdown:"内容 "+id,aiSummary:"",reportType:"daily",periodStart:"2026-06-01",periodEnd:"2026-06-01",createdAt:"2026-06-01",updatedAt:"2026-06-01",status:"draft"});
  const click=async(label:string)=>{await wrapper.findAll("button").find(b=>b.text().includes(label))!.trigger("click");await flushPromises();};
  it("目录分批展示，检索未打开过的正文再按编号读取，掉线后可重试",async()=>{
    const data=Array.from({length:63},(_,i)=>({...make("日报"+i),bodyLoaded:false,contentMarkdown:""}));
    const first={...data[0],bodyLoaded:true,contentMarkdown:"首篇内容"};
    const last={...data[62],bodyLoaded:true,contentMarkdown:"只有最后的成果"};
    backend.listReports.mockResolvedValueOnce(data).mockResolvedValueOnce([first]);
    await renderView(data[0],data.slice(1));
    expect(wrapper.findAll(".list-panel button.active")).toHaveLength(1);
    expect(wrapper.get(".list-panel").text()).not.toContain("日报62");
    expect(wrapper.get(".markdown-paper").text()).toContain("首篇内容");
    backend.listReports.mockResolvedValueOnce([data[62]]).mockRejectedValueOnce(new Error("暂不可用")).mockResolvedValueOnce([last]);
    await wrapper.get(".report-filter input").setValue("最后的成果");
    await vi.waitFor(()=>expect(wrapper.get(".report-paper").text()).toContain("暂不可用"));
    await wrapper.get(".report-paper .operation-notice button").trigger("click");
    await flushPromises();
    expect(backend.listReports).toHaveBeenCalledWith({keyword:"最后的成果",metadataOnly:true});
    expect(backend.listReports).toHaveBeenLastCalledWith({id:"日报62"});
    expect(wrapper.get(".markdown-paper").text()).toContain("只有最后的成果");
  });

  it("编辑后直接生成要等草稿写入成功，写入失败仍可继续编辑",async()=>{
    const record=make("等待暂存");
    let reject!:(e:unknown)=>void;
    backend.saveReportDraft.mockImplementationOnce(()=>new Promise((_,fail)=>{reject=fail;})).mockResolvedValue(undefined);
    backend.generateReport.mockResolvedValue({...record,hasCandidate:true});
    await renderView(record);
    await click("✎ 编辑");
    await wrapper.get(".report-editor textarea").setValue("留住这段修改");
    await click("生成报告");
    expect(backend.saveReportDraft).toHaveBeenCalledTimes(1);
    expect(backend.generateReport).not.toHaveBeenCalled();
    reject(new Error("本机忙"));await flushPromises();
    expect(backend.generateReport).not.toHaveBeenCalled();
    expect(wrapper.text()).toContain("暂停操作");
    expect((wrapper.get(".report-editor textarea").element as HTMLTextAreaElement).value).toBe("留住这段修改");
    await click("生成报告");
    expect(backend.saveReportDraft).toHaveBeenCalledTimes(2);
    expect(backend.generateReport).toHaveBeenCalledTimes(1);
  });

  it("全局报告加载完整正文后，章节项目筛选仍能命中",async()=>{
    const report={...make("跨项目日报"),sectionProjects:[],bodyLoaded:true,contentMarkdown:"### 示例项目\n- 条目一"};
    await renderView(report);
    const projectSelect=wrapper.get('.report-filter select:last-child');
    await projectSelect.setValue("示例项目");
    expect(wrapper.get(".markdown-paper").text()).toContain("条目一");
  });

  it("筛选跳往下一份报告时，编辑内容仍按原编号保留和保存",async()=>{
    const a=make("甲日报"),b=make("乙日报");
    backend.saveReportDraft.mockResolvedValue(undefined);
    backend.saveReport.mockImplementation(async report=>report);
    backend.reportEditorData.mockResolvedValue({report:a,versions:[]});
    await renderView(a,[b]);
    await click("✎ 编辑");
    await wrapper.get(".report-editor textarea").setValue("甲单独的修订内容");
    const search=wrapper.get(".report-filter input");
    await search.setValue("乙日报");await flushPromises();
    expect(backend.saveReportDraft).toHaveBeenCalledWith("甲日报",expect.objectContaining({contentMarkdown:"甲单独的修订内容"}));
    expect(wrapper.find(".report-editor").exists()).toBe(false);
    expect(wrapper.get(".markdown-paper").text()).toContain("内容 乙日报");
    await search.setValue("");await flushPromises();await click("甲日报");
    await click("继续草稿");
    expect((wrapper.get(".report-editor textarea").element as HTMLTextAreaElement).value).toBe("甲单独的修订内容");
    await click("保存修改");
    expect(backend.saveReport).toHaveBeenCalledWith(expect.objectContaining({id:"甲日报",contentMarkdown:"甲单独的修订内容"}),undefined);
    expect(b.contentMarkdown).toBe("内容 乙日报");
  });

  it("候选稿可以选择性补充，原正文和摘要在确认前不变",async()=>{
    const report={...make("项目日报"),hasCandidate:true,aiSummary:"已有摘要"};
    const candidate={...report,updatedAt:"2026-06-02",contentMarkdown:"### 甲\n- 新证据\n- 其他证据",aiSummary:""};
    backend.reportEditorData.mockResolvedValue({report,candidate,versions:[]});
    backend.saveReport.mockImplementation(async item=>item);
    await renderView(report);
    await click("合并新证据");
    await wrapper.get(".report-differences input").setValue(true);
    await click("仅补充所选");
    expect(backend.saveReport).not.toHaveBeenCalled();
    const value=(wrapper.get(".report-editor textarea").element as HTMLTextAreaElement).value;
    expect(value).toContain("内容 项目日报");expect(value).toContain("新证据");expect(value).not.toContain("其他证据");
    await click("保存修改");
    expect(backend.saveReport).toHaveBeenCalledWith(expect.objectContaining({aiSummary:"已有摘要"}),"2026-06-02");
  });
  it("把 DeepSeek 总结展示在独立模块中，并保留原报告正文", async () => {
    const report: ReportRecord = {
      id: "report-1",
      reportType: "weekly",
      periodStart: "2026-08-31",
      periodEnd: "2026-09-06",
      title: "2026年第36周工作总结",
      contentMarkdown: originalContent,
      aiSummary: "",
      status: "draft",
      createdAt: "2026-09-04T00:00:00Z",
      updatedAt: "2026-09-04T00:00:00Z",
    };
    await renderView(report);

    expect(wrapper.text()).toContain("原报告内容不会被替换");
    expect(wrapper.text()).toContain("新增相关方管理模块");
    expect(wrapper.text()).not.toContain("AI 润色");

    const summaryButton = wrapper.findAll("button").find(button => button.text().includes("AI 总结"));
    expect(summaryButton).toBeTruthy();
    await summaryButton!.trigger("click");
    await flushPromises();

    expect(backend.summarizeReportWithAi).toHaveBeenCalledWith("report-1");
    expect(wrapper.get(".report-ai-summary").text()).toContain("相关方管理功能开发完成");
    expect(wrapper.get(".report-ai-summary").text()).toContain("修改多模块 deptId 参数逻辑");
    expect(wrapper.text()).toContain("新增相关方管理模块");
    expect(report.contentMarkdown).toBe(originalContent);
  });
});
