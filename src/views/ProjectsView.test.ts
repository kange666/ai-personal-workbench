import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createMemoryHistory, createRouter } from "vue-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { GitRepositoryStatus } from "../services/backend";

const backend = vi.hoisted(() => ({
  listRepositoryAssets: vi.fn(), listRunningRepositoryProjects: vi.fn(),
  getGitRepositoryStatus: vi.fn(), switchGitRepositoryBranch: vi.fn(), mergeGitRepositoryBranch: vi.fn(),
  getRepositoryAssetDetails: vi.fn(), fetchGitRepository: vi.fn(),
  getGitRepositoryFileDiff: vi.fn(), discardGitRepositoryChanges: vi.fn(),
  getGitRepositoryCommitFiles: vi.fn(), getGitRepositoryCommitFileDiff: vi.fn(),
  stageGitRepositoryChanges: vi.fn(), smartSyncGitRepository: vi.fn(),
  generateCommitPlan: vi.fn(), commitGitPlanGroup: vi.fn(), pushGitRepository: vi.fn(),
  openRepositoryInEditor: vi.fn(),
}));
vi.mock("../services/backend", async (importOriginal) => ({
  ...await importOriginal<typeof import("../services/backend")>(),
  ...backend, isTauriRuntime: () => true,
}));
import ProjectsView from "./ProjectsView.vue";

const projectPath = "C:/projects/example";
function gitStatus(overrides: Partial<GitRepositoryStatus> = {}): GitRepositoryStatus {
  return {
    repositoryPath: projectPath, currentBranch: "main", branches: ["main", "feature"], remoteBranches: [],
    remoteUrl: "", upstream: "", ahead: 0, behind: 0, userName: "", userEmail: "",
    hasUncommittedChanges: false, mergeInProgress: false, hasWorkbenchStash: false,
    changedFiles: [], credential: { configured: false, username: "", source: "" }, ...overrides,
  };
}
function asset(branch = "main") {
  return {
    path: projectPath, name: "示例项目", isPinned: true, isHidden: false, category: "工具", purpose: "示例",
    defaultBranch: branch, healthLevel: "健康", hasUncommittedChanges: false, changedFileCount: 0,
    aheadCount: 0, behindCount: 0, pendingLevel: "none", conversationCount: 0,
    updatedAt: new Date().toISOString(), lastActivityAt: new Date().toISOString(),
    runtimeStatus: "", runtimeStartedAt: "", lastScannedAt: "", manuallyConfirmed: true,
  };
}
let wrapper: VueWrapper;
async function renderView() {
  const router = createRouter({ history: createMemoryHistory(), routes: [
    { path: "/projects", component: ProjectsView },
    { path: "/project-mapping", component: { template: "<div/>" } },
  ] });
  await router.push("/projects");
  await router.isReady();
  wrapper = mount(ProjectsView, { attachTo: document.body, global: { plugins: [router] } });
  await flushPromises();
  return wrapper;
}
beforeEach(() => {
  vi.resetAllMocks();
  backend.listRepositoryAssets.mockImplementation(async () => [asset()]);
  backend.listRunningRepositoryProjects.mockResolvedValue([]);
  backend.getGitRepositoryStatus.mockImplementation(async () => gitStatus());
  backend.switchGitRepositoryBranch.mockResolvedValue({ message: "已切换到 feature 分支。", output: "", commitHash: "" });
  backend.mergeGitRepositoryBranch.mockResolvedValue({ message: "远端分支已合并。", output: "", commitHash: "abc1234" });
  backend.getRepositoryAssetDetails.mockResolvedValue({ conversations: [], commits: [], associations: [], nextAction: "" });
  backend.fetchGitRepository.mockResolvedValue({ message: "远程状态已更新。", output: "", commitHash: "" });
  backend.discardGitRepositoryChanges.mockResolvedValue({ message: "已放弃 1 个选中文件的本地修改。", output: "", commitHash: "" });
  backend.getGitRepositoryCommitFiles.mockResolvedValue([]);
  backend.getGitRepositoryCommitFileDiff.mockResolvedValue({ path: "", diff: "", truncated: false, additions: 0, modifications: 0, deletions: 0 });
  backend.stageGitRepositoryChanges.mockResolvedValue({ message: "文件已暂存。", output: "", commitHash: "" });
  backend.smartSyncGitRepository.mockResolvedValue({ message: "远程已同步。", output: "", conflictsResolved: false, conflict: null, reviewDiff: "", reviewTruncated: false, expectedState: "abcdef123456:tree", stagedFiles: [] });
  backend.generateCommitPlan.mockResolvedValue({
    id: "plan", expectedState: "head:tree", repositoryPath: projectPath, status: "suggested", riskLevel: "低", summary: "提交所选修改",
    groupingMode: "single", generator: "rules", model: "", generationWarning: "", excludedFiles: [], createdAt: new Date().toISOString(),
    groups: [{ id: "group", title: "项目修改", commitMessage: "feat(project): 更新项目", files: ["src/a.ts"], riskNotes: "", verificationNotes: "", status: "suggested" }],
  });
  backend.commitGitPlanGroup.mockResolvedValue({ message: "提交完成。", output: "", commitHash: "abcdef123456" });
  backend.pushGitRepository.mockResolvedValue({ message: "推送完成。", output: "", commitHash: "abcdef123456" });
  backend.openRepositoryInEditor.mockResolvedValue(undefined);
});
afterEach(() => {
  wrapper?.unmount();
  vi.useRealTimers();
});

