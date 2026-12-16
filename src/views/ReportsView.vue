<script setup lang="ts">
import OperationNotice from "../components/OperationNotice.vue";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { onBeforeRouteLeave, useRoute, useRouter } from "vue-router";
import { backfillHistoricalReports, generateReport, getReportSources, isTauriRuntime, listReports, saveReport, setReportLocked, summarizeReportWithAi, type HistoricalReportSummary, type ReportRecord, type ReportSource } from "../services/backend";
import { useWorkbenchStore } from "../stores/workbench";
import { backgroundRequest } from "../services/backendRequest";
import { listProjectProfiles, reportEditorData, saveReportDraft, type ReportEditorData, type ReportSnapshot } from "../services/backend";
import {confirmAction} from "../utils/confirm";
import ReportVersions from "../components/ReportVersions.vue";

const today = new Date().toLocaleDateString("sv-SE");
const demoReports: ReportRecord[] = [{
  id: "demo-report", reportType: "weekly", periodStart: "2026-07-27", periodEnd: "2026-08-02",
  title: "2026年第31周工作总结", status: "draft", createdAt: "2026-08-02T16:00:00+08:00", updatedAt: "2026-08-02T16:00:00+08:00",
  aiSummary: "- 相关方管理功能开发完成\n- 修改多模块 deptId 参数逻辑",
  contentMarkdown: "# 2026年第31周工作总结\n\n统计周期：2026-07-27 至 2026-08-02\n\n## 工作概览\n\n- 完成任务：8 项\n- 活跃项目：3 个\n- Token 使用：542800\n\n## 已完成事项\n\n- [星枢 ASTRION] 完成产品原型与正式版基础搭建。\n- [星枢 ASTRION] 确认 B 指挥中心布局及双主题。\n\n## 问题与风险\n\n- 桌面端仍需安装 Windows C++ 链接工具后才能完成打包验证。\n\n## 下一步计划\n\n- 完成本地数据采集与自动报告链路。",
}];

const reports = ref<ReportRecord[]>(isTauriRuntime() ? [] : demoReports);
const route = useRoute();
const router = useRouter();
const store = useWorkbenchStore();
const selectedId = ref(reports.value[0]?.id ?? "");
const editing = ref(false);
const draftTitle = ref("");
const draftContent = ref("");
const reportType = ref<ReportRecord["reportType"]>("daily");
const referenceDate = ref(today);
const loading = ref(false);
const error = ref("");
const message = ref("");
const searchQuery = ref("");
const typeFilter = ref<"all" | ReportRecord["reportType"]>("all");
const projectFilter = ref("全部项目");
const sourceOpen = ref(false);
const reportSources = ref<ReportSource[]>([]);
const backfillSummary = ref<HistoricalReportSummary | null>(null);
const activeEntry=computed(()=>reports.value.find(item=>item.id===selectedId.value));
const selected=computed(()=>activeEntry.value?.bodyLoaded===false ? null : activeEntry.value ?? null);
const visibleReports=ref(50);
const searchResults=ref<Set<string>>();
const searching=ref(false);
const bodyError=ref("");
const readingBody=ref(false);
let bodyRead=0;
let directoryRead=0;
let searchId=0;
let searchTimer: ReturnType<typeof setTimeout> | undefined;
function sections(report:ReportRecord){
  return report.bodyLoaded===false ? report.sectionProjects||[] : report.contentMarkdown.split("\n").filter(line=>line.trim().startsWith("### ")).map(line=>line.trim().slice(4).trim());
}
const reportProjects=computed(()=>["全部项目", ...new Set([...projectNames.value,...reports.value.map(item=>item.project||""),generationProject.value,...reports.value.flatMap(sections)].filter(Boolean))]);
const filteredReports=computed(()=>reports.value.filter(report=>{
  if (typeFilter.value!=="all" && report.reportType!==typeFilter.value) return false;
  if (projectFilter.value!=="全部项目" && report.project!==projectFilter.value && !sections(report).includes(projectFilter.value)) return false;
  const keyword=searchQuery.value.trim().toLowerCase();
  if(!keyword || searching.value) return true;
  if(report.bodyLoaded===false) return searchResults.value?.has(report.id) ?? true;
  return [report.title,report.aiSummary,report.contentMarkdown].some(value=>value.toLowerCase().includes(keyword));
}));
const shown=computed(()=>{
  const slice=filteredReports.value.slice(0,visibleReports.value);
  const entry=activeEntry.value;
  if(entry && !slice.includes(entry) && filteredReports.value.includes(entry)) slice.unshift(entry);
  return slice;
});
function findReports(){
  const keyword=searchQuery.value.trim();
  const token=++searchId;
  clearTimeout(searchTimer);
  visibleReports.value=50;
  searchResults.value=undefined;
  searching.value=Boolean(keyword && reports.value.some(item=>item.bodyLoaded===false));
  if(!searching.value) return;
  searchTimer=setTimeout(async()=>{
    try{
      const matches=await backgroundRequest(()=>listReports({keyword,metadataOnly:true}));
      if(token===searchId && !closed) searchResults.value=new Set(matches.map(item=>item.id));
    }catch(cause){if(token===searchId) error.value="全文检索失败，请重试。"+String(cause);}
    finally{if(token===searchId) searching.value=false;}
  },200);
}
watch(searchQuery,findReports,{flush:"sync"});
watch([typeFilter,projectFilter],()=>{visibleReports.value=50;});
const lines = computed(() => selected.value?.contentMarkdown.split("\n") ?? []);
const summaryLines = computed(() => selected.value?.aiSummary.split("\n").map(line => line.replace(/^\s*[-*•]\s*/, "").trim()).filter(Boolean) ?? []);

