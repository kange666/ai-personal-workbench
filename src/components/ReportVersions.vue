<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { ReportEditorData, ReportSnapshot } from "../services/backend";
const props=defineProps<{data:ReportEditorData}>();
const emit=defineEmits<{close:[];use:[value:ReportSnapshot,reviewed?:string]}>();
const options=computed(()=>[
  ...(props.data.candidate ? [{label:"最新整理结果",value:props.data.candidate,kind:"candidate"}] : []),
  ...(props.data.draft ? [{label:"未保存草稿",value:props.data.draft,kind:"draft"}] : []),
  ...props.data.versions.map(value=>({label:"历史版本",value,kind:"history"}))
]);
const index=ref(0);
const chosen=computed(()=>options.value[index.value]);
const selectedLines=ref<string[]>([]);
const format=(text:string)=>new Date(text).toLocaleString("zh-CN");
function linesOf(body:string) {
  let heading="";
  const lines=new Map<string,string>();
  for (const raw of body.split("\n")) {
    const line=raw.trim();
    if (line.startsWith("#")) {heading=line.replace(/^#+\s*/,"");continue;}
    if(line.startsWith("- ") && !line.startsWith("- 数据截至")) lines.set(heading+"\n"+line,heading+" · "+line.slice(2));
  }
  return lines;
}
const currentLines=computed(()=>linesOf(props.data.report.contentMarkdown));
const additions=computed(()=>[...linesOf(chosen.value?.value.contentMarkdown||"")].filter(([key])=>!currentLines.value.has(key)).map(([,text])=>text));
const missing=computed(()=>[...currentLines.value].filter(([key])=>!linesOfOther.value.has(key)).map(([,text])=>text));
const linesOfOther=computed(()=>linesOf(chosen.value?.value.contentMarkdown||""));
watch(index,()=>{selectedLines.value=[];});
function apply(action:"adopt"|"merge"|"keep"){
  if (!chosen.value) return;
  const item=chosen.value;
  const base=props.data.report;
  const value=action==="adopt" ? {...item.value} : {...base};
  if(action==="merge") value.contentMarkdown+="\n\n## 补充记录\n\n"+selectedLines.value.map(line=>"- "+line).join("\n");
  if(item.kind==="candidate" && !value.aiSummary) value.aiSummary=base.aiSummary;
  emit("use",value,item.kind==="candidate" ? item.value.updatedAt : undefined);
}
</script>

<template>
  <div class="activity-backdrop" @click.self="emit('close')">
    <aside class="panel activity-drawer report-compare">
      <header><div><h2>版本对比</h2><p>最多保留最近 30 个历史版本。先载入编辑器，确认保存后生效。</p></div>
        <button aria-label="关闭版本对比" class="icon-button" @click="emit('close')">×</button>
      </header>
      <template v-if="chosen">
        <select v-model.number="index" aria-label="对比版本" class="button secondary">
          <option v-for="(choice,i) in options" :key="i" :value="i">{{ choice.label }} · {{ format(choice.value.updatedAt) }} · {{ choice.value.title }}</option>
        </select>
        <p v-if="data.draft && data.draft.updatedAt!==data.report.updatedAt" class="scan-message error">草稿基于较早版本，请先对照当前正文。</p>
        <details v-if="additions.length || missing.length" class="report-differences">
          <summary>对方版本独有 {{ additions.length }} 条，当前版本独有 {{ missing.length }} 条。展开可选取要补充的条目。</summary>
          <div>
            <label v-for="line in additions" :key="line"><input v-model="selectedLines" type="checkbox" :value="line">{{ line }}</label>
            <p v-for="line in missing" :key="line">仅当前版本有 · {{ line }}</p>
          </div>
        </details>
        <div class="versions">
          <section v-for="(item,i) in [data.report,chosen.value]" :key="i">
            <b>{{ i ? chosen.label : '当前正文' }} · {{ item.title }}</b>
            <p v-if="item.aiSummary">{{ item.aiSummary }}</p>
            <pre>{{ item.contentMarkdown }}</pre>
          </section>
        </div>
        <footer v-if="data.report.status!=='locked'">
          <button v-if="chosen.kind==='candidate'" class="button secondary small" @click="apply('keep')">保留当前稿</button>
          <button v-if="additions.length" class="button secondary small" :disabled="!selectedLines.length" @click="apply('merge')">仅补充所选 {{ selectedLines.length }} 条</button>
          <button class="button primary small" @click="apply('adopt')">{{ chosen.kind==='history' ? '恢复到编辑器' : '载入编辑器' }}</button>
        </footer>
      </template>
      <p v-else class="panel-empty">这是首个版本，还没有其他稿件。</p>
    </aside>
  </div>
</template>

<style scoped>
.report-compare{width:min(940px,94vw);display:flex;flex-direction:column;gap:14px;overflow:hidden}
.report-compare select{max-width:100%;text-overflow:ellipsis}
.versions{min-height:0;display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px;flex:1}
.versions section{white-space:pre-wrap;overflow-wrap:anywhere;overflow:auto;background:var(--surface-2);border-radius:10px;padding:14px;line-height:1.7}
.versions p{color:var(--primary)}
.versions pre{font:inherit;white-space:pre-wrap}
.report-differences{font-size:13px;max-height:26vh;overflow:auto;overflow-wrap:anywhere;line-height:1.8}
.report-differences summary,.report-differences label{cursor:pointer}
.report-differences label{display:block}
.report-differences p{margin:0;color:var(--muted)}
.report-compare footer{display:flex;gap:8px;justify-content:flex-end;flex-wrap:wrap}
</style>
