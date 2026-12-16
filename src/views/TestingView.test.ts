import { flushPromises, mount } from "@vue/test-utils";
import { createPinia } from "pinia";
import { createMemoryHistory, createRouter } from "vue-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const backend = vi.hoisted(() => ({
  startTestCaseGeneration: vi.fn(),
  getTestCaseGeneration: vi.fn(),
  listTestCaseGenerations: vi.fn(),
  syncDynamicTestMenus:vi.fn(), recommendTestsFromGit:vi.fn(), listTestRuns:vi.fn(), startTestRun:vi.fn(),
  getTestRun:vi.fn(), confirmAction:vi.fn(),
}));

vi.mock("../utils/confirm", () => ({ confirmAction:backend.confirmAction }));
vi.mock("../services/backend", () => ({
  syncDynamicTestMenus:backend.syncDynamicTestMenus,
  cancelTestRun: vi.fn(),
  deleteTask: vi.fn(),
  getTestCaseGeneration: backend.getTestCaseGeneration,
  getTestRun:backend.getTestRun,
  getTestProject: vi.fn(async (path:string) => ({
    path, name:"client", projectKind:"vue", caseCount:1, pageCount:1, inspected:true,
    menuSources:["https://example.invalid/api/menu/getRouters"], dynamicMenuCount:0,
    capabilities:{mock:true,realApi:true,sourceStyle:true,browserStyle:true}, warnings:[],
  })),
  isTauriRuntime: () => true,
  listFeatureParity: vi.fn(async () => []),
  listTasks: vi.fn(async () => []),
  listTestCaseGenerations: backend.listTestCaseGenerations,
  listTestMenus: vi.fn(async () => [{
    id:"system-post", project:"client", projectPath:"F:/TB-project/client", projectKind:"vue",
    name:"岗位管理", route:"/system/post", sourcePath:"src/views/system/post/index.vue",
    hasCaseFile:true, canCreateCaseFile:false,
    capabilities:{mock:true,realApi:true,sourceStyle:true,browserStyle:true}, tested:false,
  }]),
  listTestProjects: vi.fn(async () => [{
    path:"F:/TB-project/client", name:"client", projectKind:"vue", caseCount:1, pageCount:1,
    capabilities:{mock:true,realApi:true,sourceStyle:true,browserStyle:true}, warnings:[],
  }]),
  listTestRuns:backend.listTestRuns,
  listTestScenarios: vi.fn(async (_path:string, _menu:string, mode:string) => [{ id:`${mode}-1`, title:"页面基础区域正常显示", description:"确认页面可用", mode, defaultSelected:true }]),
  listTestSuites: vi.fn(async () => [{ id:"common-real", name:"公共通用用例", description:"只读检查", kind:"common", readOnly:true }]),
  listToolchains: vi.fn(async () => ({installations:[],conflicts:[]})),
  listWeeklyAudits: vi.fn(async () => []),
  preflightTest: vi.fn(),
  readTestReport: vi.fn(),
  recommendTestsFromGit:backend.recommendTestsFromGit,
  runWeeklyAudit: vi.fn(),
  saveFeatureParityReview: vi.fn(),
  saveTask: vi.fn(),
  scanToolchains: vi.fn(),
  startTestCaseGeneration: backend.startTestCaseGeneration,
  startTestRun:backend.startTestRun,
  syncFeatureParity: vi.fn(),
}));

import TestingView from "./TestingView.vue";

