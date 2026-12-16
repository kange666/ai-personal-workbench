<script setup lang="ts">
import OperationNotice from "../components/OperationNotice.vue";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { backgroundRequest } from "../services/backendRequest";
import { publicError } from "../utils/feedback";
import { useRoute, useRouter } from "vue-router";
import WorkTimeDrawer from "../components/WorkTimeDrawer.vue";
import { useWorkbenchStore } from "../stores/workbench";
import {
  getDailyActivity, getHistoryCoverage, getReportSources, getWorkRecordContext, getWorkSummary,
  isTauriRuntime, listReports, listTestMenus, listWorkSessions, type DailyActivity, type ReportRecord,
  type ReportSource, type TestRunStatus, type WorkRecordContext, type WorkSession, type WorkSummary,
} from "../services/backend";

const router = useRouter();
const route=useRoute();
const store = useWorkbenchStore();
const today = new Date();
const defaultStart = new Date(today); defaultStart.setDate(defaultStart.getDate() - 30);
const iso = (date: Date) => date.toLocaleDateString("sv-SE");
function recordDay(value: unknown) {
  const day = String(value || "");
  return /^\d{4}-\d{2}-\d{2}$/.test(day) && iso(new Date(day + "T12:00:00")) === day ? day : "";
}
const startDate = ref(recordDay(route.query.date) || iso(defaultStart));
const endDate = ref(recordDay(route.query.date) || iso(today));
const mode = ref<"day" | "week">("day");
const project = ref(String(route.query.project || "全部"));
const scope=computed(()=>project.value==="全部" ? "" : project.value);
const archive = ref<"all" | "normal" | "archived">("all");
const keyword = ref("");
const gitOnly = ref(false);
const reportOnly = ref(false);
const activities = ref<DailyActivity[]>([]);
const reports = ref<ReportRecord[]>([]);
const sessions = ref<WorkSession[]>([]);
const context=ref<WorkRecordContext>();
const copying=ref(false);
const testStatus: Record<TestRunStatus,string>={
  queued:"排队中",running:"进行中",passed:"通过",failed:"失败",blocked:"未能执行",error:"执行出错",cancelled:"已取消",
};
const emptySummary = ():WorkSummary => ({ startDate: startDate.value, endDate: endDate.value, totalMinutes: 0, estimatedMinutes: 0, manualMinutes: 0, hasManualCorrections: false, byProject: [], byType: [], daily: [] });
const workSummary=ref<WorkSummary>(emptySummary());
const availableNames=ref<string[]>([]);
const selectedPeriod = ref<{ start: string; end: string; title: string } | null>(null);
const recordSources = ref<ReportSource[]>([]);
const sourceTitle = ref("");
const loading=ref(isTauriRuntime());
const ready=ref(!isTauriRuntime());
const summaryReady=ref(!isTauriRuntime());
const sessionsReady=ref(!isTauriRuntime());
const error = ref("");
const message = ref("");

