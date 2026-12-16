<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import OperationNotice from "./OperationNotice.vue";
import { useRouter } from "vue-router";
import { backgroundRequest, isTauriRuntime, searchWorkspace, type WorkspaceSearchResult } from "../services/backend";
import { useWorkbenchStore } from "../stores/workbench";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();
const router = useRouter();
const store = useWorkbenchStore();
const input = ref<HTMLInputElement | null>(null);
const query = ref("");
const results = ref<WorkspaceSearchResult[]>([]);
const loading = ref(false);
const error = ref("");

const category = ref("");
const more = ref(false);
const area = ref<HTMLDivElement|null>(null);
const kinds = ["项目","任务","Codex 对话","接口","缺陷","报告","知识","内容"];
let version=0;
let timer:ReturnType<typeof setTimeout> | undefined;

watch(() => props.open, async (open) => {
  ++version;
  clearTimeout(timer);
  if (!open) return;
  query.value = "";
  category.value="";
  results.value = [];
  more.value=false;
  error.value = "";
  loading.value = false;
  await nextTick();
  input.value?.focus();
}, { immediate:true });

watch([query,category], () => {
  ++version;
  clearTimeout(timer);
  loading.value=Boolean(query.value.trim());
  results.value=[];
  more.value=false;
  error.value="";
  if(props.open && loading.value) timer=setTimeout(()=>search(),260);
});

onBeforeUnmount(()=>{ clearTimeout(timer); ++version; });

async function search(append=false) {
  const request=++version;
  clearTimeout(timer);
  const value=query.value.trim();
  if(!value) { loading.value=false; return; }
  const offset=append?results.value.length:0;
  error.value="";
  loading.value=true;
  try {
    let page:WorkspaceSearchResult[];
    if(isTauriRuntime()) page=await backgroundRequest(()=>searchWorkspace(value,category.value,offset));
    else {
      const keys=value.toLowerCase().split(/\s+/);
      const tasks=category.value && category.value!=="任务" ? [] : store.tasks;
      page=tasks.filter(task=>keys.every(key=>[task.title,task.project,task.note].join(" ").toLowerCase().includes(key)))
        .slice(offset,offset+51).map(task=>({id:task.id,kind:"任务",title:task.title,subtitle:task.project,date:task.updatedAt.slice(0,10),route:"/tasks?task="+encodeURIComponent(task.id)}));
    }
    if (version!==request) return;
    more.value=page.length>50;
    results.value=[...(append ? results.value : []), ...page.slice(0,50)];
    if(!append && area.value) area.value.scrollTop=0;
  } catch (cause) { if(version===request) error.value=String(cause); }
  finally { if(version===request) loading.value=false; }
}

async function openResult(result: WorkspaceSearchResult) {
  await router.push(result.route);
  emit("close");
}
</script>

<template>
  <div v-if="open" class="search-backdrop" @click.self="emit('close')" @keydown.esc="emit('close')">
    <section class="workspace-search panel">
      <header><b>⌕ 全局搜索</b><button class="icon-button" @click="emit('close')">×</button></header>
      <label><select v-model="category" aria-label="搜索类别"><option value="">全部</option><option v-for="kind in kinds" :key="kind">{{ kind }}</option></select><input ref="input" v-model="query" placeholder="搜索项目、任务、对话、接口字段、缺陷等，空格分词" @keyup.enter="search()"><button class="button primary" @click="search()">{{ loading ? '搜索中…' : '搜索' }}</button></label>
      <OperationNotice v-if="error" v-model:error="error" :retry="()=>search(results.length>0)" :busy="loading" />
      <div ref="area" class="workspace-search-results">
        <button v-for="result in results" :key="`${result.kind}-${result.id}`" @click="openResult(result)"><i>{{ result.kind === '任务' ? '✓' : result.kind === 'Codex 对话' ? '◔' : result.kind === '报告' ? '▤' : result.kind === '内容' ? '✦' : result.kind === '接口' ? '⌘' : '◇' }}</i><span><b>{{ result.title }}</b><small>{{ result.kind }} · {{ result.subtitle }}<template v-if="result.date"> · {{ result.date }}</template></small></span><em>›</em></button>
        <button v-if="more" class="search-next" :disabled="loading" @click="search(true)">继续加载 · 已显示 {{ results.length }} 条</button>
        <p v-if="query.trim() && !loading && !results.length && !error" class="panel-empty">没有找到匹配内容。</p>
      </div>
    </section>
  </div>
</template>

<style scoped>
.workspace-search{max-width:94vw;max-height:min(650px,82vh);display:flex;flex-direction:column}
.workspace-search>label input{min-width:0}
.workspace-search>label select{background:var(--surface-2);border:0;border-radius:6px;height:32px;color:var(--text);padding-inline:6px}
.workspace-search-results{min-height:0}
.workspace-search-results span{overflow-wrap:anywhere;min-width:0}
.workspace-search-results .search-next{display:block;text-align:center;color:var(--primary);min-height:42px}
</style>
