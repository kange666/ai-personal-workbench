<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { apiChangeLog, apiSyncCheck, type ApiChange, type ApiSource, type ApiSyncCheck, type ApiSyncSelection } from "../services/backend";
import { confirmAction } from "../utils/confirm";
import { copyReason, publicError } from "../utils/feedback";

const props = defineProps<{
  source: ApiSource;
  focusIssue?: string;
  endpointId?: string;
  busy: boolean;
  configured: boolean;
  revision: number;
}>();
const emit = defineEmits<{ close: []; sync: [selection: ApiSyncSelection]; open: [id: string] }>();
const check = ref<ApiSyncCheck | null>(null);
const changes = ref<ApiChange[]>([]);
const pendingRemoval = ref<string[]>([]);
const more = ref(false);
const loading = ref(false);
const focused=computed(()=>check.value?.failed.find(issue=>issue.id===props.focusIssue));
const filter=ref("");
const displayed=computed(()=>{
  const words=filter.value.trim().toLowerCase().split(/\s+/);
  const items=check.value?.failed || [];
  if(!filter.value && focused.value) return [focused.value,...items.filter(row=>row!==focused.value)];
  return items.filter(row=>words.every(word=>[row.label,row.id,row.fieldNames].join(" ").toLowerCase().includes(word)));
});
const error = ref("");
const copied = ref(false);
const kind = {added:"新增",updated:"修改",removed:"移除"};
const localTime = (at: string) => new Date(at).toLocaleString("zh-CN");
let request = 0;

async function read(append = false) {
  const turn = ++request;
  loading.value = true;
  error.value = "";
  if (!append) {
    changes.value = [];
    more.value = false;
    copied.value = false;
    filter.value="";
    check.value = null;
    pendingRemoval.value = [];
  }
  try {
    const [summary, rows] = await Promise.all([
      append || props.endpointId ? check.value : apiSyncCheck(props.source.id),
      apiChangeLog(props.source.id, props.endpointId, append ? changes.value.at(-1)?.id : undefined),
    ]);
    if (turn !== request) return;
    check.value = summary;
    changes.value = [...changes.value, ...rows];
    more.value = rows.length === 50;
  } catch (cause) { if (turn === request) error.value = String(cause); }
  finally { if (turn === request) loading.value = false; }
}
watch(() => [props.source.id, props.endpointId, props.revision], () => read(), { immediate: true });

async function confirmRemoval() {
  const sourceId = props.source.id;
  const version = request;
  const ids = pendingRemoval.value.slice();
  if (!ids.length || !await confirmAction({
    title:"重新核对并移除本地副本",
    message:`将完整同步项目，仅移除勾选且再次确认缺失的 ${ids.length} 个接口的本地缓存和收藏。Apifox 中的数据不会改变。`,
    confirmText:"同步并核对", tone:"danger"
  })) return;
  if (sourceId !== props.source.id || request !== version || props.busy) return;
  emit("sync",{confirmRemoved:ids});
}
async function copyIssues() {
  const records = check.value ? [...check.value.failed, ...check.value.missing] : [];
  const result = await copyReason([props.source.lastError, ...records.map(item => item.label+" · "+item.reason)].filter(Boolean).join("\n"));
  copied.value = result === "已复制";
  if (!copied.value) error.value = result;
}
</script>