function reportLabel(type: ReportRecord["reportType"]) {
  return ({ daily: "日报", weekly: "周报", monthly: "月报" })[type];
}
function lineClass(line: string) {
  if (line.startsWith("# ")) return "md-h1";
  if (line.startsWith("## ")) return "md-h2";
  if (line.startsWith("> ")) return "md-quote";
  if (line.startsWith("- ")) return "md-list";
  return line ? "md-text" : "md-space";
}
function cleanLine(line: string) { return line.replace(/^(##? |[-]>? |> )/, ""); }

async function refresh(preferredId?: string) {
  if (!isTauriRuntime()) return;
  const version=++directoryRead;
  const items=await listReports({directory:true});
  if (closed || version!==directoryRead) return;
  reports.value=items;
  findReports();
  const id=preferredId||selectedId.value;
  selectedId.value=items.find(item=>item.id===id)?.id||items[0]?.id||"";
}
async function createReport() {
  if (!isTauriRuntime()) { error.value = "浏览器模式只展示示例，请在桌面端生成真实报告。"; return; }
  if(!referenceDate.value){error.value="请先选择日期。";return;}
  if(loading.value) return;
  const kind=reportType.value,date=referenceDate.value,scope=generationProject.value;
  loading.value=true;error.value="";message.value="";
  try {
    await protectDrafts();
    leaveEditor();
    const report=await generateReport(kind,date,scope||undefined);
    searchQuery.value="";typeFilter.value="all";projectFilter.value=scope||"全部项目";
    await refresh(report.id);
    message.value=report.hasCandidate ? "已有稿件保留不变。最新证据已整理为候选稿，可在版本对比中合并。" : "报告生成完成。相同依据不会重复写入。";
    await store.hydrate();
  }
  catch (cause) { error.value = String(cause); }
  finally { loading.value = false; }
}
async function organizeHistory() {
  if (!isTauriRuntime()) { error.value = "请在桌面端整理真实历史。"; return; }
  if(loading.value) return;
  loading.value = true; error.value = ""; message.value = "";
  try {
    await protectDrafts();
    leaveEditor();
    backfillSummary.value = await backfillHistoricalReports();
    await refresh();
    await store.hydrate();
    const summary = backfillSummary.value;
    message.value = `已扫描 ${summary.normalFilesScanned} 个普通会话和 ${summary.archivedFilesScanned} 个归档会话，共 ${summary.conversationsTotal} 个对话、${summary.messagesTotal.toLocaleString()} 条消息；覆盖 ${summary.firstDate || '-'} 至 ${summary.lastDate || '-'}，新增 ${summary.dailyGenerated + summary.weeklyGenerated} 份、更新 ${summary.dailyUpdated + summary.weeklyUpdated} 份日/周总结${summary.lockedSkipped ? `，保留 ${summary.lockedSkipped} 份已锁定报告` : ''}。`;
  } catch (cause) { error.value = String(cause); }
  finally { loading.value = false; }
}
const base=ref<ReportRecord>();
const draftSummary=ref("");
const reviewed=ref<string>();
const versions=ref<ReportEditorData>();
const recoveryStatus=ref("");
const localSummary=ref("");
const projectNames=ref<string[]>([]);
const generationProject=ref("");
const recoveries=new Map<string,ReportSnapshot>();
const pending=new Map<string,Promise<void>>();
const unsaved=new Set<string>();
let saveTimer:ReturnType<typeof setTimeout> | undefined;
let dirty=false;
let closed=false;
function replaceReport(value:ReportRecord){
  const index=reports.value.findIndex(item=>item.id===value.id);
  if(index>=0) reports.value[index]=value;
}
function snapshot():ReportSnapshot {
  return {title:draftTitle.value,contentMarkdown:draftContent.value,aiSummary:draftSummary.value,updatedAt:base.value!.updatedAt};
}
function storeDraft(id:string,draft:ReportSnapshot|null) {
  const prior=pending.get(id) || Promise.resolve();
  const work=prior.catch(()=>{}).then(async()=>{
    if(isTauriRuntime()) await backgroundRequest(()=>saveReportDraft(id,draft));
    const entry=reports.value.find(item=>item.id===id);
    if(entry) entry.hasDraft=!!draft;
  });
  pending.set(id,work);
  work.then(()=>{
    if(pending.get(id)!==work) return;
    pending.delete(id);
    unsaved.delete(id);
    if(base.value?.id===id && !dirty) recoveryStatus.value=draft?"草稿已保存到本机":"";
  },cause=>{
    if(pending.get(id)!==work) return;
    pending.delete(id);
    if(recoveries.has(id)) unsaved.add(id);
    error.value="本地草稿暂存失败，仍保留在本页。"+String(cause);
    if(base.value?.id===id) recoveryStatus.value="暂存失败";
  });
  return work;
}
function flushDraft(){
  clearTimeout(saveTimer);
  if(!dirty || !base.value || !editing.value) return;
  dirty=false;
  const id=base.value.id;
  const draft=snapshot();
  recoveries.set(id,draft);
  void storeDraft(id,draft);
}
// 后台生成、锁定和页面离开必须等到对应的草稿落盘，不能与 400ms 延迟保存抢写。
async function protectDrafts(only?:string){
  flushDraft();
  const matches=(id:string)=>!only || only===id;
  for(const id of unsaved){
    const draft=recoveries.get(id);
    if(draft && matches(id) && !pending.has(id)) void storeDraft(id,draft);
  }
  try {
    while(true){
      const work=[...pending].filter(([id])=>matches(id)).map(([,p])=>p);
      if(!work.length) break;
      await Promise.all(work);
      flushDraft();
    }
  } catch(cause) {
    throw new Error("草稿尚未保存到本机，已暂停操作。请重试或先保存正文。"+String(cause));
  }
}
onBeforeRouteLeave(async()=>{
  try { await protectDrafts(); }
  catch(cause){
    error.value=String(cause);
    return confirmAction({title:"有草稿未能保存",message:"离开将丢失尚未存到本机的修改。可留在此页继续编辑并重试保存。",confirmText:"放弃未存修改并离开",tone:"danger"});
  }
});
function markDirty(){
  if(!editing.value || !base.value) return;
  dirty=true;
  recoveryStatus.value="正保存在本机…";
  clearTimeout(saveTimer);
  saveTimer=setTimeout(flushDraft,400);
}
watch([draftTitle,draftContent,draftSummary],markDirty,{flush:"sync"});
function leaveEditor(){
  flushDraft();editing.value=false;base.value=undefined;reviewed.value=undefined;recoveryStatus.value="";
}
async function readBody(){
  const record=activeEntry.value;
  const token=++bodyRead;
  bodyError.value="";
  readingBody.value=record?.bodyLoaded===false;
  if(!record || record.bodyLoaded!==false || !isTauriRuntime())return;
  try {
    const rows=await backgroundRequest(()=>listReports({id:record.id}));
    if(closed || token!==bodyRead || selectedId.value!==record.id) return;
    const full=rows.find(item=>item.id===record.id && item.bodyLoaded!==false);
    if(!full) throw new Error("该报告已移除或暂不可用，请重新读取目录。");
    replaceReport(full);
  } catch(cause) { if(token===bodyRead && !closed)bodyError.value="报告正文读取失败。"+String(cause); }
  finally {if(token===bodyRead)readingBody.value=false;}
}
watch(activeEntry,readBody);
watch(selectedId,()=>{
  leaveEditor();versions.value=undefined;sourceOpen.value=false;localSummary.value="";
},{flush:"sync"});
function applySnapshot(record:ReportRecord,draft:ReportSnapshot,seen?:string){
  editing.value=false;
  base.value={...record};
  draftTitle.value=draft.title;draftContent.value=draft.contentMarkdown;draftSummary.value=draft.aiSummary;
  reviewed.value=seen;
  editing.value=true;
}
async function dataFor(id:string){
  await pending.get(id)?.catch(()=>{});
  const data=await reportEditorData(id);
  const local=recoveries.get(id);
  if(local) data.draft=local;
  return data;
}
async function beginEdit(){
  const record=selected.value;
  if(!record || record.status==="locked" || loading.value) return;
  const id=record.id;
  if(!record.hasDraft && !recoveries.has(id) && !pending.has(id)) {
    applySnapshot(record,record);return;
  }
  loading.value=true;
  try {
    const data=await dataFor(id);
    if(selectedId.value!==id || closed) return;
    replaceReport(data.report);
    if(data.draft && data.draft.updatedAt!==data.report.updatedAt){versions.value=data;return;}
    if(data.report.status!=="locked") applySnapshot(data.report,data.draft || data.report);
  } catch(cause){error.value=String(cause);}
  finally {loading.value=false;}
}
async function compareVersions(){
  const id=selectedId.value;
  if(!id || loading.value || !isTauriRuntime()) return;
  flushDraft();
  loading.value=true;
  try {
    const data=await dataFor(id);
    if(id!==selectedId.value || closed) return;
    replaceReport(data.report);versions.value=data;
  }catch(cause){error.value=String(cause);}
  finally{loading.value=false;}
}
async function useVersion(value:ReportSnapshot,seen?:string){
  const data=versions.value;
  if(!data || data.report.status==="locked")return;
  if(data.draft && (data.draft.title!==value.title || data.draft.contentMarkdown!==value.contentMarkdown || data.draft.aiSummary!==value.aiSummary)
    && !await confirmAction({title:"替换编辑中的草稿",message:"已有未保存到正文的草稿。载入后将替换这份草稿，正式正文保持不变。",confirmText:"载入编辑器"}))return;
  if(data.report.id!==selectedId.value)return;
  applySnapshot(data.report,value,seen);
  versions.value=undefined;error.value="";markDirty();
}
async function discardDraft(){
  const id=base.value?.id;
  if(!id || !await confirmAction({title:"放弃这份草稿",message:"将清除此报告的本机编辑草稿，保留正式正文和历史版本。",confirmText:"放弃草稿",tone:"danger"}) || base.value?.id!==id)return;
  clearTimeout(saveTimer);dirty=false;loading.value=true;
  try {
    await storeDraft(id,null);recoveries.delete(id);
    if(id===selectedId.value) leaveEditor();
  }catch(cause){error.value=String(cause);}
  finally {loading.value=false;}
}
async function persistEdit() {
  const original=base.value;
  if (!original || !editing.value || selectedId.value!==original.id || loading.value) return;
  const payload={ ...original, ...snapshot() };
  const seen=reviewed.value;
  loading.value=true;error.value="";
  flushDraft();
  try {
    await pending.get(original.id)?.catch(()=>{});
    const updated=await saveReport(payload,seen);
    recoveries.delete(original.id);unsaved.delete(original.id);
    if(base.value?.id===updated.id) leaveEditor();
    replaceReport(updated);
    message.value="报告已保存，旧正文可在版本对比中恢复。";
  } catch(cause){error.value=String(cause);}
  finally { loading.value=false; }
}
async function toggleLock() {
  const record=selected.value;
  if(!record || !isTauriRuntime() || loading.value)return;
  loading.value=true;error.value="";
  try{await protectDrafts(record.id);replaceReport(await setReportLocked(record.id,record.status!=="locked",record.updatedAt));}
  catch(cause){error.value=String(cause);}
  finally{loading.value=false;}
}
async function regenerate() {
  if (!selected.value) return;
  reportType.value = selected.value.reportType;
  referenceDate.value = selected.value.periodStart;
  generationProject.value=selected.value.project||"";
  await createReport();
}
function localPoints(report:ReportRecord){
  const local=report.contentMarkdown.split("## 项目工作总结")[1]?.split(/\n## /)[0]||"";
  return local.split("\n").filter(line=>line.startsWith("- ")).slice(0,6).join("\n");
}
async function summarizeWithAi() {
  const record=selected.value;
  if (!record || !isTauriRuntime()) { error.value = "请在桌面端使用 AI 总结。"; return; }
  loading.value=true;error.value="";localSummary.value="";
  try {
    await protectDrafts(record.id);
    const summary=await summarizeReportWithAi(record.id);
    const result=(await listReports({id:record.id})).find(item=>item.id===record.id);
    replaceReport({...result||record, aiSummary:result && result.updatedAt!==record.updatedAt ? result.aiSummary : summary});
  } catch(cause) {
    if(selectedId.value===record.id) localSummary.value=localPoints(record);
    error.value="AI 总结未更新，原正文与摘要已保留。"+String(cause);
  } finally {loading.value=false;}
}
async function openSources() {
  if (!selected.value || !isTauriRuntime()) return;
  const id=selected.value.id;loading.value=true; error.value="";
  try { const rows=await getReportSources(id);if(selectedId.value===id){reportSources.value=rows;sourceOpen.value=true;} }
  catch (cause) { error.value=String(cause); }
  finally { loading.value=false; }
}
function openSource(source: ReportSource) {
  if (source.kind === "Codex 对话") void router.push(`/tokens?conversation=${source.id}`);
  else if (source.kind === "任务") void router.push(`/tasks?task=${source.id}`);
  else if (source.kind === "测试") void router.push(`/testing?run=${source.id}`);
  else if (source.kind === "TAPD 缺陷") {
    const [workspaceId,itemId]=source.id.split(":");
    void router.push({path:"/tapd",query:{item:itemId||workspaceId,project:itemId?workspaceId:undefined}});
  }
  else if (source.kind === "Jenkins 发布") void router.push(`/deployments?run=${encodeURIComponent(source.id)}`);
}
function exportWord() {
  if (!selected.value) return;
  const content = selected.value.aiSummary.trim()
    ? `## AI 总结\n\n${selected.value.aiSummary}\n\n${selected.value.contentMarkdown}`
    : selected.value.contentMarkdown;
  const escaped = content.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const html = `<html><head><meta charset="utf-8"><title>${selected.value.title.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;")}</title></head><body><pre style="font:14px/1.8 Microsoft YaHei;white-space:pre-wrap">${escaped}</pre></body></html>`;
  const url = URL.createObjectURL(new Blob(["\ufeff", html], { type: "application/msword;charset=utf-8" }));
  const anchor = document.createElement("a"); anchor.href = url; anchor.download = `${selected.value.title}.doc`; anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function followRoute(){
  const id=String(route.query.report || "");
  const date=String(route.query.date || "");
  const scope=String(route.query.project||"");
  const type=String(route.query.type||"daily");
  searchQuery.value="";typeFilter.value="all";
  if(type==="daily"||type==="weekly"||type==="monthly") reportType.value=type;
  if(/^\d{4}-\d{2}-\d{2}$/.test(date))referenceDate.value=date;
  const matched=reports.value.find(report=>id ? report.id===id : report.reportType===reportType.value && report.periodStart===date && (report.project||"")===scope);
  generationProject.value=matched?.project||scope;
  projectFilter.value=scope||"全部项目";
  if(matched) selectedId.value=matched.id;
  else if(id) error.value="没有找到指定报告。";
  else if(scope) selectedId.value=filteredReports.value.find(report=>report.project===scope)?.id||filteredReports.value[0]?.id||"";
}
watch(()=>route.fullPath,followRoute);
watch(filteredReports,(items)=>{if(!items.some(item=>item.id===selectedId.value))selectedId.value=items[0]?.id||"";});
async function readProjectNames(){
  if(!isTauriRuntime())return;
  try{projectNames.value=(await backgroundRequest(()=>listProjectProfiles())).map(item=>item.displayName);}
  catch(cause){error.value="项目列表读取失败。"+String(cause);}
}
onMounted(async()=>{
  loading.value=true;
  try{await refresh(String(route.query.report||"")||undefined);followRoute();}
  catch(cause){error.value=String(cause);}
  finally{loading.value=false;}
});
onBeforeUnmount(()=>{flushDraft();closed=true;searchId++;bodyRead++;clearTimeout(searchTimer);});
</script>

<template>
  <div class="view">
    <header class="page-header">
      <div><h1>报告中心</h1><p>按日、周、月整理本地工作记录</p></div>
      <div class="report-create"><button class="button secondary" :disabled="loading" title="扫描普通与归档会话，并整理日报和周报，锁定稿跳过，手改稿只新增候选" @click="organizeHistory">▦ 扫描并重建全部历史</button><select :disabled="loading" v-model="generationProject" aria-label="报告生成范围" @focus="readProjectNames"><option value="">全部项目汇总</option><option v-for="name in reportProjects.slice(1)" :key="name">{{ name }}</option></select><select :disabled="loading" v-model="reportType"><option value="daily">日报</option><option value="weekly">周报</option><option value="monthly">月报</option></select><input v-model="referenceDate" :disabled="loading" type="date"><button class="button primary" :disabled="loading" @click="createReport">{{ loading ? "处理中…" : "＋ 生成报告" }}</button></div>
    </header>
    <OperationNotice v-model:error="error" v-model:message="message" :retry="refresh" :busy="loading || editing" />
    <section class="split-layout">
      <aside class="panel list-panel">
        <div class="report-filter"><label>⌕<input v-model="searchQuery" placeholder="搜索报告内容"></label><select v-model="typeFilter"><option value="all">全部</option><option value="daily">日报</option><option value="weekly">周报</option><option value="monthly">月报</option></select><select v-model="projectFilter"><option v-for="item in reportProjects" :key="item">{{ item }}</option></select></div>
        <p v-if="searching" class="empty-state">正在检索报告正文…</p>
        <button v-for="report in shown" :key="report.id" :class="{ active: report.id === selectedId }" @click="selectedId = report.id">
          <span>▤</span><div><b>{{ report.title }}</b><small>{{ reportLabel(report.reportType) }} · {{ report.status === 'locked' ? '已锁定' : '可编辑' }}{{ report.hasDraft ? ' · 有草稿' : '' }}{{ report.hasCandidate ? ' · 待合并' : '' }}</small></div><em>›</em>
        </button>
        <button v-if="shown.length<filteredReports.length" class="text-button" @click="visibleReports+=50">查看更多（{{shown.length}} / {{filteredReports.length}}）</button>
        <p v-if="!filteredReports.length && !loading && !searching && !error" class="empty-state">没有符合条件的报告。</p>
      </aside>
      <article v-if="selected" class="panel report-paper">
        <div class="report-actions"><span>{{ selected.project || "全局" }} · {{ reportLabel(selected.reportType) }} · {{ selected.status === 'locked' ? '已锁定' : '可编辑' }}</span><div><button class="button secondary small" :disabled="loading" @click="compareVersions">{{ selected.hasCandidate ? '合并新证据' : '版本对比' }}</button><button class="button secondary small" :disabled="loading" @click="openSources">◎ 查看来源</button><button class="button secondary small" :disabled="selected.status==='locked' || editing || loading" @click="beginEdit">{{ selected.hasDraft || recoveries.has(selected.id) ? '继续草稿' : '✎ 编辑' }}</button><button class="button secondary small" :disabled="selected.status==='locked' || editing || selected.hasDraft || loading" @click="summarizeWithAi">✦ AI 总结</button><button class="button secondary small" :disabled="editing || loading" @click="toggleLock">{{ selected.status === 'locked' ? '解锁' : '▣ 锁定' }}</button><button class="button secondary small" :disabled="selected.status==='locked' || editing || loading" @click="regenerate">↻ 重新生成</button><button class="button primary small" :disabled="editing" @click="exportWord">⇩ 导出 Word</button></div></div>
        <p v-if="selected.hasCandidate && !editing" class="report-preserved">已有新的证据，正文和摘要未改动。<button class="text-button" @click="compareVersions">查看差异</button></p>
        <section v-if="editing" class="report-editor">
          <input v-model="draftTitle" aria-label="编辑报告标题" :disabled="loading">
          <textarea v-model="draftContent" aria-label="编辑报告正文" :disabled="loading"></textarea>
          <details v-if="draftSummary"><summary>核对已有摘要</summary><textarea v-model="draftSummary" aria-label="核对报告摘要" :disabled="loading"></textarea></details>
          <div><small>{{ recoveryStatus }}</small>
            <button class="text-button danger-text" :disabled="loading" @click="discardDraft">放弃草稿</button>
            <button class="button secondary" :disabled="loading" @click="leaveEditor">稍后继续</button>
            <button class="button primary" :disabled="loading || !draftTitle.trim()" @click="persistEdit">保存修改</button>
          </div>
        </section>
        <div v-else class="paper markdown-paper"><p v-if="localSummary" class="report-local">本地摘录 · 未写入 AI 摘要<br>{{ localSummary }}</p><section class="report-ai-summary"><header><div><span>✦</span><h2>AI 总结</h2></div><small>DeepSeek 精炼</small></header><ul v-if="summaryLines.length"><li v-for="item in summaryLines" :key="item">{{ item }}</li></ul><p v-else>点击右上角“AI 总结”，提炼本报告的核心功能成果；原报告内容不会被替换。</p></section><p v-for="(line,index) in lines" :key="index" :class="lineClass(line)">{{ cleanLine(line) }}</p></div>
      </article>
      <article v-else-if="activeEntry" class="panel report-paper empty-report">
        <OperationNotice v-model:error="bodyError" :retry="readBody" />
        <p v-if="readingBody">正在读取报告正文…</p>
        <button v-else-if="!bodyError" class="button secondary" @click="readBody">重新读取正文</button>
      </article>
      <article v-else-if="!loading && !error" class="panel report-paper empty-report"><b>还没有可查看的报告</b><p>先导入 Codex、扫描 Git，再生成报告</p></article>
    </section>
    <ReportVersions v-if="versions" :data="versions" @close="versions=undefined" @use="useVersion" />
    <div v-if="sourceOpen" class="activity-backdrop" @click.self="sourceOpen=false"><aside class="activity-drawer panel report-source-drawer"><header><div><h2>报告证据链</h2><p>{{ selected?.periodStart }}—{{ selected?.periodEnd }} · 数据截至 {{ selected?.updatedAt ? new Date(selected.updatedAt).toLocaleString('zh-CN') : '未知' }}</p></div><button class="icon-button" @click="sourceOpen=false">×</button></header><div class="report-evidence-note"><b>来源事实</b><span>以下为当前周期可核对的本地记录，可能包含正文生成后的新变化</span></div><div class="report-source-summary"><span>Codex {{ reportSources.filter(item=>item.kind==='Codex 对话').length }}</span><span>Git {{ reportSources.filter(item=>item.kind==='Git 提交').length }}</span><span>任务 {{ reportSources.filter(item=>item.kind==='任务').length }}</span><span>测试 {{ reportSources.filter(item=>item.kind==='测试').length }}</span><span>TAPD {{ reportSources.filter(item=>item.kind==='TAPD 缺陷').length }}</span></div><div class="report-source-list"><button v-for="item in reportSources" :key="`${item.kind}:${item.id}`" @click="openSource(item)"><i>{{ item.kind }}</i><span><b>{{ item.title }}</b><small>{{ item.project }} · {{ item.date }} · {{ item.detail }}</small></span><em>{{ item.kind === 'Git 提交' ? '来源记录' : '查看 →' }}</em></button><p v-if="!reportSources.length">该报告周期没有可关联的本地来源。</p></div></aside></div>
  </div>
</template>

<style scoped>
.report-create,.report-actions,.report-actions>div,.report-editor>div{flex-wrap:wrap;height:auto}
.report-create select{max-width:164px;text-overflow:ellipsis}
.report-actions>span{overflow-wrap:anywhere}
.report-editor{display:flex;flex-direction:column;gap:10px;min-height:0}
.report-editor>textarea{flex:1;min-height:140px}
.report-editor small{margin-right:auto;color:var(--muted)}
.report-editor details textarea{height:110px;min-height:0;width:100%}
.report-editor summary{cursor:pointer;font-size:13px}
.report-preserved,.report-local{font-size:13px;padding:10px 16px;background:var(--primary-soft);line-height:1.7;white-space:pre-wrap}
.report-paper{overflow:auto}
</style>