describe("项目资产列表操作", () => {
  it("存活进程编译恢复时刷新工作状态，普通日志轮询不重复加载资产", async () => {
    vi.useFakeTimers();
    const process = { projectPath, projectName: "示例项目", processId: 100, status: "failed", localUrl: "http://localhost:82/", errorMessage: "[vite] Internal server error", startedAt: "2026-09-14T01:00:00Z", logExcerpt: "", logPath: "", command: "npm run dev" };
    backend.listRepositoryAssets.mockResolvedValue([{ ...asset(), runtimeStatus: "failed", runtimeError: process.errorMessage, pendingLevel: "high" }]);
    backend.listRunningRepositoryProjects.mockResolvedValue([process]);
    await renderView();
    expect(wrapper.get(".asset-table").text()).toContain("编译失败");
    expect(wrapper.get(".asset-row-actions").text()).toContain("停止");
    const loaded = backend.listRepositoryAssets.mock.calls.length;
    backend.listRepositoryAssets.mockResolvedValue([asset()]);
    backend.listRunningRepositoryProjects.mockResolvedValue([{ ...process, status: "running", errorMessage: "" }]);
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(wrapper.get(".asset-table").text()).toContain("运行中");
    expect(wrapper.get(".asset-table").text()).not.toContain("编译失败");
    expect(wrapper.get(".asset-metrics .warning b").text()).toBe("0");
    expect(backend.listRepositoryAssets).toHaveBeenCalledTimes(loaded + 1);
    await vi.advanceTimersByTimeAsync(2000);
    expect(backend.listRepositoryAssets).toHaveBeenCalledTimes(loaded + 1);
    backend.listRunningRepositoryProjects.mockResolvedValue([]);
    backend.listRepositoryAssets.mockResolvedValue([{ ...asset(), runtimeStartedAt: process.startedAt, runtimeStatus: "stopped" }]);
    await vi.advanceTimersByTimeAsync(2000);
    await flushPromises();
    expect(wrapper.get(".asset-table").text()).toContain("已停止");
  });

  it("移除 CSV，并按启动、Git、打开项目排列；打开编辑器不展开项目详情", async () => {
    await renderView();
    expect(wrapper.text()).not.toContain("CSV");
    expect(wrapper.findAll(".asset-row-actions button").map((button) => button.text())).toEqual(["▶启动", "Git", "打开项目"]);
    await wrapper.get(".open-project").trigger("click");
    await flushPromises();
    expect(backend.openRepositoryInEditor).toHaveBeenCalledWith(projectPath);
    expect(backend.getRepositoryAssetDetails).not.toHaveBeenCalled();
    expect(backend.getGitRepositoryStatus).not.toHaveBeenCalled();
  });

  it("点击分支只读取本地状态，选择后复核并切换、刷新列表", async () => {
    await renderView();
    const chevron = wrapper.get(".branch-picker-trigger svg");
    expect(chevron.attributes("width")).toBe("14");
    expect(chevron.attributes("height")).toBe("14");
    expect(chevron.attributes("aria-hidden")).toBe("true");
    await wrapper.get(".branch-picker-trigger").trigger("click");
    await flushPromises();
    expect(wrapper.get('[role="dialog"]').text()).toContain("当前分支");
    expect(backend.switchGitRepositoryBranch).not.toHaveBeenCalled();
    expect(backend.fetchGitRepository).not.toHaveBeenCalled();
    expect(backend.getRepositoryAssetDetails).not.toHaveBeenCalled();
    backend.listRepositoryAssets.mockResolvedValue([asset("feature")]);
    await wrapper.get(".branch-option:not(.current)").trigger("click");
    await flushPromises();
    expect(backend.getGitRepositoryStatus).toHaveBeenCalledTimes(2);
    expect(backend.switchGitRepositoryBranch).toHaveBeenCalledWith(projectPath, "feature");
    expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
    expect(wrapper.get(".branch-picker-trigger").text()).toContain("feature");
  });

  it("列表分支选择更新远程并允许跟踪远端独有分支", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteBranches: ["origin/remote-only"] }));
    await renderView();
    await wrapper.get(".branch-picker-trigger").trigger("click");
    await flushPromises();
    expect(backend.fetchGitRepository).toHaveBeenCalledWith(projectPath);
    expect(wrapper.get(".remote-branch-option").text()).toContain("origin/remote-only");
    backend.listRepositoryAssets.mockResolvedValue([asset("remote-only")]);
    await wrapper.get(".remote-branch-option").trigger("click");
    await flushPromises();
    expect(backend.switchGitRepositoryBranch).toHaveBeenCalledWith(projectPath, "refs/remotes/origin/remote-only");
    expect(wrapper.get(".branch-picker-trigger").text()).toBe("remote-only");
  });

  it("远程更新失败仍保留本地分支选择并明确提示", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.test/repo.git" }));
    backend.fetchGitRepository.mockRejectedValue(new Error("网络不可用"));
    await renderView();
    await wrapper.get(".branch-picker-trigger").trigger("click");
    await flushPromises();
    expect(wrapper.get('[role="alert"]').text()).toContain("以下为本地已知分支");
    expect(wrapper.get(".branch-option:not(.current)").attributes("disabled")).toBeUndefined();
  });

  it("抽屉切换区分本地和远端，合并只传递完整远端引用", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteBranches: ["origin/main", "origin/feature", "upstream/feature"] }));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    const panel = wrapper.get(".git-branch-panel");
    expect(panel.findAll("optgroup").map(group => group.attributes("label"))).toEqual(["本地分支", "远端分支"]);
    const selects = panel.findAll("select");
    expect(selects[1].findAll("option").map(option => option.attributes("value"))).toEqual(["", "refs/remotes/origin/main", "refs/remotes/origin/feature", "refs/remotes/upstream/feature"]);
    await selects[0].setValue("refs/remotes/origin/feature");
    await panel.findAll("button")[0].trigger("click");
    await flushPromises();
    expect(backend.switchGitRepositoryBranch).toHaveBeenCalledWith(projectPath, "refs/remotes/origin/feature");
    await selects[1].setValue("refs/remotes/upstream/feature");
    await panel.findAll("button")[1].trigger("click");
    await flushPromises();
    expect(backend.mergeGitRepositoryBranch).toHaveBeenCalledWith(projectPath, "refs/remotes/upstream/feature");
  });

  it.each(["dirty", "merge"])("抽屉 %s 状态禁用切换和远端合并", async (kind) => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteBranches: ["origin/feature"], hasUncommittedChanges: kind === "dirty", mergeInProgress: kind === "merge" }));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    expect(wrapper.get(".git-branch-panel").findAll("button").every(button => button.attributes("disabled") !== undefined)).toBe(true);
  });

  it.each(["dirty", "merge"])("以实时状态阻止 %s 工作区切换，不依赖列表缓存", async (kind) => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ hasUncommittedChanges: kind === "dirty", mergeInProgress: kind === "merge" }));
    await renderView();
    await wrapper.get(".branch-picker-trigger").trigger("click");
    await flushPromises();
    expect(wrapper.find('[role="alert"]').exists()).toBe(true);
    expect(wrapper.get(".branch-option:not(.current)").attributes("disabled")).toBeDefined();
    expect(backend.switchGitRepositoryBranch).not.toHaveBeenCalled();
  });

  it("弹窗打开后新增修改也会阻止切换", async () => {
    await renderView();
    await wrapper.get(".branch-picker-trigger").trigger("click");
    await flushPromises();
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ hasUncommittedChanges: true }));
    await wrapper.get(".branch-option:not(.current)").trigger("click");
    await flushPromises();
    expect(backend.switchGitRepositoryBranch).not.toHaveBeenCalled();
    expect(wrapper.get('[role="alert"]').text()).toContain("工作区不干净");
  });

  it("切换失败保留弹窗、当前分支并显示错误", async () => {
    backend.switchGitRepositoryBranch.mockRejectedValue(new Error("分支已被其他工作区使用"));
    await renderView();
    await wrapper.get(".branch-picker-trigger").trigger("click");
    await flushPromises();
    await wrapper.get(".branch-option:not(.current)").trigger("click");
    await flushPromises();
    expect(wrapper.get('[role="alert"]').text()).toContain("分支已被其他工作区使用");
    expect(wrapper.get(".branch-picker-trigger").text()).toContain("main");
  });

  it("编辑器未安装时显示错误，不报告打开成功", async () => {
    backend.openRepositoryInEditor.mockRejectedValue(new Error("未找到 VS Code"));
    await renderView();
    await wrapper.get(".open-project").trigger("click");
    await flushPromises();
    expect(wrapper.get(".scan-message.error").text()).toContain("未找到 VS Code");
  });

  it("操作成功或失败提示显示 3 秒后自动关闭", async () => {
    vi.useFakeTimers();
    await renderView();

    await wrapper.get(".open-project").trigger("click");
    await flushPromises();
    expect(wrapper.get(".scan-message").text()).toContain("已请求使用 VS Code 打开");
    vi.advanceTimersByTime(2999);
    await wrapper.vm.$nextTick();
    expect(wrapper.find(".scan-message").exists()).toBe(true);
    vi.advanceTimersByTime(1);
    await wrapper.vm.$nextTick();
    expect(wrapper.find(".scan-message").exists()).toBe(false);

    backend.openRepositoryInEditor.mockRejectedValueOnce(new Error("未找到 VS Code"));
    await wrapper.get(".open-project").trigger("click");
    await flushPromises();
    expect(wrapper.get(".scan-message.error").text()).toContain("未找到 VS Code");
    vi.advanceTimersByTime(3000);
    await wrapper.vm.$nextTick();
    expect(wrapper.find(".scan-message").exists()).toBe(false);
  });

  it("项目抽屉不显示英文标识，并按指定顺序单行展示头部操作", async () => {
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    const drawer = wrapper.get(".asset-drawer");
    expect(drawer.text()).not.toContain("PROJECT ASSET");
    expect(drawer.findAll(".drawer-header-actions button").map((button) => button.text())).toEqual([
      "▶ 运行", "接口文档", "编辑", "★ 已置顶", "隐藏", "×",
    ]);
  });

  it("提交历史显示提交人，并按提交和文件两级展开差异", async () => {
    const commitHash = "abcdef1234567890abcdef1234567890abcdef12";
    backend.getRepositoryAssetDetails.mockResolvedValue({
      conversations: [], associations: [], nextAction: "",
      commits: [{ hash: commitHash, subject: "feat(project): 更新功能", committedAt: "2026-09-04T10:00:00+08:00", authorName: "张三", authorEmail: "zhangsan@example.com" }],
    });
    backend.getGitRepositoryCommitFiles.mockResolvedValue([
      { path: "src/history.ts", status: "M", label: "修改" },
    ]);
    backend.getGitRepositoryCommitFileDiff.mockResolvedValue({
      path: "src/history.ts", diff: "-old\n+new", truncated: false,
      additions: 0, modifications: 1, deletions: 0,
    });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    expect(wrapper.get(".git-history").text()).toContain("提交人：张三");

    await wrapper.get(".git-history-toggle").trigger("click");
    await flushPromises();
    expect(backend.getGitRepositoryCommitFiles).toHaveBeenCalledWith(projectPath, commitHash);
    expect(wrapper.get(".git-commit-file-row").text()).toContain("src/history.ts");

    await wrapper.get(".git-commit-file-row").trigger("click");
    await flushPromises();
    expect(backend.getGitRepositoryCommitFileDiff).toHaveBeenCalledWith(projectPath, commitHash, "src/history.ts");
    expect(wrapper.get(".history-diff").text()).toContain("修改 1");
    expect(wrapper.get(".history-diff").text()).toContain("-old");
    expect(wrapper.get(".history-diff").text()).toContain("+new");
  });

  it("在每个文件下方独立展开多个差异并显示增删改统计", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({
      remoteUrl: "https://example.com/repo.git", upstream: "origin/main",
      hasUncommittedChanges: true,
      changedFiles: [
        { path: "src/a.ts", indexStatus: " ", worktreeStatus: "M", label: "已修改" },
        { path: "src/b.ts", indexStatus: " ", worktreeStatus: "M", label: "已修改" },
      ],
    }));
    backend.getGitRepositoryFileDiff.mockImplementation(async (_path, file) => ({
      path: file, stagedDiff: "", unstagedDiff: "+new\n-old", truncated: false,
      additions: file.endsWith("a.ts") ? 23 : 2, modifications: 3, deletions: 3,
    }));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    const diffButtons = wrapper.findAll(".git-file-actions button").filter((button) => button.text() === "查看差异");
    await diffButtons[0].trigger("click");
    await diffButtons[1].trigger("click");
    await flushPromises();
    expect(wrapper.findAll(".git-diff-preview")).toHaveLength(2);
    expect(wrapper.findAll(".git-changed-file-entry")[0].text()).toContain("新增 23");
    expect(wrapper.findAll(".git-changed-file-entry")[0].text()).toContain("修改 3");
    expect(wrapper.findAll(".git-changed-file-entry")[0].text()).toContain("删除 3");
  });

  it("未选择文件时禁用还原和智能提交，选择后在抽屉内确认", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({
      remoteUrl: "https://example.com/repo.git", upstream: "origin/main",
      hasUncommittedChanges: true,
      changedFiles: [{ path: "src/a.ts", indexStatus: " ", worktreeStatus: "M", label: "已修改" }],
    }));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    const action = (label: string) => wrapper.findAll(".git-remote-actions button").find((button) => button.text().includes(label))!;
    expect(action("还原").attributes("disabled")).toBeDefined();
    expect(action("智能提交").attributes("disabled")).toBeDefined();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    expect(action("还原").attributes("disabled")).toBeUndefined();
    expect(action("智能提交").attributes("disabled")).toBeUndefined();
    await action("还原").trigger("click");
    expect(wrapper.get(".discard-confirmation").text()).toContain("操作无法撤销");
    await wrapper.findAll(".discard-confirmation button")[1].trigger("click");
    await flushPromises();
    expect(wrapper.get(".drawer-git-feedback").text()).toContain("已放弃 1 个选中文件");
    expect(backend.discardGitRepositoryChanges).toHaveBeenCalledWith(projectPath, ["src/a.ts"]);
  });

  it("已暂存文件可直接输入提交信息并提交，不调用 AI", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({
      hasUncommittedChanges: true,
      changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已修改" }],
    }));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();

    const commitMessage = "feat(projects): 支持手动提交信息";
    await wrapper.get('textarea[aria-label="手动提交信息"]').setValue(commitMessage);
    await wrapper.get(".manual-commit-editor .button.primary").trigger("click");
    await flushPromises();

    expect(backend.generateCommitPlan).toHaveBeenCalledWith(projectPath, "single", false);
    expect(backend.commitGitPlanGroup).toHaveBeenCalledWith(projectPath, "group", commitMessage);
  });

  it("AI 生成时保留手动标题并追加修改明细", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({
      hasUncommittedChanges: true,
      changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已修改" }],
    }));
    backend.generateCommitPlan.mockResolvedValueOnce({
      id: "ai-plan", repositoryPath: projectPath, status: "suggested", riskLevel: "低", summary: "AI 提交建议",
      groupingMode: "single", generator: "deepseek", model: "deepseek-v4-flash", generationWarning: "", excludedFiles: [], createdAt: new Date().toISOString(),
      groups: [{ id: "ai-group", title: "项目修改", commitMessage: "feat(projects): 优化提交操作\n\n- 新增手动提交入口\n- AI 建议追加到已有内容", files: ["src/a.ts"], riskNotes: "", verificationNotes: "", status: "suggested" }],
    });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();

    const input = wrapper.get('textarea[aria-label="手动提交信息"]');
    await input.setValue("feat(projects): 使用自定义提交标题");
    const aiButton = wrapper.findAll(".commit-plan-actions button").find((button) => button.text() === "AI 追加提交信息")!;
    await aiButton.trigger("click");
    await flushPromises();

    expect(backend.generateCommitPlan).toHaveBeenCalledWith(projectPath, "single", true);
    expect((input.element as HTMLTextAreaElement).value).toBe(
      "feat(projects): 使用自定义提交标题\n\n- 新增手动提交入口\n- AI 建议追加到已有内容",
    );
  });

  it("智能提交替换手写内容，一次点击后自动提交完整明细并推送", async () => {
    backend.generateCommitPlan.mockResolvedValue({
      id: "plan", expectedState: "head:tree", repositoryPath: projectPath, status: "suggested", riskLevel: "低", summary: "修改附件显示",
      groupingMode: "single", generator: "deepseek", model: "test-model", generationWarning: "", excludedFiles: [], createdAt: new Date().toISOString(),
      groups: [{ id: "group", title: "附件显示", commitMessage: "refactor(safe): 调整附件显示\n\n- 修改附件标签为电子附件\n- 调整附件列宽", files: ["src/a.ts"], riskNotes: "", verificationNotes: "", status: "suggested" }],
    });
    const dirtyStatus = gitStatus({
      remoteUrl: "https://example.com/repo.git", upstream: "origin/main",
      hasUncommittedChanges: true,
      changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已修改" }],
    });
    backend.getGitRepositoryStatus.mockResolvedValue(dirtyStatus);
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    vi.clearAllMocks();
    backend.getGitRepositoryStatus.mockResolvedValue(dirtyStatus);
    backend.listRepositoryAssets.mockResolvedValue([asset()]);
    backend.getRepositoryAssetDetails.mockResolvedValue({ conversations: [], commits: [], associations: [], nextAction: "" });
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get('textarea[aria-label="手动提交信息"]').setValue("feat(project): 我的标题\n\n- 我的说明");
    await wrapper.findAll(".commit-plan-actions button").find((button) => button.text() === "AI 追加提交信息")!.trigger("click");
    await flushPromises();
    const manualSuggestion = (wrapper.get('textarea[aria-label="手动提交信息"]').element as HTMLTextAreaElement).value;
    expect(manualSuggestion).toBe("feat(project): 我的标题\n\n- 我的说明\n- 修改附件标签为电子附件\n- 调整附件列宽");
    vi.clearAllMocks();
    const smartButton = wrapper.findAll(".git-remote-actions button").find((button) => button.text() === "智能提交")!;
    await smartButton.trigger("click");
    await flushPromises();

    expect(wrapper.find(".smart-commit-review").exists()).toBe(false);
    expect(wrapper.text()).not.toContain("确认提交并推送");
    expect(backend.generateCommitPlan).toHaveBeenCalledWith(projectPath, "single", true);
    const smartSuggestion = "refactor(safe): 调整附件显示\n\n- 修改附件标签为电子附件\n- 调整附件列宽";
    expect((wrapper.get('textarea[aria-label="手动提交信息"]').element as HTMLTextAreaElement).value).toBe("");
    expect(wrapper.get(".smart-commit-message pre").text()).toBe(smartSuggestion);
    expect(wrapper.get(".smart-commit-message pre").text()).not.toContain("我的说明");
    expect(backend.commitGitPlanGroup).toHaveBeenCalledExactlyOnceWith(projectPath, "group", smartSuggestion, "head:tree");
    expect(backend.pushGitRepository).toHaveBeenCalledExactlyOnceWith(projectPath, "abcdef123456:tree");

    const order = [
      backend.fetchGitRepository,
      backend.generateCommitPlan,
      backend.commitGitPlanGroup,
      backend.smartSyncGitRepository,
      backend.pushGitRepository,
    ].map((mock) => mock.mock.invocationCallOrder[0]);
    expect(order).toEqual([...order].sort((left, right) => left - right));
    expect(backend.smartSyncGitRepository).toHaveBeenCalledExactlyOnceWith(projectPath, [], "ai", expect.any(Function), "abcdef123456:tree");
    expect(wrapper.findAll(".smart-commit-progress li b").map((item) => item.text())).toEqual([
      "添加选中文件到暂存区", "更新远程状态", "AI 生成提交信息", "提交本地代码", "拉取远程代码", "AI 智能合并冲突", "完成合并提交", "推送远程",
    ]);
    expect(wrapper.get(".smart-commit-progress").classes()).toContain("completed");
    expect(wrapper.get(".smart-commit-progress").text()).toContain("100%");
    expect(wrapper.get(".drawer-git-feedback").text()).toContain("智能提交完成");
  });

  it("合并失败保留本地提交，重试只合并远程而不重复生成或提交", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已暂存" }] }));
    backend.smartSyncGitRepository.mockResolvedValueOnce({ message: "本地提交已保留", expectedState: "abcdef123456:tree", output: "", conflictsResolved: false, conflict: { phase: "sync", files: ["src/a.ts"], aiBlockedFiles: [], reason: "AI 合并未完成" } });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get(".smart-commit-button").trigger("click");
    await flushPromises();
    expect(wrapper.get(".smart-conflict-choice").text()).toContain("本地提交已保留");
    expect(backend.generateCommitPlan).toHaveBeenCalledTimes(1);
    expect(backend.commitGitPlanGroup).toHaveBeenCalledTimes(1);
    expect(backend.pushGitRepository).not.toHaveBeenCalled();
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git" }));
    await wrapper.get(".smart-conflict-choice button").trigger("click");
    await flushPromises();
    expect(backend.smartSyncGitRepository).toHaveBeenLastCalledWith(projectPath, [], "local", expect.any(Function), "abcdef123456:tree");
    expect(backend.generateCommitPlan).toHaveBeenCalledTimes(1);
    expect(wrapper.find(".smart-commit-review").exists()).toBe(false);
    expect(backend.commitGitPlanGroup).toHaveBeenCalledTimes(1);
    expect(backend.pushGitRepository).toHaveBeenCalledTimes(1);
  });

  it("智能提交遇到部分暂存文件时不会将未暂存内容一并加入", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: "M", label: "部分暂存" }] }));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    expect(wrapper.get(".smart-commit-button").attributes("disabled")).toBeDefined();
    expect(wrapper.get(".smart-commit-button").attributes("title")).toContain("部分暂存");
    expect(backend.stageGitRepositoryChanges).not.toHaveBeenCalled();
  });

  it("新增文件先暂存，拉取冲突自动合并提交后使用最终状态推送", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "?", worktreeStatus: "?", label: "未跟踪" }] }));
    backend.smartSyncGitRepository.mockImplementation(async (_path, _files, _strategy, progress) => {
      expect(backend.commitGitPlanGroup).toHaveBeenCalledTimes(1);
      expect(backend.pushGitRepository).not.toHaveBeenCalled();
      progress({ phase: "sync", detail: "拉取远程" });
      progress({ phase: "merge", detail: "AI 正在合并" });
      progress({ phase: "commit", detail: "创建合并提交" });
      return { message: "合并提交已完成", output: "", conflictsResolved: true, conflict: null, expectedState: "merged:merged-tree", stagedFiles: [] };
    });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    vi.clearAllMocks();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get(".smart-commit-button").trigger("click");
    await flushPromises();
    const order = [backend.stageGitRepositoryChanges, backend.fetchGitRepository, backend.generateCommitPlan, backend.commitGitPlanGroup, backend.smartSyncGitRepository, backend.pushGitRepository].map((mock) => mock.mock.invocationCallOrder[0]);
    expect(order).toEqual([...order].sort((a, b) => a - b));
    expect(backend.stageGitRepositoryChanges).toHaveBeenCalledExactlyOnceWith(projectPath, ["src/a.ts"]);
    expect(backend.pushGitRepository).toHaveBeenCalledExactlyOnceWith(projectPath, "merged:merged-tree");
    expect(wrapper.get(".smart-commit-progress").classes()).toContain("completed");
    expect(wrapper.get(".smart-commit-progress").text()).toContain("冲突已自动处理");
  });

  it("提交建议缺少状态凭证时不提交、不拉取", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已暂存" }] }));
    backend.generateCommitPlan.mockResolvedValue({ groupingMode: "single", excludedFiles: [], groups: [{ status: "suggested", files: ["src/a.ts"] }] });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get(".smart-commit-button").trigger("click");
    await flushPromises();
    expect(backend.commitGitPlanGroup).not.toHaveBeenCalled();
    expect(backend.smartSyncGitRepository).not.toHaveBeenCalled();
    expect(backend.pushGitRepository).not.toHaveBeenCalled();
    expect(wrapper.get(".drawer-git-feedback").text()).toContain("无法校验");
  });

  it("本地提交后没有远程变更时不额外创建提交，校验状态后推送", async () => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已暂存" }] }));
    backend.smartSyncGitRepository.mockResolvedValue({ message: "远程没有新提交", output: "", conflictsResolved: false, conflict: null, reviewDiff: "", reviewTruncated: false, expectedState: "abcdef123456:tree", stagedFiles: [] });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    expect(wrapper.text()).not.toContain("请先使用 AI 生成按功能关联的提交分组。");
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get(".smart-commit-button").trigger("click");
    await flushPromises();
    expect(backend.generateCommitPlan).toHaveBeenCalledTimes(1);
    expect(backend.commitGitPlanGroup).toHaveBeenCalledTimes(1);
    expect(backend.pushGitRepository).toHaveBeenCalledExactlyOnceWith(projectPath, "abcdef123456:tree");
    expect(wrapper.get(".smart-commit-progress").text()).toContain("无需新增合并提交");
    expect(wrapper.find(".smart-commit-review").exists()).toBe(false);
    expect(wrapper.get(".smart-commit-progress").classes()).toContain("completed");
  });

  it.each(["missing", "extra"])("智能提交建议存在 %s 范围问题时不自动提交推送", async (kind) => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已暂存" }] }));
    backend.generateCommitPlan.mockResolvedValue({ groupingMode: "single", excludedFiles: kind === "missing" ? ["src/a.ts"] : [], groups: [{ status: "suggested", files: kind === "extra" ? ["src/a.ts", "src/unselected.ts"] : [] }] });
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get(".smart-commit-button").trigger("click");
    await flushPromises();
    expect(backend.commitGitPlanGroup).not.toHaveBeenCalled();
    expect(backend.smartSyncGitRepository).not.toHaveBeenCalled();
    expect(backend.pushGitRepository).not.toHaveBeenCalled();
    expect(wrapper.get(".smart-commit-progress").classes()).toContain("failed");
  });

  it.each(["manual", "smart"])("%s 提交仅含环境文件时只提醒，不中断提交", async (mode) => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.test/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: ".env.development", indexStatus: "M", worktreeStatus: " ", label: "已暂存" }] }));
    const plan = await backend.generateCommitPlan();
    plan.excludedFiles = [".env.development"];
    plan.groups[0].files = [".env.development"];
    backend.generateCommitPlan.mockClear();
    backend.generateCommitPlan.mockResolvedValue(plan);
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    if (mode === "smart") {
      await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
      await wrapper.get(".smart-commit-button").trigger("click");
    } else {
      await wrapper.get('textarea[aria-label="手动提交信息"]').setValue("chore(config): 更新环境配置");
      await wrapper.get(".manual-commit-editor .button.primary").trigger("click");
    }
    await flushPromises();
    expect(backend.commitGitPlanGroup).toHaveBeenCalledTimes(1);
    expect(wrapper.get(".git-operation-log").text()).toContain("仅跳过 AI 内容分析");
    if (mode === "smart") {
      expect(backend.pushGitRepository).toHaveBeenCalledTimes(1);
      expect(wrapper.get(".smart-commit-progress").classes()).toContain("completed");
    }
  });

  it.each(["generate", "commit", "sync", "push"])("智能提交在 %s 失败后停止，不重试提交或继续推送", async (phase) => {
    backend.getGitRepositoryStatus.mockResolvedValue(gitStatus({ remoteUrl: "https://example.com/repo.git", hasUncommittedChanges: true, changedFiles: [{ path: "src/a.ts", indexStatus: "M", worktreeStatus: " ", label: "已暂存" }] }));
    const target = phase === "generate" ? backend.generateCommitPlan : phase === "commit" ? backend.commitGitPlanGroup : phase === "sync" ? backend.smartSyncGitRepository : backend.pushGitRepository;
    target.mockRejectedValueOnce(new Error("校验失败，操作已停止"));
    await renderView();
    await wrapper.findAll(".asset-row-actions button")[1].trigger("click");
    await flushPromises();
    await wrapper.get('.git-changed-file-entry input[type="checkbox"]').setValue(true);
    await wrapper.get(".smart-commit-button").trigger("click");
    await flushPromises();
    expect(backend.commitGitPlanGroup).toHaveBeenCalledTimes(phase === "generate" ? 0 : 1);
    expect(backend.smartSyncGitRepository).toHaveBeenCalledTimes(phase === "generate" || phase === "commit" ? 0 : 1);
    expect(backend.pushGitRepository).toHaveBeenCalledTimes(phase === "push" ? 1 : 0);
    expect(wrapper.get(".smart-commit-progress").classes()).toContain("failed");
    expect(wrapper.get(".drawer-git-feedback").text()).toContain("校验失败");
    if (phase === "push") expect(wrapper.find(".post-commit-guide").exists()).toBe(true);
  });
});
