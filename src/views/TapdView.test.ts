import { flushPromises, mount } from "@vue/test-utils";
import { reactive } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import TapdView from "./TapdView.vue";

const api = vi.hoisted(() => ({
  isTauriRuntime: () => true, getTapdStatus: vi.fn(), listRepositoryAssets: vi.fn(), listTapdCodexJobs: vi.fn(),
  listTapdItems: vi.fn(), syncTapdItems: vi.fn(), retryTapdReviewSteps: vi.fn(), reviewTapdCodexJob: vi.fn(),
}));
const confirm = vi.hoisted(() => vi.fn());
const route = reactive({ query: {} as Record<string, string> });
vi.mock("../services/backend", () => api);
vi.mock("vue-router", () => ({ useRoute: () => route }));
vi.mock("../utils/confirm", () => ({ confirmAction: confirm }));

const project = { workspaceId: "123", workspaceName: "测试项目", completionStatus: "已解决", enabled: true };
const item = { id: "45", workspaceId: "123", itemKey: "123:45", title: "样例一", status: "new", statusLabel: "待处理" };
const job = {
  id: "review", workspaceId: item.workspaceId, itemKey: item.itemKey, itemId: item.id, status: "completed",
  reviewStatus: "pending", testRequired: true, testSummary: "项目测试通过", changedFiles: [], reviewNote: "",
};
const remote = { key: "tapd", state: "done", detail: "已解决", label: "已归档" };
const failed = { ...job, reviewStatus: "accepted", reviewSteps: [remote, { key: "git", label: "Git 记录", state: "failed" }] };
const done = { ...failed, reviewSteps: [remote, { key: "report", label: "日报", state: "skipped", detail: "日报已锁定，未修改" }] };

async function open() {
  const wrapper = mount(TapdView, { global: { stubs: { RouterLink: true, NavIcon: true } } });
  await flushPromises();
  return wrapper;
}

describe("TAPD 人工验收", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    route.query = { project: "123", item: "45" };
    api.getTapdStatus.mockResolvedValue({ configured: true, projects: [project, { ...project, workspaceId: "456", repositoryPath: "/demo" }] });
    api.listTapdItems.mockResolvedValue([item, { ...item, title: "样例二", workspaceId: "456", itemKey: "456:45" }]);
    api.listRepositoryAssets.mockResolvedValue([{ name: "client", path: "/demo" }]);
    api.listTapdCodexJobs.mockResolvedValue([job]);
    api.retryTapdReviewSteps.mockResolvedValue(done);
    api.reviewTapdCodexJob.mockResolvedValue(failed);
    confirm.mockResolvedValue(true);
  });
  it("同编号按项目定位，不替未绑定项目选中 client，不因后台同步清空备注", async () => {
    const view = await open();
    expect(view.get(".tapd-drawer h2").text()).toContain("样例一");
    expect((view.get(".tapd-drawer select").element as HTMLSelectElement).value).toBe("");
    await view.get(".tapd-closure textarea").setValue("验收备注");
    window.dispatchEvent(new CustomEvent("tapd-background-synced"));
    await flushPromises();
    expect((view.get(".tapd-closure textarea").element as HTMLTextAreaElement).value).toBe("验收备注");
    route.query = { item: "456:45" };
    await flushPromises();
    expect(view.get(".tapd-drawer h2").text()).toContain("样例二");
    expect((view.get(".tapd-drawer select").element as HTMLSelectElement).value).toBe("/demo");
    route.query = { item: "45" };
    await flushPromises();
    expect(view.find(".tapd-drawer").exists()).toBe(false);
    expect(view.text()).toContain("多个项目存在同一编号");
    view.unmount();
  });
  it("归档后仅重试本地步骤，不能再次确认或继续修改", async () => {
    const view = await open();
    await view.get(".tapd-closure .primary").trigger("click");
    await flushPromises();
    expect(api.reviewTapdCodexJob).toHaveBeenCalledWith(job.id, "accepted", "", false, false, "已解决");
    expect(view.get(".tapd-closure").text()).toContain("已归档，待补做Git 记录");
    expect(view.find(".tapd-closure textarea").exists()).toBe(false);
    await view.get(".tapd-closure button").trigger("click");
    await flushPromises();
    expect(api.retryTapdReviewSteps).toHaveBeenCalledWith(job.id);
    expect(api.reviewTapdCodexJob).toHaveBeenCalledOnce();
    expect(view.get(".tapd-closure").text()).toContain("日报已锁定，未修改");
    expect(view.find(".tapd-pending").exists()).toBe(false);
    view.unmount();
  });
  it("不在最新清单中的中断任务也能核对，不能误触回写或自动同步", async () => {
    api.listTapdItems.mockResolvedValue([]);
    api.listTapdCodexJobs.mockResolvedValue([{ ...job, reviewSteps: [{ ...remote, state: "unknown" }] }]);
    const view = await open();
    expect(api.syncTapdItems).not.toHaveBeenCalled();
    await view.get(".tapd-pending button").trigger("click");
    await flushPromises();
    expect(api.reviewTapdCodexJob).toHaveBeenCalledWith(job.id, "accepted", "", false, true, "已解决");
    expect(confirm).not.toHaveBeenCalled();
    view.unmount();
  });
});