const projects = computed(() => ["全部", ...new Set([...availableNames.value,...sessions.value.map(item=>item.project),...(context.value?.projects||[]),...reports.value.map(item=>item.project||""),scope.value].filter(Boolean))]);
const scopedReports = computed(()=>reports.value.filter(report=>(report.project||"")===scope.value));
const reportByDay = computed(() => new Map(scopedReports.value.filter(item => item.reportType === "daily").map(item=>[item.periodStart,item])));
const activityByDay = computed(() => new Map(activities.value.map(item => [item.date, item])));
const sessionsByDay = computed(() => {
  const map = new Map<string, WorkSession[]>();
  for (const item of sessions.value) if (!scope.value || item.project===scope.value) map.set(item.date, [...(map.get(item.date) || []), item]);
  return map;
});
const selectedProjectMinutes = computed(() => workSummary.value.byProject.find(item => item.name === project.value)?.minutes || 0);
const selectedProjectSessions = computed(() => sessions.value.filter(item => item.project === project.value));
const selectedProjectTypes = computed(() => [...new Set(selectedProjectSessions.value.map(item => item.workType))]);
const projectKey = (value?: string) => (value || "").split(/[\\/]/).filter(Boolean).at(-1)?.replace(/\s+/g, "").toLowerCase() || "";
const sameProject = (value?: string) => projectKey(value) === projectKey(project.value);
function projectReportLines(report: ReportRecord) {
  const lines = report.contentMarkdown.split("\n");
  const start = lines.findIndex(line => line.startsWith("### ") && sameProject(line.slice(4)));
  if (start < 0) return [];
  const end = lines.findIndex((line,index) => index > start && (line.startsWith("### ") || line.startsWith("## ")));
  return lines.slice(start + 1, end < 0 ? undefined : end).filter(line => line.startsWith("- ")).map(line => line.slice(2).trim()).filter(Boolean);
}
const projectOverview = computed(() => {
  if (project.value === "全部" || !context.value) return null;
  const {paths,recentTest,knowledge,taskIds,repositoryPath}=context.value;
  const summary=(item:WorkRecordContext["conversations"][number])=>({...item,title:publicError(item.title)});
  const conversations=context.value.conversations.map(summary);
  const commits=context.value.commits.map(summary);
  const roots=[...new Set([...(repositoryPath?[repositoryPath]:[]), ...paths])];
  const projectReports = reports.value.filter(item => (!item.project || item.project===scope.value) && projectReportLines(item).length).sort((a,b) => b.periodEnd.localeCompare(a.periodEnd));
  const features = [...new Set(projectReports.flatMap(projectReportLines))].slice(0,6);
  const taskSet=new Set(taskIds);
  const tasks = store.tasks.filter(item => (taskSet.has(item.id)||sameProject(item.project)) && !["done","cancelled"].includes(item.status)).slice(0,5);
  const activityDates = [
    conversations[0]?.time||"",commits[0]?.time||"", ...selectedProjectSessions.value.map(item => item.date+"T"+item.endTime),
    ...projectReports.map(item => item.updatedAt), recentTest?.startedAt||"", ...knowledge.map(item => item.updatedAt),
  ].filter(Boolean).sort().reverse();
  return { paths:roots, conversations, commits, features, tasks, recentReport:projectReports[0], recentTest, knowledge, lastActivity:activityDates[0], next:tasks[0]?.title || "结合最近报告确认下一项可交付功能" };
});