describe("TestingView 专属用例后台生成", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    backend.recommendTestsFromGit.mockResolvedValue([]);
    backend.listTestRuns.mockResolvedValue([]);
    vi.useFakeTimers();
    window.localStorage.clear();
    window.sessionStorage.clear();
    backend.listTestCaseGenerations.mockResolvedValue([]);
    backend.startTestCaseGeneration.mockResolvedValue({
      id:"generation-1", projectPath:"F:\\TB-project\\client", menuId:"system-post", menuName:"岗位管理",
      status:"queued", progressPercent:3, progressMessage:"正在准备 Codex CLI 生成任务", errorMessage:"", createdAt:"2026-09-04T08:00:00Z",
    });
    backend.getTestCaseGeneration.mockResolvedValue({
      id:"generation-1", projectPath:"F:\\TB-project\\client", menuId:"system-post", menuName:"岗位管理",
      status:"running", progressPercent:38, progressMessage:"正在检查页面源码和接口定义", errorMessage:"", createdAt:"2026-09-04T08:00:00Z",
    });
  });

  afterEach(() => vi.useRealTimers());

  it("不自动请求真实菜单，明确选择并确认一次目标地址后才读取", async () => {
    const router = createRouter({ history:createMemoryHistory(), routes:[{path:"/testing",component:TestingView}] });
    await router.push("/testing");
    const wrapper = mount(TestingView, { global:{ plugins:[createPinia(),router], stubs:{TestReportDialog:true} } });
    await flushPromises();
    expect(backend.syncDynamicTestMenus).not.toHaveBeenCalled();
    expect(backend.listTestRuns).toHaveBeenCalledWith(undefined,"F:/TB-project/client",false,true);
    backend.confirmAction.mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    backend.syncDynamicTestMenus.mockResolvedValueOnce(4);
    await wrapper.get(".dynamic-menu button").trigger("click");
    await flushPromises();
    expect(backend.syncDynamicTestMenus).not.toHaveBeenCalled();
    await wrapper.get(".dynamic-menu button").trigger("click");
    await flushPromises();
    expect(backend.syncDynamicTestMenus).toHaveBeenCalledWith("F:/TB-project/client","https://example.invalid/api/menu/getRouters");
    expect(wrapper.text()).toContain("已读取 4 个动态页面");
    wrapper.unmount();
  });

  it("推荐依据保留同路径接口和实际场景，批量运行不会创建配置或读取真实凭据", async () => {
    const router = createRouter({ history:createMemoryHistory(), routes:[{path:"/testing",component:TestingView},{path:"/api-docs",component:{template:"<div/>"}}] });
    await router.push("/testing");
    const page = {menuId:"system-post",project:"client",projectPath:"F:/TB-project/client",menuName:"订单",
      recommendedMode:"source-style",reason:"页面源码变更",executable:true,scenarios:["页面基础区域正常显示"],
      evidence:[{file:"src/api/列表.ts",origin:"最近提交",reason:"页面直接引用该文件"}],
      endpoints:["按地区","按客户"].map((title,id)=>({title,id:String(id),sourceId:"api",method:"POST",path:"/orders"}))};
    backend.recommendTestsFromGit.mockResolvedValue([page,{...page,menuId:"no",executable:false}]);
    backend.startTestRun.mockResolvedValue({status:"passed",menuName:"订单",mode:"source-style",reportMarkdown:"通过"});
    const wrapper = mount(TestingView, { global:{ plugins:[createPinia(),router], stubs:{TestReportDialog:true} } });
    await flushPromises();
    const panel=wrapper.get(".test-recommendations");
    expect(panel.findAll("a").map(link=>link.attributes("href"))).toEqual(["/api-docs?source=api&endpoint=0","/api-docs?source=api&endpoint=1","/api-docs?source=api&endpoint=0","/api-docs?source=api&endpoint=1"]);
    expect(panel.text()).toContain("最近提交");
    expect(panel.text()).toContain("页面基础区域正常显示");
    expect(backend.startTestRun).not.toHaveBeenCalled();
    expect(panel.findAll("input")[1].attributes("disabled")).toBeDefined();
    await panel.get("input").setValue(true);
    await panel.get(".button.primary").trigger("click");
    await flushPromises();
    expect(backend.startTestRun).toHaveBeenCalledWith(expect.objectContaining({
      mode:"source-style",createCaseFile:false,useEnvironmentToken:false,confirmedRealWrite:false,
    }));
    wrapper.unmount();
  });

  it("定位不到指定项目时不切换到其他目录，后续路由可正确打开报告", async () => {
    const router = createRouter({ history:createMemoryHistory(), routes:[{path:"/testing",component:TestingView}] });
    await router.push("/testing?project=missing");
    const wrapper = mount(TestingView, { global:{ plugins:[createPinia(),router], stubs:{TestReportDialog:true} } });
    await flushPromises();
    expect(wrapper.text()).toContain("找不到指定测试项目");
    expect(backend.recommendTestsFromGit).not.toHaveBeenCalled();
    backend.getTestRun.mockResolvedValue({id:"a",projectPath:"F:/TB-project/client",reportMarkdown:"核对通过",mode:"mock",menuName:"页面"});
    await router.push("/testing?run=a");
    await flushPromises();
    expect(backend.getTestRun).toHaveBeenCalledWith("a");
    expect(wrapper.find("test-report-dialog-stub").exists()).toBe(true);
    wrapper.unmount();
  });

  it("点击生成后立即关闭弹框，页面仍可继续操作", async () => {
    const router = createRouter({ history:createMemoryHistory(), routes:[{path:"/testing",component:TestingView}] });
    await router.push("/testing");
    await router.isReady();
    const wrapper = mount(TestingView, { global:{ plugins:[createPinia(),router], stubs:{TestReportDialog:true} } });
    await flushPromises();

    await wrapper.get(".test-table .button.primary").trigger("click");
    await flushPromises();
    await wrapper.get(".test-config-body > label select").setValue("real");
    await flushPromises();
    expect(wrapper.find(".dedicated-case-empty").exists()).toBe(true);

    await wrapper.get(".dedicated-case-empty button").trigger("click");
    await flushPromises();

    expect(backend.startTestCaseGeneration).toHaveBeenCalledWith("F:/TB-project/client", "system-post");
    expect(wrapper.find(".test-config-dialog").exists()).toBe(false);
    expect(wrapper.get(".testing-tabs button").attributes("disabled")).toBeUndefined();
    expect(wrapper.text()).toContain("右侧“正在执行”会显示实时进度");
    wrapper.unmount();
  });
});