<template>
  <div class="editor-backdrop" @click.self="emit('close')">
    <aside class="task-editor api-history">
      <header>
        <div><h2>{{ endpointId ? "接口变更" : "同步详情与变更" }}</h2><p>{{ source.apifoxProjectName }}</p></div>
        <button class="icon-button" aria-label="关闭详情" @click="emit('close')">×</button>
      </header>
      <div class="api-history-body">
        <section v-if="!endpointId">
          <p v-if="source.lastError" class="danger-text">{{ publicError(source.lastError) }}</p>
          <template v-if="check">
            <b>上次核对 · {{ check.scope }}</b>
            <small>本次范围核对于 {{ localTime(check.checkedAt) }}</small>
            <small>上次完整同步 · {{ check.lastCompleteAt ? localTime(check.lastCompleteAt) : "尚未完整核对" }}</small>
            <p>预计 {{ check.expected ?? "未知" }} · 实收 {{ check.received }} · 项目内同方法同路径的额外定义 {{ check.duplicates }}</p>
            <p v-if="check.added !== undefined">新增 {{ check.added }} · 更新 {{ check.updated }} · 移除 {{ check.removed }}</p>
            <p v-if="check.note && check.note !== source.lastError">{{ check.note }}</p>
            <details v-if="check.failed.length" open>
              <summary>待重试 {{ check.failed.length }} 项</summary>
              <input v-if="check.failed.length>5" v-model="filter" placeholder="查找待补全的名称、编号或字段">
              <div class="api-issues">
                <p v-for="item in displayed" :key="item.id" :class="{'api-focused':item.id===focusIssue}">
                  {{ item.label }} · #{{ item.id }}<small>{{ publicError(item.reason) }}</small>
                  <small v-if="item.fieldNames" class="api-gap-fields">可查找的字段名，仅供定位<br>{{ item.fieldNames }}</small>
                  <button class="text-button" :disabled="busy || !configured" @click="emit('sync',{ids:[item.id]})">仅重试此接口</button>
                </p>
                <small v-if="!displayed.length">没有匹配的待重试记录。</small>
              </div>
              <button class="button secondary small" :disabled="busy || !configured" @click="emit('sync',{ids:check.failed.map(item=>item.id)})">仅重试失败接口</button>
            </details>
            <details v-if="check.missing.length">
              <summary>远端清单缺少 {{ check.missing.length }} 项，本地已保留</summary>
              <div class="api-issues">
                <label v-for="item in check.missing" :key="item.id">
                  <input v-model="pendingRemoval" type="checkbox" :value="item.id">{{ item.label }}
                </label>
              </div>
              <button class="button secondary small" :disabled="busy || !configured || !pendingRemoval.length" @click="confirmRemoval">核对并移除勾选的副本</button>
            </details>
          </template>
          <p v-else-if="!loading && !error">尚无核对结果。同步后可在这里查看收到和缺少的接口。</p>
          <div class="api-history-actions">
            <button class="button secondary small" :disabled="busy || !configured" @click="emit('sync',{})">{{ busy ? "同步中…" : "重新同步项目" }}</button>
            <button v-if="source.lastError || check?.failed.length || check?.missing.length" class="button secondary small" @click="copyIssues">{{ copied ? "已复制" : "复制问题" }}</button>
          </div>
        </section>
        <section>
          <b>变更记录</b>
          <div v-for="item in changes" :key="item.id" class="api-change">
            <button v-if="!endpointId && item.kind!=='removed'" class="text-button" @click="emit('open',item.endpointId)">{{ item.title }}</button>
            <strong v-else>{{ item.title }}</strong>
            <small>{{ kind[item.kind] }} · {{ localTime(item.at) }} · {{ item.method }} {{ item.path }}</small>
            <ul v-if="item.changes.length"><li v-for="(line,i) in item.changes" :key="i">{{ line }}</li></ul>
          </div>
          <p v-if="loading" role="status">正在读取…</p>
          <p v-else-if="error" class="danger-text">{{ error }} <button class="text-button" @click="read(!!changes.length)">重试</button></p>
          <button v-else-if="more" class="button secondary small" @click="read(true)">加载更早记录</button>
          <p v-else-if="!changes.length">尚无变更记录。</p>
        </section>
      </div>
    </aside>
  </div>
</template>

<style scoped>
.api-history{width:min(560px,94vw);display:flex;flex-direction:column}
.api-history-body{overflow:auto;min-height:0;overflow-wrap:anywhere;font-size:13px;line-height:1.7}
.api-history-body section{display:grid;gap:10px;padding:16px 0;min-width:0;grid-template-columns:minmax(0,1fr)}
.api-history-body p,.api-history-body ul{margin:0}
.api-history-body summary{cursor:pointer;font-weight:600}
.api-history-actions{display:flex;gap:8px;flex-wrap:wrap}
.api-history-body small{display:block;color:var(--muted);font-size:12px}
.api-focused{padding:8px;border:1px solid var(--warning);border-radius:6px}
.api-gap-fields{white-space:pre-wrap}
.api-issues{max-height:210px;overflow:auto;margin:8px 0}
.api-issues label,.api-issues p{display:block;margin:4px 0}
.api-issues input{width:auto;height:auto;margin-right:8px}
.api-change{border-top:1px solid var(--line);padding:10px 0}
.api-change .text-button{white-space:normal;text-align:left}
</style>