function minutesText(value: number) { const h = Math.floor(value / 60); const m = value % 60; return `${h ? `${h}小时` : ""}${m || !h ? `${m}分钟` : ""}`; }
function tokenText(value:number) {
  return value<1000 ? String(value) : (value/1000).toLocaleString("zh-CN",{maximumFractionDigits:3})+"K";
}
function reportSummary(report?: ReportRecord) {
  if (!report) return [];
  const lines = report.contentMarkdown.split("\n");
  const start = lines.findIndex(line => line.trim() === "## 项目工作总结");
  if (start < 0) return [];
  const end = lines.findIndex((line,index) => index > start && line.startsWith("## "));
  const selected = lines.slice(start + 1, end < 0 ? undefined : end).filter(line => line.startsWith("### ") || line.startsWith("- "));
  return selected.slice(0, 8).map(line => line.replace(/^### /, "项目：").replace(/^- /, ""));
}
function reportSection(report: ReportRecord | undefined, heading: string) { if (!report) return []; const lines=report.contentMarkdown.split("\n"); const start=lines.findIndex(line=>line.trim()===heading); if(start<0)return[]; const end=lines.findIndex((line,index)=>index>start&&line.startsWith("## ")); return lines.slice(start+1,end<0?undefined:end).filter(line=>line.startsWith("- ")).map(line=>line.slice(2).trim()).slice(0,4); }
function effectiveMinutes(date: string) { return workSummary.value.daily.find(item => item.date === date)?.minutes || 0; }
function matches(date: string) {
  const activity = activityByDay.value.get(date); const report = reportByDay.value.get(date); const daySessions = sessionsByDay.value.get(date) || [];
  if (archive.value === "archived" && !activity?.archivedConversationCount) return false;
  if (archive.value === "normal" && activity && activity.conversationCount <= activity.archivedConversationCount) return false;
  if (gitOnly.value && !activity?.gitCommits) return false;
  if (reportOnly.value && !report) return false;
  if (keyword.value.trim()) { const text = `${report?.title || ""} ${report?.contentMarkdown || ""} ${daySessions.map(item => `${item.project} ${item.note}`).join(" ")}`.toLowerCase(); if (!text.includes(keyword.value.trim().toLowerCase())) return false; }
  return Boolean(activity?.messageCount || activity?.publishCount || activity?.totalTokens || activity?.gitCommits || activity?.testRuns || activity?.knowledgeCount || activity?.taskActivityCount || report || daySessions.length);
}
const dayRecords = computed(() => activities.value.map(item => ({ ...item, report: reportByDay.value.get(item.date), sessions: sessionsByDay.value.get(item.date) || [], workMinutes: effectiveMinutes(item.date) })).filter(item => matches(item.date)).sort((a,b) => b.date.localeCompare(a.date)));
function monday(dateText: string) { const date = new Date(`${dateText}T00:00:00`); date.setDate(date.getDate() - ((date.getDay() + 6) % 7)); return iso(date); }
const weekRecords = computed(() => {
  const groups = new Map<string, typeof dayRecords.value>();
  for (const item of dayRecords.value) { const key = monday(item.date); groups.set(key, [...(groups.get(key) || []), item]); }
  return [...groups].map(([start,days]) => { const end = new Date(`${start}T00:00:00`); end.setDate(end.getDate()+6); const report = scopedReports.value.find(item => item.reportType === "weekly" && item.periodStart === start); return { start, end:iso(end), days, report, workMinutes:days.reduce((sum,item)=>sum+item.workMinutes,0), tokens:days.reduce((sum,item)=>sum+item.totalTokens,0), commits:days.reduce((sum,item)=>sum+item.gitCommits,0), conversations:days.reduce((sum,item)=>sum+item.conversationCount,0), testRuns:days.reduce((sum,item)=>sum+item.testRuns,0), testsPassed:days.reduce((sum,item)=>sum+item.testsPassed,0), knowledgeCount:days.reduce((sum,item)=>sum+item.knowledgeCount,0), publishCount:days.reduce((sum,item)=>sum+(item.publishCount || 0),0), publishesSucceeded:days.reduce((sum,item)=>sum+(item.publishesSucceeded || 0),0), taskActivityCount:days.reduce((sum,item)=>sum+item.taskActivityCount,0) }; }).sort((a,b)=>b.start.localeCompare(a.start));
});

const lastLoadedAt = ref("");
let loadPending: Promise<void> | undefined;
let reloadRequested = false;
let refreshRequested = false;
let disposed = false;
function load(refresh = false): Promise<void> {
  if (!isTauriRuntime() || disposed) return Promise.resolve();
  refreshRequested ||= refresh;
  if (loadPending) { reloadRequested = true; return loadPending; }
  loading.value = true;
  loadPending = (async () => {
    do {
      reloadRequested = false;
      const filter=scope.value; const start = startDate.value; const end = endDate.value;
      const rebuild = refreshRequested; refreshRequested = false;
      const failures: string[] = [];
      const current = () => !disposed && filter===scope.value && start === startDate.value && end === endDate.value;
      error.value = "";
      try { const value = await backgroundRequest(() => filter ? getWorkSummary(start,end,rebuild,filter) : getWorkSummary(start,end,rebuild));
        if (current()) {
          workSummary.value=value;summaryReady.value=true;
          if (!filter) availableNames.value=value.byProject.map(item=>item.name);
        } }
      catch (cause) { failures.push(`工时：${String(cause)}`); }
      if (disposed) break;
      // 每组数据独立提交，某一组失败不会丢掉其余已成功的记录。
      const read = async <T,>(label: string, query: () => Promise<T>, commit: (value: T) => void) => {
        try { const value = await backgroundRequest(query); if (current()) commit(value); }
        catch (cause) { failures.push(`${label}：${String(cause)}`); }
      };
      await Promise.all([
        read("活动",() => getDailyActivity(start,end,filter||undefined,false), value => activities.value=value),
        read("报告",() => listReports({startDate:start,endDate:end,project:filter}),value => reports.value=value),
        read("工时明细",() => listWorkSessions(start,end,false),value => {sessions.value=value;sessionsReady.value=true;}),
        read("项目索引",()=>getWorkRecordContext(filter),value=>context.value=value),
      ]);
      if (current()) {
        ready.value=true;
        error.value = failures.length ? `部分读取失败，保留上次成功数据：${failures.join("；")}` : "";
        if (!failures.length) lastLoadedAt.value = new Date().toLocaleTimeString("zh-CN");
      }
    } while (reloadRequested && !disposed);
  })().finally(() => { loading.value=false; loadPending=undefined; });
  return loadPending;
}
async function initialize() {
  if (!isTauriRuntime()) return;
  if(recordDay(route.query.date) || route.query.resume==="1") return load();
  const originalStart=startDate.value;
  try {
    const coverage = await getHistoryCoverage();
    if (disposed || recordDay(route.query.date) || originalStart!==startDate.value) return;
    if (coverage.firstDate && coverage.firstDate < startDate.value) { startDate.value = coverage.firstDate; return; }
  } catch { /* 历史覆盖读取失败时仍加载默认近 30 天 */ }
  await load();
}
function openTime(start:string,end=start,title="工时明细") { selectedPeriod.value={start,end,title}; }
function continuationText(keyFiles:string[]) {
  const overview = projectOverview.value;
  if (!overview) return "";
  const list = (values: string[], empty: string) => values.length ? values.map(value => `- ${value}`).join("\n") : `- ${empty}`;
  const recent=[
    ...overview.conversations.map(row=>"对话 · "+row.title),
    ...overview.commits.map(row=>"提交 "+row.id.slice(0,7)+" · "+row.title),
  ];
  return `# ${project.value} 项目续接说明

## 本地路径
${list(overview.paths,"尚未识别，请先扫描 Codex 和 Git")}

## 最近对话与提交
${list(recent,"暂无已同步记录")}

## 上次做到哪里
${list(overview.features,"尚未生成包含该项目的工作报告")}

## 关键文件
${list(keyFiles,"尚未从现有测试菜单识别关键文件")}

## 未完成事项
${list(overview.tasks.map(item => `${item.title}（${item.status === "draft" ? "建议待确认" : item.status}）`),"当前没有已记录的未完成任务")}

## 下一步
- ${overview.next}

## 可复用知识
${list(overview.knowledge.map(item => item.title),"暂无已沉淀知识")}

请先核对上述本地文件和当前代码状态，再继续实现，避免重复已完成的功能。`;
}
async function copyContinuation() {
  if(copying.value || !projectOverview.value) return;
  const current=context.value;
  const path=current?.repositoryPath;
  const legacy=!path && ["client","app"].includes(projectKey(scope.value));
  copying.value=true;
  try {
    let files:string[]=[];
    if(path || legacy) {
      try {
        const menus=await listTestMenus(path || undefined);
        files=[...new Set(menus.filter(item=>path || sameProject(item.project)).map(item=>item.sourcePath).filter(Boolean))].slice(0,6);
      } catch(cause) {
        if(context.value===current) error.value="测试目录未能读取，续接说明不含关键文件。"+String(cause);
      }
    }
    if(disposed || context.value!==current || !projectOverview.value) return;
    const text=continuationText(files);
    try { await navigator.clipboard.writeText(text); }
    catch {
      const area=document.createElement("textarea");
      area.value=text;
      document.body.appendChild(area);
      try { area.select(); if(!document.execCommand("copy")) throw new Error("请检查剪贴板权限"); }
      finally { area.remove(); }
    }
    message.value="项目续接说明已复制，可直接粘贴到新的 Codex 任务。";
  } catch(cause){ error.value="复制项目续接说明失败。"+String(cause); }
  finally { copying.value=false; }
}
async function openRecordSources(report: ReportRecord) { loading.value=true; error.value=""; try { recordSources.value=(await getReportSources(report.id)).filter(item=>!scope.value || sameProject(item.project)); sourceTitle.value=`${report.title} · Codex、Git、发布与任务来源`; } catch(cause){error.value=String(cause);} finally{loading.value=false;} }
function openRecordSource(item: ReportSource) { if(item.kind==="Jenkins 发布") void router.push(`/deployments?run=${encodeURIComponent(item.id)}`); else if(item.kind==="Codex 对话") void router.push(`/tokens?conversation=${item.id}`); else if(item.kind==="任务") void router.push(`/tasks?task=${item.id}`); else if(item.kind==="测试") void router.push(`/testing?run=${item.id}`); }
watch(() => [route.query.project, route.query.date], () => {
  project.value = String(route.query.project || "全部");
  const day = recordDay(route.query.date);
  if (day) { startDate.value = day; endDate.value = day; mode.value = "day"; }
});
watch([startDate,endDate,project],() => {
  // 切换周期或项目后，跨范围旧值不得出现在新标题下。
  selectedPeriod.value=null;sourceTitle.value="";lastLoadedAt.value="";
  ready.value=false;summaryReady.value=false;sessionsReady.value=false;
  activities.value=[];workSummary.value=emptySummary();
  reports.value=[];sessions.value=[];recordSources.value=[];context.value=undefined;
  if(!startDate.value || !endDate.value || startDate.value>endDate.value) {
    error.value="请选择有效的起止日期。";
    return;
  }
  void load();
});
function refreshAfterCodexScan() { refreshRequested = true; if (document.visibilityState !== "hidden") void load(true); }
function refreshWhenVisible() { if (document.visibilityState === "visible" && refreshRequested) void load(true); }
onMounted(() => { window.addEventListener("workbench-codex-data-updated",refreshAfterCodexScan); window.addEventListener("workbench-data-refresh-requested",refreshAfterCodexScan); document.addEventListener("visibilitychange",refreshWhenVisible); void initialize(); });
onBeforeUnmount(() => { disposed=true; window.removeEventListener("workbench-codex-data-updated",refreshAfterCodexScan); window.removeEventListener("workbench-data-refresh-requested",refreshAfterCodexScan); document.removeEventListener("visibilitychange",refreshWhenVisible); });
</script>

<template><div class="view work-records-view"><header class="page-header"><div><h1>工作记录</h1><p>按天、周查看工作成果与工时</p></div><div><button class="button secondary" :disabled="loading" @click="load(true)">↻ 重新整理</button></div></header>
    <OperationNotice v-model:error="error" v-model:message="message" :retry="load" :busy="loading" />
  <p v-if="loading || lastLoadedAt" class="scan-message" role="status">{{ loading ? (ready ? '正在更新，已保留上次读取的数据。' : '正在读取工作记录…') : `上次成功读取 ${lastLoadedAt}` }}</p>
  <section class="panel work-record-filter"><div class="mode-switch"><button :class="{active:mode==='day'}" @click="mode='day'">日维度</button><button :class="{active:mode==='week'}" @click="mode='week'">周维度</button></div><input v-model="startDate" type="date"><span>至</span><input v-model="endDate" type="date"><select v-model="project" aria-label="项目"><option v-for="item in projects" :key="item">{{ item }}</option></select><select v-model="archive"><option value="all">全部对话</option><option value="normal">普通对话</option><option value="archived">含归档对话</option></select><label>⌕<input v-model="keyword" placeholder="搜索功能、项目或备注"></label><button class="filter-chip" :class="{active:gitOnly}" @click="gitOnly=!gitOnly">有 Git</button><button class="filter-chip" :class="{active:reportOnly}" @click="reportOnly=!reportOnly">有报告</button></section>
  <template v-if="ready">
  <section v-if="projectOverview && route.query.resume==='1'" class="panel resume-work">
    <div>
      <h3>最近对话</h3>
      <button v-for="entry in projectOverview.conversations" :key="entry.id" class="text-button" @click="router.push({path:'/tokens',query:{conversation:entry.id,project:scope}})">
        <small>{{entry.time.slice(0,10)}}</small>{{entry.title}}
      </button>
      <p v-if="!projectOverview.conversations.length">暂无已导入会话</p>
    </div>
    <div>
      <h3>最近提交</h3>
      <p v-for="entry in projectOverview.commits" :key="entry.id"><small>{{entry.time.slice(0,10)}} · {{entry.id.slice(0,7)}}</small>{{entry.title}}</p>
      <p v-if="!projectOverview.commits.length">暂无已同步的提交</p>
    </div>
  </section>
  <section v-if="summaryReady" class="work-record-summary"><button class="panel" @click="openTime(startDate,endDate,'当前筛选周期工时')"><small>有效工时</small><b>{{ minutesText(workSummary.totalMinutes) }}</b><span>{{ workSummary.hasManualCorrections ? '含手工修正' : '估算工时' }} · 点击查看</span></button><div class="panel"><small>原始估算</small><b>{{ minutesText(workSummary.estimatedMinutes) }}</b></div><div class="panel"><small>手工记录</small><b>{{ minutesText(workSummary.manualMinutes) }}</b></div><div class="panel"><small>活跃项目</small><b>{{ workSummary.byProject.length }}</b><span>{{ workSummary.byProject.slice(0,3).map(item=>item.name).join('、') || '暂无' }}</span></div></section>
  <section v-if="project !== '全部' && summaryReady" class="panel project-worktime-summary"><div><small>项目累计工时 · {{ startDate }}—{{ endDate }}</small><h2>{{ project }}</h2><p v-if="sessionsReady">{{ selectedProjectSessions.length }} 个工作区间 · {{ selectedProjectTypes.join('、') || '暂无工作类型' }}</p></div><button @click="openTime(startDate,endDate,`${project} 项目累计工时`)"><b>{{ minutesText(selectedProjectMinutes) }}</b><span>{{ workSummary.hasManualCorrections ? '含手工修正' : '估算工时' }} · 查看明细 →</span></button></section>
  <section v-if="projectOverview" class="panel project-overview"><header><div><h2>{{ project }}</h2><p>{{ projectOverview.paths.join(' · ') || '尚未识别本地路径' }} · 最近工作 {{ projectOverview.lastActivity?.slice(0,10) || '暂无' }}</p></div><button class="button primary" @click="copyContinuation" :disabled="copying">{{copying ? '整理关键文件…':'复制项目续接说明'}}</button></header><div class="project-overview-grid"><article><h3>已完成的主要功能</h3><ul><li v-for="item in projectOverview.features" :key="item">{{ item }}</li></ul><p v-if="!projectOverview.features.length">生成或重建报告后显示整理后的功能成果。</p></article><article><h3>当前任务</h3><button v-for="item in projectOverview.tasks" :key="item.id" @click="router.push({path:'/tasks',query:{task:item.id}})">{{ item.title }}<span>{{ item.status === 'draft' ? '建议待确认' : item.status }}</span></button><p v-if="!projectOverview.tasks.length">当前没有未完成任务。</p></article><article><h3>最近报告与测试</h3><button v-if="projectOverview.recentReport" @click="router.push(`/reports?report=${projectOverview.recentReport.id}`)">▤ {{ projectOverview.recentReport.title }}</button><button v-if="projectOverview.recentTest" @click="router.push({path:'/testing',query:{project:context?.repositoryPath||scope||undefined,run:projectOverview.recentTest.id}})">{{ projectOverview.recentTest.menuName }} · {{ testStatus[projectOverview.recentTest.status] || projectOverview.recentTest.status }}</button><p v-if="!projectOverview.recentReport && !projectOverview.recentTest">暂无项目报告或测试。</p></article><article><h3>相关知识与下一步</h3><button v-for="item in projectOverview.knowledge" :key="item.id" @click="router.push({path:'/knowledge',query:{item:item.id}})">◇ {{ item.title }}</button><p><b>下一步：</b>{{ projectOverview.next }}</p></article></div></section>
  <section v-if="mode==='day'" class="work-record-list"><article v-for="item in dayRecords" :key="item.date" class="panel work-record-card"><header><div><b>{{ item.date }}</b><span>{{ !sessionsReady ? '工时明细未读取' : item.sessions.map(session=>session.project).filter((v,i,a)=>a.indexOf(v)===i).join('、') || '未归类项目' }}</span></div><button @click="openTime(item.date,item.date,`${item.date} 工时明细`)"><strong>{{ summaryReady ? minutesText(item.workMinutes) : '工时未读取' }}</strong><small>估算/修正工时 →</small></button></header><div class="record-metrics"><span>Codex {{ item.conversationCount }} 次</span><span>归档 {{ item.archivedConversationCount }}</span><span>Git {{ item.gitCommits }} 次</span><span>测试 {{ item.testsPassed }}/{{ item.testRuns }}</span><span>发布 {{ item.publishCount || 0 }} 次 · 成功 {{ item.publishesSucceeded || 0 }} 次</span><span>任务操作 {{ item.taskActivityCount }}</span><span>知识 {{ item.knowledgeCount }}</span><span>Token {{ tokenText(item.totalTokens) }}</span><span>{{ item.report ? '已有日报' : '暂无日报' }}</span></div><ul v-if="reportSummary(item.report).length"><li v-for="line in reportSummary(item.report)" :key="line">{{ line }}</li></ul><p v-else>尚未生成当天成果总结</p><footer><button v-if="item.report" class="button primary small" @click="router.push(`/reports?report=${item.report.id}`)">查看当天做了什么</button><button v-if="item.report" class="button secondary small" @click="openRecordSources(item.report)">查看 Codex / Git / 发布来源</button><button class="button secondary small" @click="router.push(`/calendar?date=${item.date}`)">打开日历</button><button v-if="item.testRuns" class="button secondary small" @click="router.push({path:'/testing',query:{project:context?.repositoryPath||scope||undefined}})">查看测试报告</button><button v-if="item.publishCount" class="button secondary small" @click="router.push('/deployments')">查看发布记录</button></footer></article><p v-if="!dayRecords.length && !loading && !error" class="panel empty-state">没有符合筛选条件的工作记录。</p></section>
  <section v-else class="work-record-list"><article v-for="item in weekRecords" :key="item.start" class="panel work-record-card weekly"><header><div><b>{{ item.start }}—{{ item.end }}</b><span>{{ item.days.length }} 个活跃日</span></div><button @click="openTime(item.start,item.end,`${item.start} 本周工时`)"><strong>{{ summaryReady ? minutesText(item.workMinutes) : '工时未读取' }}</strong><small>本周有效工时 →</small></button></header><div class="record-metrics"><span>Codex {{ item.conversations }} 次</span><span>Git {{ item.commits }} 次</span><span>测试 {{ item.testsPassed }}/{{ item.testRuns }}</span><span>发布 {{ item.publishCount || 0 }} 次 · 成功 {{ item.publishesSucceeded || 0 }} 次</span><span>任务操作 {{ item.taskActivityCount }}</span><span>知识 {{ item.knowledgeCount }}</span><span>Token {{ tokenText(item.tokens) }}</span><span>{{ item.report ? '已有周报' : '暂无周报' }}</span></div><ul v-if="reportSummary(item.report).length"><li v-for="line in reportSummary(item.report)" :key="line">{{ line }}</li></ul><div v-if="reportSection(item.report,'## 下一步计划').length" class="record-next"><b>尚未完成 / 下周建议</b><span v-for="line in reportSection(item.report,'## 下一步计划')" :key="line">{{ line }}</span></div><p v-else-if="!reportSummary(item.report).length">生成周报后查看本周成果</p><footer><button v-if="item.report" class="button primary small" @click="router.push(`/reports?report=${item.report.id}`)">查看本周做了什么</button><button v-if="item.report" class="button secondary small" @click="openRecordSources(item.report)">重要 Git / Codex / 发布来源</button><button class="button secondary small" @click="openTime(item.start,item.end,'本周工时与项目分布')">工时与项目分布</button><button v-if="item.testRuns" class="button secondary small" @click="router.push({path:'/testing',query:{project:context?.repositoryPath||scope||undefined}})">查看测试报告</button><button v-if="item.publishCount" class="button secondary small" @click="router.push('/deployments')">查看发布记录</button></footer></article><p v-if="!weekRecords.length && !loading && !error" class="panel empty-state">没有符合筛选条件的工作记录。</p></section>
  </template>
  <div v-if="sourceTitle" class="activity-backdrop" @click.self="sourceTitle=''"><aside class="activity-drawer panel"><header><div><h2>工作来源</h2><p>{{ sourceTitle }}</p></div><button class="icon-button" @click="sourceTitle=''">×</button></header><div class="report-source-list"><button v-for="item in recordSources" :key="`${item.kind}:${item.id}`" @click="openRecordSource(item)"><i>{{ item.kind }}</i><span><b>{{ item.title }}</b><small>{{ item.project }} · {{ item.date }} · {{ item.detail }}</small></span><em>{{ item.kind === 'Git 提交' ? '来源记录' : '查看 →' }}</em></button></div></aside></div>
  <WorkTimeDrawer :project="scope" :open="Boolean(selectedPeriod)" :start-date="selectedPeriod?.start || ''" :end-date="selectedPeriod?.end || ''" :title="selectedPeriod?.title" @close="selectedPeriod=null" @changed="load(true)" />
</div></template>

<style scoped>
.resume-work{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(264px,100%),1fr));gap:14px;padding:16px}
.resume-work>div{min-width:0}
.resume-work h3{font-size:14px;margin:0 0 8px}
.resume-work .text-button,.resume-work p{display:block;max-width:100%;white-space:normal;overflow-wrap:anywhere;text-align:left;margin:6px 0;line-height:1.6;font-size:12px}
.resume-work small{color:var(--muted);margin-right:8px}
.record-next{margin:0 0 12px;padding:10px 12px;border-left:3px solid var(--warning);background:color-mix(in srgb,var(--warning) 7%,transparent);display:flex;flex-direction:column;gap:5px}.record-next span{font-size:10px;color:var(--muted)}
</style>
